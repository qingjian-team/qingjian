//! 双拼与形码方案列表、键帽、导入与移除的 JNI 出口：不要句柄，壳在设置页与建键盘时取。

use qingjian_mobile::schemes::{self, SchemeRequest};
use std::panic::catch_unwind;
use std::path::Path;

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::jstring;

/// [`crate::ShuangpinChoice`] 列表的 JSON（内置九套）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_shuangpinChoices<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
) -> jstring {
    let Ok(choices) = catch_unwind(crate::shuangpin_choices) else {
        return std::ptr::null_mut();
    };
    let json = serde_json::to_string(&choices).expect("方案列表总能序列化");
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// `scheme` 的 [`crate::ShuangpinKeycap`] 列表 JSON；认不出的内置方案是空数组。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_shuangpinKeycaps<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    scheme: JString<'local>,
) -> jstring {
    let Ok(scheme) = env.get_string(&scheme).map(String::from) else {
        return std::ptr::null_mut();
    };
    let Ok(keycaps) = catch_unwind(|| crate::shuangpin_keycaps(&scheme)) else {
        return std::ptr::null_mut();
    };
    let json = serde_json::to_string(&keycaps).expect("键帽总能序列化");
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// `scheme` 在 `user_dir` 下的 [`crate::ShuangpinKeycap`] 列表 JSON（支持内置与自定义双拼）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_shuangpinKeycapsIn<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    scheme: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(scheme)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&scheme).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let Ok(keycaps) =
        catch_unwind(|| crate::shuangpin_keycaps_in(Some(Path::new(&user_dir)), &scheme))
    else {
        return std::ptr::null_mut();
    };
    let json = serde_json::to_string(&keycaps).expect("键帽总能序列化");
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// 双拼与形码方案列表 / 导入 / 移除（请求 JSON：`{"import":"/path","id_hint":"...","remove":"id"}`）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_schemes<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    data_dir: JString<'local>,
    user_dir: JString<'local>,
    request: JString<'local>,
) -> jstring {
    let (Ok(data_dir), Ok(user_dir), Ok(request)) = (
        env.get_string(&data_dir).map(String::from),
        env.get_string(&user_dir).map(String::from),
        env.get_string(&request).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let request: SchemeRequest = serde_json::from_str(&request).unwrap_or_default();
    let Ok(page) =
        catch_unwind(|| schemes::manage(Path::new(&data_dir), Path::new(&user_dir), request))
    else {
        return std::ptr::null_mut();
    };
    let json = serde_json::to_string(&page).expect("方案页总能序列化");
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}
