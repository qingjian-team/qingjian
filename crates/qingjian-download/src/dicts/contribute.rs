//! `index.json` 顶层的 `contribute_url`：官网的词条投稿页。没有这一项时设置里不显示入口，页面上线或撤下只改清单。

use serde::Deserialize;

use crate::is_safe_link;

/// 投稿页只认官网的地址；末尾的斜杠不能省，否则 `https://qingjian.app.example.com` 也算。
const SITE: &str = "https://qingjian.app/";

#[derive(Deserialize)]
struct Contribute {
    #[serde(default)]
    contribute_url: Option<String>,
}

/// 与词库列表分开读：这一项写坏了只是不显示入口，词库照常列。
pub(super) fn contribute_url(bytes: &[u8]) -> Option<String> {
    serde_json::from_slice::<Contribute>(bytes)
        .ok()?
        .contribute_url
        .filter(|url| url.starts_with(SITE) && is_safe_link(url))
}

#[cfg(test)]
mod tests {
    use super::contribute_url;
    use crate::Listing;
    use crate::dicts::DictEntry;

    fn index(url: &str) -> String {
        format!(r#"{{"format": 1, "contribute_url": {url}, "dicts": []}}"#)
    }

    #[test]
    fn only_pages_on_our_site_are_offered() {
        assert_eq!(
            contribute_url(index(r#""https://qingjian.app/contribute""#).as_bytes()).as_deref(),
            Some("https://qingjian.app/contribute")
        );
        for other in [
            r#""""#,
            "null",
            "1",
            r#""http://qingjian.app/contribute""#,
            r#""https://qingjian.app.example.com/""#,
            r#""https://qingjian.app@example.com/""#,
            r#""https://example.com/contribute""#,
        ] {
            assert_eq!(contribute_url(index(other).as_bytes()), None, "{other}");
        }
        assert_eq!(contribute_url(br#"{"format": 1, "dicts": []}"#), None);
    }

    #[test]
    fn a_bad_link_does_not_hide_the_dictionaries() {
        assert!(DictEntry::parse(index("1").as_bytes()).is_ok());
    }
}
