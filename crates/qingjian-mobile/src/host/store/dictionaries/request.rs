//! 词库页发来的请求。

use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
pub(in crate::host::store) struct DictionaryRequest {
    #[serde(default)]
    pub(in crate::host::store) import: Option<String>,
    #[serde(default)]
    pub(in crate::host::store) remove: Option<String>,
}
