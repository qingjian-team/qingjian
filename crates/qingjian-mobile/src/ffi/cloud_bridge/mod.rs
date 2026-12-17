//! 云联想 / 云释义 / 翻译 / 测试连接的桥接：宿主（iOS 键盘扩展）只用系统 `URLSession` 收发，
//! 请求体、被拒后的改写重发、取正文、解析、暂停与节奏都按 `qingjian-predict` 的共用规则在这里做。
//!
//! 只用 `qingjian-predict` 的不联网部分，不引入 `tokio` / `reqwest` / `rustls`：扩展的内存上限很紧，
//! `URLSession` 还跟着系统的代理、VPN 与证书设置走。详见 `docs/notes/ios.md`「云服务的收发」。

mod call;
mod gloss;
mod prediction;
mod task;

pub(crate) use call::shared_policy;
pub(crate) use gloss::BridgeGlossFiller;
pub(crate) use gloss::BridgeGlossState;
pub(crate) use prediction::BridgePredictor;
pub(crate) use prediction::BridgePredictorState;
pub(crate) use task::QjChatCall;

#[cfg(test)]
mod tests {
    use qingjian_core::{
        GlossFiller, Language, PartOfSpeech, PredictionKind, PredictionPolicy, PredictionRequest,
        Predictor,
    };
    use serde_json::{Value, json};

    use super::*;

    const URL: &str = "https://api.deepseek.com";

    fn policy() -> std::sync::Arc<qingjian_predict::chat::ChatPolicy> {
        std::sync::Arc::new(qingjian_predict::chat::ChatPolicy::new(URL, "m", "none"))
    }

    fn body(outbound: &Value) -> Value {
        serde_json::from_str(outbound["body"].as_str().unwrap()).unwrap()
    }

    fn response(content: Value) -> String {
        json!({ "choices": [{ "message": { "role": "assistant", "content": content.to_string() } }] })
            .to_string()
    }

    fn compose(seq: u64) -> PredictionRequest {
        PredictionRequest {
            sequence: seq,
            manual: false,
            kind: PredictionKind::Compose,
            before: "今天".into(),
            after: String::new(),
            pinyin: "tian'qi".into(),
            letters: "tianqi".into(),
            syllables: 2,
            candidates: vec!["天气".into()],
            guess: "天气".into(),
            max_items: 4,
            want_sentence: true,
            text: String::new(),
            source_language: String::new(),
            target_language: String::new(),
        }
    }

    #[test]
    fn predictor_bridge_latest_wins_and_cancel() {
        let (mut predictor, state) =
            BridgePredictor::new(PredictionPolicy::default(), URL, policy());
        predictor.submit(compose(1));
        predictor.submit(compose(2));
        let json = state.lock().unwrap().take_outbound_json().unwrap();
        let outbound: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(outbound["seq"], 2);
        let sent = body(&outbound);
        assert_eq!(sent["model"], "m");
        assert_eq!(sent["reasoning_effort"], "none");
        assert!(state.lock().unwrap().take_outbound_json().is_none());

        predictor.cancel();
        let cancel_json = state.lock().unwrap().take_outbound_json().unwrap();
        assert_eq!(cancel_json, r#"{"cancelled":true}"#);
    }

    #[test]
    fn prediction_responses_are_parsed_for_the_request_in_flight_only() {
        let (mut predictor, state) =
            BridgePredictor::new(PredictionPolicy::default(), URL, policy());
        predictor.submit(compose(3));
        state.lock().unwrap().take_outbound_json().unwrap();
        let reply = response(json!({
            "words": [{ "text": "天启", "pinyin": "tian qi" }],
            "sentence": null,
        }));
        assert!(!state.lock().unwrap().push_response(2, 200, &reply));
        assert!(state.lock().unwrap().push_response(3, 200, &reply));
        let prediction = predictor.poll().unwrap();
        assert_eq!(prediction.sequence, 3);
        assert_eq!(prediction.words[0].text, "天启");
        assert_eq!(prediction.words[0].syllables, ["tian", "qi"]);
        assert!(!state.lock().unwrap().push_response(3, 200, &reply));
    }

    #[test]
    fn rejected_predictions_are_resent_rewritten_and_account_failures_pause() {
        let (mut predictor, state) =
            BridgePredictor::new(PredictionPolicy::default(), URL, policy());
        let mut manual = compose(4);
        manual.manual = true;
        predictor.submit(manual);
        let first: Value =
            serde_json::from_str(&state.lock().unwrap().take_outbound_json().unwrap()).unwrap();
        assert_eq!(first["delay_ms"], 0);
        assert!(body(&first).get("temperature").is_some());

        let rejection = json!({ "error": {
            "message": "Unsupported parameter: 'temperature' is not supported with this model.",
            "param": "temperature", "code": "unsupported_parameter"
        } });
        assert!(
            !state
                .lock()
                .unwrap()
                .push_response(4, 400, &rejection.to_string())
        );
        let resent: Value =
            serde_json::from_str(&state.lock().unwrap().take_outbound_json().unwrap()).unwrap();
        assert_eq!(resent["seq"], 4);
        assert!(body(&resent).get("temperature").is_none());

        assert!(
            !state
                .lock()
                .unwrap()
                .push_response(4, 402, "Insufficient Balance")
        );
        predictor.submit(compose(5));
        assert!(state.lock().unwrap().take_outbound_json().is_none());
    }

    #[test]
    fn gloss_bridge_batches_one_language_and_parses_responses() {
        let (mut filler, state) = BridgeGlossFiller::new(URL, policy());
        filler.request(Language::English, "青简");
        filler.request(Language::English, "青简");
        filler.request(Language::Japanese, "开发");
        filler.request(Language::English, "开发");

        let json = state.lock().unwrap().take_request_json(8).unwrap();
        let outbound: Value = serde_json::from_str(&json).unwrap();
        let id = outbound["id"].as_u64().unwrap();
        let sent = body(&outbound);
        assert_eq!(
            sent["messages"][1]["content"],
            r#"{"words":["青简","开发"]}"#
        );

        let reply = response(json!({ "items": [
            { "w": "青简", "pos": "n.", "senses": [{ "t": "bamboo slip" }] },
        ] }));
        assert_eq!(state.lock().unwrap().push_response(id + 1, 200, &reply), 0);
        assert_eq!(state.lock().unwrap().push_response(id, 200, &reply), 1);
        let out = filler.poll();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].word, "青简");
        assert_eq!(out[0].translation.senses()[0].text, "bamboo slip");
        assert_eq!(
            out[0].translation.senses()[0].part_of_speech,
            Some(PartOfSpeech::Noun)
        );

        let json = state.lock().unwrap().take_request_json(8).unwrap();
        let outbound: Value = serde_json::from_str(&json).unwrap();
        let sent = body(&outbound);
        assert_eq!(sent["messages"][1]["content"], r#"{"words":["开发"]}"#);
        assert!(state.lock().unwrap().take_request_json(8).is_none());
    }
}
