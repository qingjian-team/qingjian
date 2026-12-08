//! 交给 cosmic-text 的回退表：平台自带的表上补一份按 locale 挑过的汉字字族。
//!
//! cosmic-text 只在一段文字认得出是汉字时才查汉字回退表；整段只有全角标点（「，。」）、全角符号时，
//! 查完通用回退表（SF、Menlo、表情…）就按字体库顺序拿第一张有这个字的面，落到哪家字体全凭加载顺序。
//! 这里把 locale 那一版的汉字字族接在通用回退表后面，汉字回退表也换成同一份，标点和汉字落到同一家、同一个地区版本。

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use cosmic_text::{Fallback, PlatformFallback};
use unicode_script::Script;

pub(super) struct LocaleFallback {
    common: Vec<&'static str>,

    /// 汉字回退：locale 那一版的字族在前，平台表里的跟在后面（日文、韩文字体从这里来）。
    han: Vec<&'static str>,
}

impl LocaleFallback {
    /// `families` 是字体库里 locale 那一版的汉字字族，按优先顺序。
    pub(super) fn new(locale: &str, families: &[String]) -> Self {
        let mut han: Vec<&'static str> = families.iter().map(|name| intern(name)).collect();
        for &name in PlatformFallback.script_fallback(Script::Han, locale) {
            if !han.contains(&name) {
                han.push(name);
            }
        }
        let mut common = PlatformFallback.common_fallback().to_vec();
        for &name in &han {
            if !common.contains(&name) {
                common.push(name);
            }
        }
        Self { common, han }
    }
}

impl Fallback for LocaleFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &self.common
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        PlatformFallback.forbidden_fallback()
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        match script {
            Script::Han => &self.han,
            _ => PlatformFallback.script_fallback(script, locale),
        }
    }
}

/// cosmic-text 的回退表要 `&'static str`；字族名只有几十个，留一份常驻，换 locale 时不重复占用。
fn intern(name: &str) -> &'static str {
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut names = NAMES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(&known) = names.get(name) {
        return known;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(leaked);
    leaked
}
