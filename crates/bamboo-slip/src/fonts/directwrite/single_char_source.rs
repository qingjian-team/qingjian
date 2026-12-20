//! 只含一个字的 `IDWriteTextAnalysisSource`：缺字回退调 `IDWriteFontFallback::MapCharacters` 时把那个字交给 DirectWrite。

use ::windows::Win32::Graphics::DirectWrite::{
    DWRITE_READING_DIRECTION, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, IDWriteNumberSubstitution,
    IDWriteTextAnalysisSource, IDWriteTextAnalysisSource_Impl,
};
use ::windows::core::{OutRef, Result as WinResult, implement};

#[implement(IDWriteTextAnalysisSource)]
pub(super) struct SingleCharSource {
    /// 要查的那个字（UTF-16）。
    text: Vec<u16>,

    /// 以 NUL 结尾的 locale 名（UTF-16），回退按它挑中日韩字形。
    locale: Vec<u16>,
}

impl SingleCharSource {
    pub(super) fn new(text: Vec<u16>, locale: Vec<u16>) -> Self {
        Self { text, locale }
    }
}

impl IDWriteTextAnalysisSource_Impl for SingleCharSource_Impl {
    fn GetTextAtPosition(
        &self,
        textposition: u32,
        textstring: *mut *mut u16,
        textlength: *mut u32,
    ) -> WinResult<()> {
        let pos = textposition as usize;
        unsafe {
            if pos < self.text.len() {
                *textstring = self.text.as_ptr().add(pos).cast_mut();
                *textlength = (self.text.len() - pos) as u32;
            } else {
                *textstring = std::ptr::null_mut();
                *textlength = 0;
            }
        }
        Ok(())
    }

    fn GetTextBeforePosition(
        &self,
        textposition: u32,
        textstring: *mut *mut u16,
        textlength: *mut u32,
    ) -> WinResult<()> {
        let pos = textposition as usize;
        unsafe {
            if pos > 0 && pos <= self.text.len() {
                *textstring = self.text.as_ptr().cast_mut();
                *textlength = pos as u32;
            } else {
                *textstring = std::ptr::null_mut();
                *textlength = 0;
            }
        }
        Ok(())
    }

    fn GetParagraphReadingDirection(&self) -> DWRITE_READING_DIRECTION {
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
    }

    fn GetLocaleName(
        &self,
        textposition: u32,
        textlength: *mut u32,
        localename: *mut *mut u16,
    ) -> WinResult<()> {
        let pos = textposition as usize;
        unsafe {
            *textlength = self.text.len().saturating_sub(pos) as u32;
            *localename = self.locale.as_ptr().cast_mut();
        }
        Ok(())
    }

    fn GetNumberSubstitution(
        &self,
        textposition: u32,
        textlength: *mut u32,
        numbersubstitution: OutRef<IDWriteNumberSubstitution>,
    ) -> WinResult<()> {
        let pos = textposition as usize;
        unsafe {
            *textlength = self.text.len().saturating_sub(pos) as u32;
        }
        let _ = numbersubstitution.write(None);
        Ok(())
    }
}
