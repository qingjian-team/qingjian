//! 同一套汉字字体的几个地区版本（苹方简 / 繁 / 港 / 澳、Noto Sans CJK 简 / 繁 / 港 / 日 / 韩、微软雅黑 / 正黑、宋体简 / 繁）
//! 都加载着，交给 cosmic-text 时每组只留 locale 那一版；一组里没有对得上的就整组去掉，交给这门语言自己的字体。
//! 只有一个地区版本的字体（冬青黑体简）也成一组：标点按简体规范画，别的 locale 下让开。
//! 留下的字族按组的顺序接进回退表（`fallback.rs`），只有全角标点的一段也落到这一版。

use cosmic_text::fontdb::Database;

/// 一组地区版本：字族名前缀 → 地区。按字族名开头比，字族名还可能带 `UI`、字重（`Microsoft YaHei UI`、`Noto Sans CJK SC Regular`）。
const GROUPS: [&[(&str, &str)]; 6] = [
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
    &[
        ("Source Han Sans SC", "SC"),
        ("Source Han Sans CN", "SC"),
        ("Source Han Sans TC", "TC"),
        ("Source Han Sans TW", "TC"),
        ("Source Han Sans HC", "HK"),
        ("Source Han Sans HK", "HK"),
        ("Source Han Sans JP", "JP"),
        ("Source Han Sans K", "KR"),
        // 合集里日文版不带后缀，前缀比上面的都短，放最后
        ("Source Han Sans", "JP"),
    ],
    &[("Microsoft YaHei", "SC"), ("Microsoft JhengHei", "TC")],
    &[("Hiragino Sans GB", "SC")],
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

/// 只留 locale 那一版之后库里的汉字字族，按组的顺序（无衬线在前、宋体最后），每张面取第一个字族名。
pub(super) fn locale_families(db: &Database) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for group in GROUPS {
        for face in db.faces() {
            let Some((name, _)) = face.families.first() else {
                continue;
            };
            if region_in(group, name).is_some() && !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names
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
        assert_eq!(region_in(GROUPS[3], "Microsoft YaHei UI"), Some("SC"));
        assert_eq!(region_in(GROUPS[1], "Noto Sans CJK KR Regular"), Some("KR"));
        assert_eq!(
            region_in(GROUPS[2], "Source Han Sans SC Regular"),
            Some("SC")
        );
        assert_eq!(region_in(GROUPS[2], "Source Han Sans CN"), Some("SC"));
        assert_eq!(region_in(GROUPS[2], "Source Han Sans"), Some("JP"));
        assert_eq!(region_in(GROUPS[2], "Source Han Sans KR"), Some("KR"));
        assert_eq!(region_in(GROUPS[0], "PingFangUI"), None);
        assert_eq!(region_in(GROUPS[4], "Hiragino Sans GB"), Some("SC"));
    }
}
