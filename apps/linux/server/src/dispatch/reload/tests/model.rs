//! 本地模型热加载：知意仅换档不卸载权重，切模型 / 换版本 / 关开关卸载旧模型，原地下载模型无需改配置即可发现。

use std::sync::Arc;
use std::time::{Duration, Instant};

use qingjian_core::sentence::SentenceScorer;
use qingjian_core::{ChoiceModel, ChoiceTier};

use super::{poll, set_mtime, temp_dir, watched, write_config};

struct DummyChoice;

impl ChoiceModel for DummyChoice {
    fn align(&self, _keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        Some(vec![1; syllables.len()])
    }

    fn letter_units(&self, keys: &str) -> Vec<u32> {
        vec![1; keys.len()]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        vec![0.0; texts.len()]
    }
}

struct DummySentence;

impl SentenceScorer for DummySentence {
    fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
        vec![0.0; texts.len()]
    }
}

#[test]
fn zhiyi_tier_reload_updates_tier_without_unloading_model() {
    let dir = temp_dir("zhiyi-tier");
    let mut router = watched(
        &dir,
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\nzhiyi_tier = \"balanced\"\n",
    );
    router.attach_choice_model(Arc::new(DummyChoice));
    assert!(router.has_choice_model());
    assert_eq!(router.choice_tier(), ChoiceTier::Balanced);

    write_config(
        &dir.join("config.toml"),
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\nzhiyi_tier = \"accurate\"\n",
        200,
    );
    poll(&mut router);
    assert!(router.has_choice_model());
    assert_eq!(router.choice_tier(), ChoiceTier::Accurate);

    write_config(
        &dir.join("config.toml"),
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\nzhiyi_tier = \"saver\"\n",
        300,
    );
    poll(&mut router);
    assert!(router.has_choice_model());
    assert_eq!(router.choice_tier(), ChoiceTier::Saver);

    // 换知意版本必须卸掉旧权重
    write_config(
        &dir.join("config.toml"),
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-feather\"\nzhiyi_tier = \"saver\"\n",
        400,
    );
    poll(&mut router);
    assert!(!router.has_choice_model());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn switching_models_and_disabling_unloads_previous_model() {
    let dir = temp_dir("model-switch");
    let mut router = watched(&dir, "[model]\nenabled = true\nname = \"zhiyi\"\n");
    router.attach_choice_model(Arc::new(DummyChoice));
    assert!(router.has_choice_model());

    write_config(
        &dir.join("config.toml"),
        "[model]\nenabled = true\nname = \"tongbian\"\n",
        200,
    );
    poll(&mut router);
    assert!(!router.has_choice_model());

    router.attach_sentence_scorer(Box::new(DummySentence));
    assert!(router.has_sentence_scorer());

    write_config(
        &dir.join("config.toml"),
        "[model]\nenabled = true\nname = \"zhiyi\"\n",
        300,
    );
    poll(&mut router);
    assert!(!router.has_sentence_scorer());

    router.attach_choice_model(Arc::new(DummyChoice));
    write_config(
        &dir.join("config.toml"),
        "[model]\nenabled = false\nname = \"zhiyi\"\n",
        400,
    );
    poll(&mut router);
    assert!(!router.has_choice_model());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn in_place_zhiyi_download_triggers_reload_without_config_edit() {
    let dir = temp_dir("zhiyi-download");
    let mut router = watched(
        &dir,
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\n",
    );
    assert!(router.applied_model_stamp.is_empty());

    let weights = dir.join("downloads/models/zhiyi-flash/model.safetensors");
    std::fs::create_dir_all(weights.parent().unwrap()).unwrap();
    std::fs::write(&weights, b"").unwrap();
    set_mtime(&weights, 200);

    poll(&mut router);
    assert!(!router.applied_model_stamp.is_empty());

    // 等后台加载线程收尾后再删临时目录，避免与读盘并发
    let deadline = Instant::now() + Duration::from_secs(3);
    while router.model_loader.is_some() {
        assert!(Instant::now() < deadline, "model loader did not finish");
        std::thread::sleep(Duration::from_millis(5));
        router.tick();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
