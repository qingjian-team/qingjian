//! 同一套汉字字体的几个地区版本（苹方简 / 繁 / 港 / 澳、Noto Sans CJK 简 / 繁 / 港 / 日 / 韩、微软雅黑 / 正黑、宋体简 / 繁）
//! 都加载着，交给 cosmic-text 时每组只留 locale 那一版；一组里没有对得上的就整组去掉，交给这门语言自己的字体。
//!
//! cosmic-text 只在一段文字认得出是汉字时才按 locale 回退表挑字族；整段只有全角标点（「，。」）时不按 locale，
//! 落到库里第一个有这个字的面（苹方集合里排第一的是港版、Noto 是日版），标点就画到字格正中。每组只留一版之后，怎么回退都是对的那版。

use cosmic_text::fontdb::Database;

/// 一组地区版本：字族名前缀 → 地区。按字族名开头比，字族名还可能带 `UI`、字重（`Microsoft YaHei UI`、`Noto Sans CJK SC Regular`）。
const GROUPS: [&[(&str, &str)]; 4] = [
    &[
        ("PingFang SC", "SC"),
        ("PingFang TC", "TC"),
        ("PingFang HK", "HK"),
        ("PingFang MO", "MO"),
    ],
    &[
        ("Noto Sans CJK SC", "SC"),
        ("Noto Sans CJK TC", "TC"),
        ("Noto Sans CJK HK", "HK"),
        ("Noto Sans CJK JP", "JP"),
        ("Noto Sans CJK KR", "KR"),
    ],
    &[("Microsoft YaHei", "SC"), ("Microsoft JhengHei", "TC")],
    &[("Songti SC", "SC"), ("Songti TC", "TC")],
];

/// locale 想要的地区，按优先顺序；组里没有前一个就用后一个（Noto 没有澳门版，雅黑 / 正黑没有港版）。
fn preferred_regions(locale: &str) -> &'static [&'static str] {
    match locale {
        l if l.starts_with("ja") => &["JP"],
        l if l.starts_with("ko") => &["KR"],
        l if l.starts_with("zh-MO") => &["MO", "HK", "TC"],
        l if l.starts_with("zh-HK") => &["HK", "TC"],
        l if l.starts_with("zh-TW") => &["TC"],
        _ => &["SC"],
    }
}

/// 字族名属于这组的哪个地区。
fn region_in(group: &[(&str, &'static str)], family: &str) -> Option<&'static str> {
    group
        .iter()
        .find(|(prefix, _)| family.starts_with(prefix))
        .map(|(_, region)| *region)
}

pub(super) fn keep_locale_region(db: &mut Database, locale: &str) {
    let preferred = preferred_regions(locale);
    let mut removed = Vec::new();
    for group in GROUPS {
        let face_region =
            |families: &[(String, _)]| families.iter().find_map(|(name, _)| region_in(group, name));
        let present: Vec<&str> = db
            .faces()
            .filter_map(|face| face_region(&face.families))
            .collect();
        let keep = preferred.iter().find(|region| present.contains(region));
        removed.extend(
            db.faces()
                .filter(|face| {
                    face_region(&face.families).is_some_and(|region| Some(&region) != keep)
                })
                .map(|face| face.id),
        );
    }
    for id in removed {
        db.remove_face(id);
    }
}

#[cfg(test)]
mod tests {
    use super::{GROUPS, preferred_regions, region_in};

    #[test]
    fn locale_picks_region_with_fallbacks() {
        assert_eq!(preferred_regions("zh-CN"), ["SC"]);
        assert_eq!(preferred_regions("vi"), ["SC"]);
        assert_eq!(preferred_regions("zh-TW"), ["TC"]);
        assert_eq!(preferred_regions("zh-MO"), ["MO", "HK", "TC"]);
        assert_eq!(preferred_regions("ja"), ["JP"]);
    }

    #[test]
    fn family_names_with_suffixes_match_their_region() {
        assert_eq!(region_in(GROUPS[2], "Microsoft YaHei UI"), Some("SC"));
        assert_eq!(region_in(GROUPS[1], "Noto Sans CJK KR Regular"), Some("KR"));
        assert_eq!(region_in(GROUPS[0], "PingFangUI"), None);
    }
}
