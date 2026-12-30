//! 字体库：不扫系统字体目录（fontdb 全扫几百毫秒、几十 MB），按平台清单只加载界面字体、中日韩、emoji 几个文件。
//!
//! 文件走 fontdb 的 mmap 加载，只解析名字表与 cmap，Apple Color Emoji 那种 190 MB 的文件也只在用到字形时才读页。
//! 中日同形字按 locale 回退（cosmic-text 的平台回退表：zh-CN → PingFang SC，ja → Hiragino Sans）；一个文件装几个地区版本的汉字集合，交给 cosmic-text 时只留 locale 那一版（`cjk_region`）。

#[cfg(target_os = "android")]
mod android;
#[cfg(not(target_os = "ios"))]
mod cjk_region;
#[cfg(target_os = "windows")]
pub mod directwrite;
#[cfg(not(target_os = "ios"))]
mod fallback;
#[cfg(any(target_os = "linux", target_os = "freebsd", test))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "ios"))]
mod trak;
mod ui_font;
#[cfg(not(target_os = "ios"))]
mod weight_aliases;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(not(target_os = "ios"))]
use std::path::Path;
use std::path::PathBuf;

#[cfg(not(target_os = "ios"))]
use cosmic_text::FontSystem;
#[cfg(not(target_os = "ios"))]
use cosmic_text::fontdb::Family;
use cosmic_text::fontdb::{Database, Source};
#[cfg(not(target_os = "ios"))]
use skrifa::MetadataProvider;

use crate::error::RenderError;

#[cfg(not(target_os = "ios"))]
use self::fallback::LocaleFallback;

#[cfg(not(target_os = "ios"))]
pub use trak::Trak;
pub use ui_font::UiFont;
#[cfg(not(target_os = "ios"))]
pub(crate) use weight_aliases::WeightAliases;

#[cfg(target_os = "windows")]
use self::windows as platform;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;

pub struct FontLibrary {
    /// 已加载的字体。
    db: Database,

    /// 界面字体的字族名（`SansSerif` 映射到它）。
    ui_family: String,

    /// 中日同形字回退用的 locale，如 `zh-CN`；画笔可以随时换（`TextPainter::set_locale`）。
    locale: String,
}

impl FontLibrary {
    /// 按平台清单加载系统字体。`locale` 是起始的 Han 字形 locale（`zh-CN` / `zh-TW` / `ja`），画笔能随时换。
    pub fn system(locale: &str) -> Result<Self, RenderError> {
        Self::build(locale, None)
    }

    /// 界面字体换成用户指定的字族，系统字体仍加载在后面当回退；指定的字体一个文件都没加载到或名字对不上就退回系统字体。
    pub fn with_ui_font(locale: &str, ui_font: &UiFont) -> Result<Self, RenderError> {
        Self::build(locale, Some(ui_font))
    }

    fn build(locale: &str, ui_font: Option<&UiFont>) -> Result<Self, RenderError> {
        #[cfg(target_os = "ios")]
        {
            let ui_family = ui_font
                .map(|font| font.family.clone())
                .unwrap_or_else(|| ".AppleSystemUIFont".to_owned());
            Ok(Self {
                db: Database::new(),
                ui_family,
                locale: locale.to_owned(),
            })
        }
        #[cfg(not(target_os = "ios"))]
        {
            let mut db = Database::new();
            let custom_family = ui_font.and_then(|font| {
                let loaded = font
                    .files
                    .iter()
                    .filter(|path| drawable(path) && load(&mut db, path))
                    .count();
                let found = db.faces().any(|face| {
                    face.families
                        .iter()
                        .any(|(name, _)| name.eq_ignore_ascii_case(&font.family))
                });
                if loaded > 0 && found {
                    Some(font.family.clone())
                } else {
                    tracing::warn!(
                        family = font.family,
                        files = font.files.len(),
                        loaded,
                        "custom ui font not found, using system font"
                    );
                    None
                }
            });
            let ui = load_first(&mut db, &platform::ui_fonts()).ok_or_else(|| {
                RenderError::NoUiFont {
                    tried: platform::ui_fonts(),
                }
            })?;
            let ui_family = custom_family.unwrap_or_else(|| {
                db.face(ui)
                    .and_then(|face| face.families.first().map(|(name, _)| name.clone()))
                    .unwrap_or_else(|| "sans-serif".to_owned())
            });
            db.set_sans_serif_family(ui_family.clone());
            for path in platform::script_fonts() {
                if drawable(&path) {
                    load(&mut db, &path);
                } else {
                    tracing::debug!(path = %path.display(), "font missing or has no outline table swash can draw, skipped");
                }
            }
            for path in platform::ui_weight_fonts()
                .into_iter()
                .chain(platform::emoji_fonts())
            {
                if !load(&mut db, &path) {
                    tracing::debug!(path = %path.display(), "font file missing, skipped");
                }
            }
            tracing::debug!(faces = db.len(), ui_family, "font library ready");
            Ok(Self {
                db,
                ui_family,
                locale: locale.to_owned(),
            })
        }
    }

    /// 已加载的字族名，按加载顺序去重。
    pub fn families(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for face in self.db.faces() {
            for (name, _) in &face.families {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        names
    }

    /// 已加载的字体文件，按加载顺序去重。快照测试拿它判断字体环境变没变。
    pub fn font_files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = Vec::new();
        for face in self.db.faces() {
            let path = match &face.source {
                Source::File(path) | Source::SharedFile(path, _) => path,
                Source::Binary(_) => continue,
            };
            if !files.contains(path) {
                files.push(path.clone());
            }
        }
        files
    }

    pub fn ui_family(&self) -> &str {
        &self.ui_family
    }

    pub(crate) fn locale(&self) -> &str {
        &self.locale
    }

    /// 按 `locale` 交给 cosmic-text：库里保留各地区版本，这里拷一份清单（字体文件是共享的）只留 locale 那一版，回退表跟着换。
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn font_system(&self, locale: &str) -> FontSystem {
        let mut db = self.db.clone();
        cjk_region::keep_locale_region(&mut db, locale);
        db.set_sans_serif_family(self.ui_family.clone());
        let fallback = LocaleFallback::new(locale, &cjk_region::locale_families(&db));
        FontSystem::new_with_locale_and_db_and_fallback(locale.to_owned(), db, fallback)
    }
}

/// 汉字回退会用的字族：locale 那一版的首选；都没装时是库里第一张有汉字的面，与 cosmic-text 的挑法一致。
/// 库要先按 locale 筛过，见 [`FontLibrary::font_system`]。
#[cfg(not(target_os = "ios"))]
pub(crate) fn han_family(db: &Database) -> Option<String> {
    cjk_region::locale_families(db)
        .into_iter()
        .next()
        .or_else(|| {
            db.faces()
                .find(|face| covers_han(db, face.id))
                .and_then(|face| face.families.first())
                .map(|(name, _)| name.clone())
        })
}

/// 这张面里有没有汉字，拿「中」当代表。
#[cfg(not(target_os = "ios"))]
pub(crate) fn covers_han(db: &Database, id: cosmic_text::fontdb::ID) -> bool {
    db.with_face_data(id, |data, index| {
        skrifa::FontRef::from_index(data, index)
            .is_ok_and(|font| font.charmap().map('中').is_some())
    })
    .unwrap_or(false)
}

/// 界面字体用的字族。
#[cfg(not(target_os = "ios"))]
pub const UI_FAMILY: Family<'static> = Family::SansSerif;

/// 依次尝试，加载成功的第一个文件的第一张面。
#[cfg(not(target_os = "ios"))]
fn load_first(db: &mut Database, paths: &[PathBuf]) -> Option<cosmic_text::fontdb::ID> {
    paths.iter().find_map(|path| {
        let before: Vec<_> = db.faces().map(|f| f.id).collect();
        load(db, path)
            .then(|| db.faces().map(|f| f.id).find(|id| !before.contains(id)))
            .flatten()
    })
}

/// 文件存在且能解析就加载；返回是否加载了。
#[cfg(not(target_os = "ios"))]
fn load(db: &mut Database, path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    match db.load_font_file(path) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "字体文件解析失败");
            false
        }
    }
}

/// 文件里至少有一张面带 swash 能栅格化的轮廓（`glyf` / `CFF ` / `CFF2`，Fedora 默认的中文字体与 Android 的 Noto CJK 都是 CFF2 可变字体）。先放进一个临时字体库看（mmap，只解析表头），
/// 正式的库里只加能画的：macOS 26 起的苹方把轮廓放进私有的 `hvgl` 表，swash 读不出字形，文字会画成空白，跳过它回退才会落到下一个字体。
#[cfg(not(target_os = "ios"))]
pub(crate) fn drawable(path: &Path) -> bool {
    let mut probe = Database::new();
    if !load(&mut probe, path) {
        return false;
    }
    let ids: Vec<_> = probe.faces().map(|face| face.id).collect();
    ids.into_iter()
        .any(|id| probe.with_face_data(id, has_outline_table).unwrap_or(false))
}

#[cfg(not(target_os = "ios"))]
fn has_outline_table(data: &[u8], index: u32) -> bool {
    let Ok(face) = ttf_parser::RawFace::parse(data, index) else {
        return false;
    };
    [b"glyf", b"CFF ", b"CFF2"]
        .into_iter()
        .any(|tag| face.table(ttf_parser::Tag::from_bytes(tag)).is_some())
}

#[cfg(all(test, not(target_os = "ios")))]
mod tests {
    use super::{FontLibrary, cjk_region, covers_han, han_family};

    /// 名单里的汉字字族都没装时，退到库里别的有汉字的面。
    #[test]
    fn han_family_falls_back_to_any_font_with_han() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut db = library.db.clone();
        let known = cjk_region::locale_families(&db);
        let ids: Vec<_> = db
            .faces()
            .filter(|face| face.families.iter().any(|(name, _)| known.contains(name)))
            .map(|face| face.id)
            .collect();
        for id in ids {
            db.remove_face(id);
        }
        let expected = db
            .faces()
            .find(|face| covers_han(&db, face.id))
            .map(|face| face.families[0].0.clone());
        assert_eq!(han_family(&db), expected);
        assert!(expected.is_none_or(|name| !known.contains(&name)));
    }
}
