//! 本进程按服务共用一份请求规则：联想、释义、翻译、测试连接被拒过的参数互相记得。

use std::sync::{Arc, Mutex, PoisonError};

use qingjian_predict::PredictConfig;
use qingjian_predict::chat::ChatPolicy;

/// 当前服务（接口地址、模型）与它的请求规则；换了服务就换一份新的。
static SHARED: Mutex<Option<(String, String, Arc<ChatPolicy>)>> = Mutex::new(None);

/// 这个服务的请求规则；推理强度用联网实现的缺省（关思考）。
pub(crate) fn shared_policy(base_url: &str, model: &str) -> Arc<ChatPolicy> {
    let (base_url, model) = (base_url.trim(), model.trim());
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((url, name, policy)) = shared.as_ref()
        && url == base_url
        && name == model
    {
        return Arc::clone(policy);
    }
    let policy = Arc::new(ChatPolicy::new(
        base_url,
        model,
        &PredictConfig::default().reasoning_effort,
    ));
    *shared = Some((base_url.to_owned(), model.to_owned(), Arc::clone(&policy)));
    policy
}
