//! 主题的字体表：缺省字族与各命名样式的回退链进引擎的字族表（[`FamilyTable`]），命名样式里只存序号。
//! 加载主题时建一次；画笔按序号查链、挑第一个装了的字族。

use std::collections::HashMap;
use std::sync::Arc;

use bamboo_slip::{FamilyChain, FamilyId, FamilyList, FamilyTable, FontSpec};

use crate::theme::UserFonts;
use crate::theme::file::{FontStyle, TextSettings};

/// 设置里选了字体时改用它的样式：候选、注释、序号、拼音这些显示输入内容的字。
/// 标语这类装饰字（樱花的 Georgia 斜体）仍按主题写的字族。
const USER_FONT_STYLES: [&str; 4] = ["candidate", "annotation", "index", "preedit"];

#[derive(Debug, Default)]
pub(crate) struct FontFamilies {
    /// 回退链，交给画笔；同一主题的浅色 / 深色共用这一份。
    table: Arc<FamilyTable>,

    /// 命名样式（点），字族已换成序号。
    styles: HashMap<String, FontSpec>,

    /// 见 [`Self::preedit`]。
    preedit: Option<FamilyId>,

    /// 见 [`Self::annotation`]。
    annotation: Option<FamilyId>,

    /// 见 [`Self::index`]。
    index: Option<FamilyId>,
}

/// 设置里选的字族接上界面字体兜底；空串是没选。
fn chosen(font: &str) -> Option<FamilyList> {
    let font = font.trim();
    (!font.is_empty()).then(|| FamilyList(vec![font.to_owned(), FamilyList::SYSTEM.to_owned()]))
}

/// 单独给某一类文字（拼音、序号）选了字体时把它插到回退链最前，且不再套候选英文字体，
/// 否则拉丁拼音或数字会被候选英文字体截走，看起来像没生效。
fn override_chain(style: FamilyChain, font: &str) -> Option<FamilyChain> {
    let font = font.trim();
    if font.is_empty() {
        return None;
    }
    let mut main = vec![font.to_owned()];
    main.extend(style.main.0);
    Some(FamilyChain {
        main: FamilyList(main),
        latin: None,
    })
}

/// 在 `annotation` 样式的回退链上换掉用户给译文选的那几样；都没选为 `None`。
/// 选的字体没装时接着用样式原来的链。
fn annotation_chain(style: FamilyChain, fonts: &UserFonts) -> Option<FamilyChain> {
    let (own, own_latin) = (chosen(&fonts.annotation), chosen(&fonts.annotation_latin));
    match (own, own_latin) {
        (None, None) => None,
        (None, latin) => Some(FamilyChain { latin, ..style }),
        (Some(_), latin) => {
            let mut main = vec![fonts.annotation.trim().to_owned()];
            main.extend(style.main.0);
            Some(FamilyChain {
                main: FamilyList(main),
                latin,
            })
        }
    }
}

impl FontFamilies {
    /// `fonts` 是设置里选的字体：主题的缺省字族与 [`USER_FONT_STYLES`] 换成候选字体，译文另有一条（[`Self::annotation`]）。
    pub(crate) fn new(text: &TextSettings, fonts: &UserFonts) -> Self {
        let user_font = chosen(&fonts.candidate);
        let latin = chosen(&fonts.candidate_latin);
        let themed = |family: &Option<FamilyList>| FamilyChain {
            main: user_font
                .clone()
                .or_else(|| family.clone())
                .unwrap_or_else(FamilyList::system),
            latin: latin.clone(),
        };
        let default = themed(&text.family);
        let mut table = FamilyTable::new(default.clone());
        // 按样式名排，字族表的顺序（也是壳查字体的顺序）每次加载都一样
        let mut named: Vec<_> = text.styles.iter().collect();
        named.sort_by(|a, b| a.0.cmp(b.0));
        let mut preedit_base = None;
        let mut annotation = default.clone();
        let mut index_base = default.clone();
        let styles = named
            .into_iter()
            .map(|(name, spec)| {
                let chain = match &spec.family {
                    None => default.clone(),
                    own if USER_FONT_STYLES.contains(&name.as_str()) => themed(own),
                    Some(own) => own.clone().into(),
                };
                if name == "preedit" {
                    preedit_base = Some(chain.clone());
                } else if name == "annotation" {
                    annotation = chain.clone();
                } else if name == "index" {
                    index_base = chain.clone();
                }
                let font = FontSpec {
                    size: spec.size,
                    line_height: spec.line_height,
                    weight: spec.weight,
                    italic: spec.style == FontStyle::Italic,
                    family: table.intern(chain),
                };
                (name.clone(), font)
            })
            .collect();
        let preedit = override_chain(
            preedit_base.unwrap_or_else(|| annotation.clone()),
            &fonts.preedit,
        )
        .map(|chain| table.intern(chain));
        let annotation = annotation_chain(annotation, fonts).map(|chain| table.intern(chain));
        let index = override_chain(index_base, &fonts.index).map(|chain| table.intern(chain));
        Self {
            table: Arc::new(table),
            styles,
            preedit,
            annotation,
            index,
        }
    }

    /// 拼音行单独选了字体时用的回退链；没选为 `None`，照节点自己的样式。
    pub(crate) fn preedit(&self) -> Option<FamilyId> {
        self.preedit
    }

    /// 译文单独选了字体时用的回退链；没选为 `None`，照节点自己的样式。
    pub(crate) fn annotation(&self) -> Option<FamilyId> {
        self.annotation
    }

    /// 序号与页码单独选了字体时用的回退链；没选为 `None`，照节点自己的样式。
    pub(crate) fn index(&self) -> Option<FamilyId> {
        self.index
    }

    pub(crate) fn style(&self, name: &str) -> Option<FontSpec> {
        self.styles.get(name).copied()
    }

    pub(crate) fn table(&self) -> &Arc<FamilyTable> {
        &self.table
    }
}

#[cfg(test)]
mod tests {
    use crate::theme::file::FontRef;
    use crate::theme::{TextWeights, Theme, UserFonts};

    fn picked() -> UserFonts {
        UserFonts {
            candidate: "Kaiti SC".to_owned(),
            ..UserFonts::default()
        }
    }

    fn theme(text: &str) -> Theme {
        let json = format!(
            r#"{{ "extends": "qingjian", "schema": 1, "meta": {{ "id": "t", "name": "t" }}, "text": {text} }}"#
        );
        Theme::from_json(&json, false).unwrap()
    }

    #[test]
    fn styles_without_family_use_theme_default() {
        let theme = theme(r#"{ "family": ["Songti SC", "system"] }"#);
        let candidate = theme.font("candidate");
        assert_eq!(candidate.family.0, 0);
        assert_eq!(
            theme.families().chains()[0].main.0,
            ["Songti SC".to_owned(), "system".to_owned()]
        );
        assert_eq!(theme.font_families(), ["Songti SC"]);
    }

    #[test]
    fn same_chain_shares_one_id_and_italic_parses() {
        let theme = theme(
            r#"{ "styles": {
                "candidate": { "size": 16, "line_height": 19, "family": "Songti SC" },
                "annotation": { "size": 12, "line_height": 15, "family": ["Songti SC"] },
                "index": { "size": 12, "line_height": 15, "family": "Georgia", "style": "italic" }
            } }"#,
        );
        let (candidate, annotation, index) = (
            theme.font("candidate"),
            theme.font("annotation"),
            theme.font("index"),
        );
        assert_eq!(candidate.family, annotation.family);
        assert_ne!(candidate.family, index.family);
        assert!(index.italic && !candidate.italic);
        assert_eq!(theme.font_families(), ["Songti SC", "Georgia"]);
    }

    #[test]
    fn inline_font_keeps_family_and_can_switch_style() {
        let theme = theme(
            r#"{ "styles": { "candidate": { "size": 16, "line_height": 19, "family": "Georgia" } } }"#,
        );
        let font: FontRef =
            serde_json::from_str(r#"{ "base": "candidate", "size": 20, "style": "italic" }"#)
                .unwrap();
        let spec = theme.font_ref(&font);
        assert_eq!(spec.family, theme.font("candidate").family);
        assert!(spec.italic);
        assert_eq!(spec.size, 20.0);
    }

    /// #957：设置里选了字体，写死字族的主题也换成它；装饰字照旧。
    #[test]
    fn user_font_replaces_theme_families_for_text_styles() {
        let system = |theme: &Theme, name: &str| {
            let id = theme.font(name).family.0;
            theme.families().chains()[id as usize].main.0.clone()
        };
        let sakura = Theme::builtin("sakura", false).unwrap();
        assert_eq!(system(&sakura, "candidate")[0], "Songti SC");
        let sakura = sakura.with_user_fonts(picked());
        for name in ["candidate", "annotation", "index", "preedit"] {
            assert_eq!(system(&sakura, name), ["Kaiti SC", "system"], "{name}");
        }
        assert_eq!(system(&sakura, "tagline")[0], "Georgia");

        let dafeiyu = Theme::builtin("dafeiyu", false)
            .unwrap()
            .with_user_fonts(picked());
        assert_eq!(system(&dafeiyu, "candidate"), ["Kaiti SC", "system"]);
        assert_eq!(system(&dafeiyu, "status"), ["Kaiti SC", "system"]);
        // 关掉（选回缺省字体）恢复主题的字族
        assert_eq!(
            system(&dafeiyu.with_user_fonts(UserFonts::default()), "candidate")[0],
            "PingFang SC"
        );
    }

    /// 译文与英文字体各自的跟随规则：译文的字体只落在译文上，拼音这些用 `annotation` 样式的不跟。
    #[test]
    fn annotation_and_latin_fonts_follow_the_candidate_until_chosen() {
        let font: FontRef = serde_json::from_str(r#""annotation""#).unwrap();
        // (译文字体, 译文英文字体)
        let annotation = |fonts: UserFonts| {
            let theme = Theme::light().with_user_fonts(fonts);
            let chain = |id: bamboo_slip::FamilyId| {
                let chain = theme.families().chains()[usize::from(id.0)].clone();
                (
                    chain.main.0[0].clone(),
                    chain.latin.map(|latin| latin.0[0].clone()),
                )
            };
            (
                chain(theme.annotation_font_ref(&font).family),
                chain(theme.font_ref(&font).family),
            )
        };
        let own = |name: &str| name.to_owned();
        let latin = UserFonts {
            candidate_latin: own("Avenir Next"),
            ..picked()
        };
        let candidate = (own("Kaiti SC"), Some(own("Avenir Next")));
        assert_eq!(
            annotation(latin.clone()),
            (candidate.clone(), candidate.clone())
        );
        let translated = UserFonts {
            annotation: own("Songti SC"),
            ..latin.clone()
        };
        assert_eq!(
            annotation(translated.clone()),
            ((own("Songti SC"), None), candidate.clone())
        );
        let both = UserFonts {
            annotation_latin: own("Georgia"),
            ..translated
        };
        assert_eq!(
            annotation(both),
            ((own("Songti SC"), Some(own("Georgia"))), candidate.clone())
        );
        let latin_only = UserFonts {
            annotation_latin: own("Georgia"),
            ..latin
        };
        assert_eq!(
            annotation(latin_only),
            ((own("Kaiti SC"), Some(own("Georgia"))), candidate)
        );
    }

    /// 译文字重只改译文；节点自己写了字重的不动。
    #[test]
    fn annotation_weight_applies_to_translations_only() {
        let theme = Theme::light().with_text_weights(TextWeights {
            annotation: Some(700),
            ..TextWeights::default()
        });
        let named: FontRef = serde_json::from_str(r#""annotation""#).unwrap();
        assert_eq!(theme.annotation_font_ref(&named).weight.0, 700);
        assert_eq!(theme.font_ref(&named), Theme::light().font_ref(&named));
        let written: FontRef =
            serde_json::from_str(r#"{ "base": "annotation", "weight": "semibold" }"#).unwrap();
        assert_eq!(theme.annotation_font_ref(&written).weight.0, 600);
    }

    #[test]
    fn builtin_theme_families() {
        for theme in Theme::builtins() {
            let families = theme.font_families();
            match theme.id() {
                // 候选宋体（mac / Windows 各一个名字），标语 Georgia 斜体
                "sakura" => assert_eq!(families, ["Songti SC", "SimSun", "Georgia"]),
                "dafeiyu" | "bocchi" => assert_eq!(families, ["PingFang SC", "Microsoft YaHei"]),
                // 「01」用 Avenir Next（mac）/ Segoe UI（Windows）
                "miku" => assert_eq!(
                    families,
                    ["PingFang SC", "Microsoft YaHei", "Avenir Next", "Segoe UI"]
                ),
                id => assert!(families.is_empty(), "{id}"),
            }
        }
    }
}
