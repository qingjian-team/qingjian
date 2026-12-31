//! 补齐字族缺的字重。cosmic-text 挑字体只认字重完全相等的面（可变字体除外）：微软雅黑只有 290 / 400 / 700，
//! 要 500 / 600 时整个字族被筛掉，汉字逐字落到恰好有这档字重的 Yu Gothic，一句话里中日字形、大小混排。
//! 这里给每个字族缺的字重按 50 一档补登记一张面，指向按 CSS 字重匹配规则挑出的真实面；数据与原面共用同一份文件映射，不另读。
//! macOS 的楷体、圆体等把常规、粗、黑几张面全标成 400，补的时候按面的名字认它实际多粗。

use std::collections::HashMap;

use cosmic_text::fontdb::{Database, ID, Stretch, Style, Weight};

/// 补登记的面。字体库加载了新文件就整批删掉重补，免得旧的补位挡住新来的真实字重。
#[derive(Default)]
pub(crate) struct WeightAliases {
    ids: Vec<ID>,
}

impl WeightAliases {
    pub(crate) fn refresh(&mut self, db: &mut Database) {
        for id in self.ids.drain(..) {
            db.remove_face(id);
        }
        // 按字族在库里第一次出现的顺序补：补的面排在库尾，回退挑字体时按库里的顺序找，顺序要每次一样
        let mut slots: HashMap<(String, Style, Stretch), usize> = HashMap::new();
        let mut groups: Vec<Vec<Face>> = Vec::new();
        for face in db.faces() {
            let Some((family, _)) = face.families.first() else {
                continue;
            };
            let slot = *slots
                .entry((family.clone(), face.style, face.stretch))
                .or_insert_with(|| {
                    groups.push(Vec::new());
                    groups.len() - 1
                });
            groups[slot].push(Face {
                id: face.id,
                marked: face.weight.0,
                named: weight_in_name(&face.post_script_name),
            });
        }
        for faces in &groups {
            let marked: Vec<u16> = faces.iter().map(|face| face.marked).collect();
            let weights = drawn_weights(faces);
            for target in (100..=900).step_by(50) {
                if marked.contains(&target) {
                    continue;
                }
                let Some(nearest) = nearest_weight(&weights, target) else {
                    continue;
                };
                let Some(at) = weights.iter().position(|&weight| weight == nearest) else {
                    continue;
                };
                let Some(mut info) = db.face(faces[at].id).cloned() else {
                    continue;
                };
                info.weight = Weight(target);
                self.ids.push(db.push_face_info(info));
            }
        }
    }
}

/// 字族里的一张面。
struct Face {
    id: ID,

    /// 字体文件里标的字重。
    marked: u16,

    /// 名字里写的字重。
    named: Option<u16>,
}

/// 各面实际的字重：几张面标的全一样、名字里又写着不同的，按名字；其余按标的。
fn drawn_weights(faces: &[Face]) -> Vec<u16> {
    let same = faces.len() > 1 && faces.iter().all(|face| face.marked == faces[0].marked);
    faces
        .iter()
        .map(|face| face.named.filter(|_| same).unwrap_or(face.marked))
        .collect()
}

/// PostScript 名最后一段（`STKaitiSC-Bold`、`HannotateSC-W7`）写的字重。
fn weight_in_name(name: &str) -> Option<u16> {
    Some(match name.rsplit_once('-')?.1 {
        "Thin" => 100,
        "Ultralight" | "UltraLight" | "ExtraLight" => 200,
        "Light" | "W3" => 300,
        "Regular" => 400,
        "Medium" | "W5" => 500,
        "Semibold" | "SemiBold" | "W6" => 600,
        "Bold" | "W7" => 700,
        "Heavy" | "ExtraBold" | "W8" => 800,
        "Black" | "W9" => 900,
        _ => return None,
    })
}

/// CSS 的字重匹配：要 400～500 先往上找到 500，再往下、再往 500 以上；要更细的先往下；要更粗的先往上。
fn nearest_weight(weights: &[u16], target: u16) -> Option<u16> {
    let below = || weights.iter().copied().filter(|&w| w < target).max();
    let above = |from: u16| weights.iter().copied().filter(|&w| w > from).min();
    if (400..=500).contains(&target) {
        weights
            .iter()
            .copied()
            .filter(|&w| w > target && w <= 500)
            .min()
            .or_else(below)
            .or_else(|| above(500))
    } else if target < 400 {
        below().or_else(|| above(target))
    } else {
        above(target).or_else(below)
    }
}

#[cfg(test)]
mod tests {
    use cosmic_text::fontdb::ID;

    use super::{Face, drawn_weights, nearest_weight, weight_in_name};

    #[test]
    fn follows_css_weight_matching() {
        let yahei = [290, 400, 700];
        assert_eq!(nearest_weight(&yahei, 300), Some(290));
        assert_eq!(nearest_weight(&yahei, 500), Some(400));
        assert_eq!(nearest_weight(&yahei, 600), Some(700));
        assert_eq!(nearest_weight(&yahei, 100), Some(290));
        assert_eq!(nearest_weight(&yahei, 900), Some(700));

        let segoe = [300, 350, 400, 600, 700, 900];
        assert_eq!(nearest_weight(&segoe, 500), Some(400));
        assert_eq!(nearest_weight(&segoe, 800), Some(900));
        assert_eq!(nearest_weight(&[400, 500], 450), Some(500));
        assert_eq!(nearest_weight(&[], 400), None);
    }

    /// 楷体的几张面都标 400：按名字分出粗细；标得不一样的字族照标的来。
    #[test]
    fn faces_marked_alike_are_told_apart_by_name() {
        let faces = |list: &[(&str, u16)]| -> Vec<Face> {
            list.iter()
                .map(|&(name, marked)| Face {
                    id: ID::dummy(),
                    marked,
                    named: weight_in_name(name),
                })
                .collect()
        };
        let kaiti = faces(&[
            ("STKaitiSC-Regular", 400),
            ("STKaitiSC-Bold", 400),
            ("STKaitiSC-Black", 400),
        ]);
        assert_eq!(drawn_weights(&kaiti), [400, 700, 900]);
        let marked = faces(&[("Demo-Regular", 400), ("Demo-Bold", 600)]);
        assert_eq!(drawn_weights(&marked), [400, 600]);
        assert_eq!(drawn_weights(&faces(&[("Demo-Bold", 400)])), [400]);
    }

    /// 简体界面里 300 / 500 / 600 的汉字都用雅黑，不逐字混进 Yu Gothic。
    #[cfg(target_os = "windows")]
    #[test]
    fn han_keeps_yahei_at_every_weight() {
        use crate::color::Color;
        use crate::fonts::FontLibrary;
        use crate::text::font::{FontSpec, FontWeight};
        use crate::text::{TextPainter, TextStyle};

        let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
        for weight in [300, 400, 500, 600, 700] {
            let mut style =
                TextStyle::new(FontSpec::new(16.0, 20.0), 16.0, Color::rgb(0, 0, 0), 1.0);
            style.weight = FontWeight(weight);
            let families = text.trace_families("生词本自定义短语", &style);
            assert!(
                families
                    .iter()
                    .all(|name| name.starts_with("Microsoft YaHei")),
                "{weight}: {families:?}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_han_keeps_primary_sc_family_and_varies_weight() {
        use crate::canvas::Canvas;
        use crate::color::Color;
        use crate::fonts::FontLibrary;
        use crate::text::font::{FontSpec, FontWeight};
        use crate::text::{TextPainter, TextStyle};

        let library = FontLibrary::system("zh-CN").unwrap();
        let mut text = TextPainter::new(library);
        let mut han_families = Vec::new();
        let mut han_ink = Vec::new();
        let mut latin_ink = Vec::new();
        for weight in (100..=900).step_by(100) {
            let mut style =
                TextStyle::new(FontSpec::new(32.0, 40.0), 16.0, Color::rgb(0, 0, 0), 1.0);
            style.weight = FontWeight(weight);
            let f_han = text.trace_families("青简输入法自定义短语", &style);
            let mut c_han = Canvas::new(400, 60).unwrap();
            text.draw(&mut c_han, "青简输入法", &style, 0.0, 0.0);
            let ink_han: u64 = c_han
                .pixmap()
                .pixels()
                .iter()
                .map(|p| u64::from(p.alpha()))
                .sum();
            let mut c_lat = Canvas::new(400, 60).unwrap();
            text.draw(&mut c_lat, "Qingjian 123", &style, 0.0, 0.0);
            let ink_lat: u64 = c_lat
                .pixmap()
                .pixels()
                .iter()
                .map(|p| u64::from(p.alpha()))
                .sum();
            han_families.push((weight, f_han));
            han_ink.push((weight, ink_han));
            latin_ink.push((weight, ink_lat));
        }
        // 所有字重汉字都落在同一个简体黑体字族（PingFang SC，找不到或画不出时兜底 Hiragino Sans GB）
        let first_family = &han_families[0].1;
        assert_eq!(
            first_family.len(),
            1,
            "unexpected mixed families: {han_families:?}"
        );
        for (weight, families) in &han_families {
            assert_eq!(families, first_family, "weight {weight} switched family");
        }
        // 细字重到粗字重墨水面积单调不减，且两端有明显差异
        assert!(
            han_ink.windows(2).all(|w| w[0].1 <= w[1].1),
            "han ink decreased: {han_ink:?}"
        );
        assert!(
            latin_ink.windows(2).all(|w| w[0].1 <= w[1].1),
            "latin ink decreased: {latin_ink:?}"
        );
        assert!(
            han_ink.last().unwrap().1 > han_ink.first().unwrap().1,
            "han ink did not grow: {han_ink:?}"
        );
        assert!(
            latin_ink.last().unwrap().1 > latin_ink.first().unwrap().1,
            "latin ink did not grow: {latin_ink:?}"
        );
    }
}
