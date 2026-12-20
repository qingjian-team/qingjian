//! Windows 的字体登记（DirectWrite）：按字族名找出字体文件交给 [`crate::FontLibrary`] 只加载这几个，列出全部字族名（字体选择界面用），
//! 缺字时按需问系统回退链拿能画它的字体文件。

use std::path::PathBuf;

use ::windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory, IDWriteFactory2, IDWriteFont,
    IDWriteFontCollection, IDWriteFontFile, IDWriteLocalFontFileLoader, IDWriteLocalizedStrings,
    IDWriteTextAnalysisSource,
};
use ::windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result as WinResult};

use single_char_source::SingleCharSource;

mod single_char_source;

/// 系统字体集合；DirectWrite 不可用时为 `None`。
fn system_collection() -> Option<IDWriteFontCollection> {
    // SAFETY: 共享工厂随进程存活；出参按文档传指针。
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
        let mut collection = None;
        factory
            .GetSystemFontCollection(&mut collection, false)
            .ok()?;
        collection
    }
}

/// 某字族所有面的文件路径，去重；系统里没有这个字族返回空。
pub fn family_files(family: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    let Some(collection) = system_collection() else {
        return files;
    };
    // SAFETY: 都是 DirectWrite 的只读查询；出参缓冲按它报的长度分配。
    unsafe {
        let mut index = 0u32;
        let mut exists = BOOL(0);
        if collection
            .FindFamilyName(&HSTRING::from(family), &mut index, &mut exists)
            .is_err()
            || !exists.as_bool()
        {
            return files;
        }
        let Ok(family) = collection.GetFontFamily(index) else {
            return files;
        };
        for i in 0..family.GetFontCount() {
            if let Ok(font) = family.GetFont(i) {
                font_files(&font, &mut files);
            }
        }
    }
    files
}

/// 本机字体文件的路径；网络 / 内存字体（不是本地加载器）返回 `None`。
fn file_path(file: &IDWriteFontFile) -> Option<PathBuf> {
    // SAFETY: 引用键由 DirectWrite 持有、随 file 存活；路径缓冲按报的长度加终止符分配。
    unsafe {
        let mut key = std::ptr::null_mut();
        let mut size = 0u32;
        file.GetReferenceKey(&mut key, &mut size).ok()?;
        let loader: IDWriteLocalFontFileLoader = file.GetLoader().ok()?.cast().ok()?;
        let len = loader.GetFilePathLengthFromKey(key, size).ok()?;
        let mut buffer = vec![0u16; len as usize + 1];
        loader.GetFilePathFromKey(key, size, &mut buffer).ok()?;
        buffer.truncate(len as usize);
        Some(PathBuf::from(String::from_utf16_lossy(&buffer)))
    }
}

/// 系统里全部字族名（英文名，没有英文名取第一个），按名字排序。
pub fn families() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let Some(collection) = system_collection() else {
        return names;
    };
    // SAFETY: 只读查询。
    unsafe {
        for i in 0..collection.GetFontFamilyCount() {
            let name = collection
                .GetFontFamily(i)
                .ok()
                .and_then(|family| family.GetFamilyNames().ok())
                .and_then(|strings| localized(&strings));
            if let Some(name) = name
                && !names.contains(&name)
            {
                names.push(name);
            }
        }
    }
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// 本地化字符串里的英文名，没有就取第 0 条。
fn localized(strings: &IDWriteLocalizedStrings) -> Option<String> {
    // SAFETY: 只读查询；缓冲按报的长度加终止符分配。
    unsafe {
        let mut index = 0u32;
        let mut exists = BOOL(0);
        let _ = strings.FindLocaleName(&HSTRING::from("en-us"), &mut index, &mut exists);
        if !exists.as_bool() {
            index = 0;
        }
        let len = strings.GetStringLength(index).ok()?;
        let mut buffer = vec![0u16; len as usize + 1];
        strings.GetString(index, &mut buffer).ok()?;
        buffer.truncate(len as usize);
        Some(String::from_utf16_lossy(&buffer))
    }
}

/// 问 DirectWrite 系统回退链：哪个本机/用户已装字体能画 `ch`，返回其字体文件路径（去重）。
/// 只在缺字（`glyph_id == 0`）的冷路径上按需调用，不扫全系统字体目录。
pub fn fallback_font_files(ch: char, locale: &str, base_family: Option<&str>) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    // SAFETY: DirectWrite 共享工厂与系统回退均为只读查询；SingleCharSource 的 UTF-16 缓冲在调用期内固定存活。
    unsafe {
        let Ok(factory): WinResult<IDWriteFactory> =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
        else {
            return files;
        };
        let Ok(factory2): WinResult<IDWriteFactory2> = factory.cast() else {
            return files;
        };
        let Ok(fallback) = factory2.GetSystemFontFallback() else {
            return files;
        };
        let mut collection = None;
        if factory
            .GetSystemFontCollection(&mut collection, false)
            .is_err()
        {
            return files;
        }
        let Some(collection) = collection else {
            return files;
        };
        let mut buf = [0u16; 2];
        let text: Vec<u16> = ch.encode_utf16(&mut buf).to_vec();
        let text_len = text.len() as u32;
        let mut locale_w: Vec<u16> = locale.encode_utf16().collect();
        locale_w.push(0);
        let source: IDWriteTextAnalysisSource = SingleCharSource::new(text, locale_w).into();
        let base_h = base_family.map(HSTRING::from);
        let base_pcwstr = base_h
            .as_ref()
            .map_or(PCWSTR::null(), |h| PCWSTR(h.as_ptr()));
        let mut mapped_len = 0u32;
        let mut mapped_font: Option<IDWriteFont> = None;
        let mut scale = 1.0f32;
        if fallback
            .MapCharacters(
                &source,
                0,
                text_len,
                &collection,
                base_pcwstr,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                &mut mapped_len,
                &mut mapped_font,
                &mut scale,
            )
            .is_err()
        {
            return files;
        }
        // 系统回退链是 Windows 按文字预设的一份字体名单，不含用户自装的补充字库；
        // 它给的字体画不出这个字时，再在系统字体集合（含用户自装字体）里找第一个有这个字的
        let has_char = |font: &IDWriteFont| {
            font.HasCharacter(u32::from(ch))
                .is_ok_and(|has| has.as_bool())
        };
        let Some(font) = mapped_font
            .filter(|font| has_char(font))
            .or_else(|| font_with_char(&collection, has_char))
        else {
            return files;
        };
        font_files(&font, &mut files);
    }
    files
}

/// 系统字体集合里第一个满足 `has_char` 的字体（每个字族只看第一个字体）。
fn font_with_char(
    collection: &IDWriteFontCollection,
    has_char: impl Fn(&IDWriteFont) -> bool,
) -> Option<IDWriteFont> {
    // SAFETY: 都是 DirectWrite 的只读查询。
    unsafe {
        (0..collection.GetFontFamilyCount()).find_map(|index| {
            let font = collection.GetFontFamily(index).ok()?.GetFont(0).ok()?;
            has_char(&font).then_some(font)
        })
    }
}

/// 把 `font` 的字体文件路径追加进 `files`（去重）。
fn font_files(font: &IDWriteFont, files: &mut Vec<PathBuf>) {
    // SAFETY: 都是 DirectWrite 的只读查询；出参缓冲按它报的长度分配。
    unsafe {
        let Ok(face) = font.CreateFontFace() else {
            return;
        };
        let mut count = 0u32;
        if face.GetFiles(&mut count, None).is_err() || count == 0 {
            return;
        }
        let mut handles: Vec<Option<IDWriteFontFile>> = vec![None; count as usize];
        if face
            .GetFiles(&mut count, Some(handles.as_mut_ptr()))
            .is_err()
        {
            return;
        }
        for file in handles.into_iter().flatten() {
            if let Some(path) = file_path(&file)
                && !files.contains(&path)
            {
                files.push(path);
            }
        }
    }
}
