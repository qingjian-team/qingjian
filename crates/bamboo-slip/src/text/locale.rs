//! 换 locale：汉字改用另一个地区的字形（简 / 繁 / 港 / 日 / 韩），输入法切简繁或切到别的语言时由使用方调。

#[cfg(not(target_os = "ios"))]
use cosmic_text::{Buffer, Metrics, SwashCache};

#[cfg(not(target_os = "ios"))]
use crate::fonts::WeightAliases;

use super::TextPainter;
#[cfg(not(target_os = "ios"))]
use super::load_font;

impl TextPainter {
    /// 当前的 locale。
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// 换成 `locale`（`zh-CN`、`zh-TW`、`zh-HK`、`ja`、`ko`…）；和现在一样就什么都不做。
    /// 从系统字体重建字体系统，再补回加载过的字体文件；字形与整形缓存全清，下一帧重新排版。
    pub fn set_locale(&mut self, locale: &str) {
        if self.locale == locale {
            return;
        }
        #[cfg(target_os = "ios")]
        {
            self.coretext.set_locale(locale);
            self.clear_shaped();
            self.locale = locale.to_owned();
        }
        #[cfg(not(target_os = "ios"))]
        {
            let mut font_system = self.library.font_system(locale);
            for path in &self.loaded {
                load_font(&mut font_system, path);
            }
            font_system.set_optical_size(self.optical_size);
            // 补出来的面记的是旧库的编号，新库是另一份清单，编号可能撞上别的面，先清掉再补
            self.weight_aliases = WeightAliases::default();
            self.weight_aliases.refresh(font_system.db_mut());
            self.buffer = Buffer::new(&mut font_system, Metrics::new(16.0, 19.0));
            self.font_system = font_system;
            self.cache = SwashCache::new();
            self.tracking.clear();
            self.fallback_checked.clear();
            #[cfg(target_os = "macos")]
            {
                self.coretext_fallback_chars.clear();
                if let Some(ct) = &mut self.coretext_fallback {
                    ct.set_locale(locale);
                }
            }
            self.families = None;
            self.clear_shaped();
            self.locale = locale.to_owned();
        }
    }
}

// 看的是 cosmic-text 的字体回退；iOS 上文字走 CoreText，没有这条路径
#[cfg(all(test, not(target_os = "ios")))]
mod tests {
    use cosmic_text::{Attrs, Buffer, Family, Metrics, Shaping};

    use crate::fonts::FontLibrary;
    use crate::text::TextPainter;

    /// 只有全角标点的一段用哪张面（PostScript 名）。
    fn punctuation_face(painter: &mut TextPainter) -> String {
        glyph_face(painter, "，。", 0)
    }

    /// `text` 里第 `glyph` 个字形用哪张面（PostScript 名）。
    fn glyph_face(painter: &mut TextPainter, text: &str, glyph: usize) -> String {
        let system = &mut painter.font_system;
        let mut buffer = Buffer::new(system, Metrics::new(16.0, 20.0));
        let attrs = Attrs::new().family(Family::SansSerif);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(system, false);
        let run = buffer.layout_runs().next().expect("排出一行");
        let id = run.glyphs[glyph].font_id;
        system
            .db()
            .face(id)
            .expect("面还在")
            .post_script_name
            .clone()
    }

    /// 简繁两版都装着时，单独的全角标点跟着 locale 换版本，换回来也回到原来那版。
    #[test]
    fn punctuation_follows_locale() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let regional = ["PingFang TC", "Noto Sans CJK TC", "Microsoft JhengHei"];
        if !library
            .families()
            .iter()
            .any(|name| regional.iter().any(|family| name.starts_with(family)))
        {
            eprintln!("没有繁体版的汉字字体，跳过");
            return;
        }
        let mut painter = TextPainter::new(library);
        let simplified = punctuation_face(&mut painter);
        painter.set_locale("zh-TW");
        let traditional = punctuation_face(&mut painter);
        assert_ne!(simplified, traditional);
        painter.set_locale("zh-CN");
        assert_eq!(punctuation_face(&mut painter), simplified);
    }

    /// 只有标点的一段与跟着汉字的标点落到同一张面，不按字体库的加载顺序随便挑。
    #[test]
    fn lone_punctuation_uses_the_han_face() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut painter = TextPainter::new(library);
        assert_eq!(
            punctuation_face(&mut painter),
            glyph_face(&mut painter, "中，", 1)
        );
    }
}
