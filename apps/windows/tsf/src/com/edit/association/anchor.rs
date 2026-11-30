//! 保存并验证文档中的词语联想锚点。

use windows::Win32::UI::TextServices::{ITfContext, ITfRange, TF_ANCHOR_END};

use super::super::anchor::selection_range;
use super::super::surrounding::private_for_association;

pub(crate) struct AssociationAnchor {
    pub(crate) request: u64,

    context: ITfContext,

    range: ITfRange,

    text: Vec<u16>,
}

impl AssociationAnchor {
    pub(crate) fn capture(context: &ITfContext, ec: u32, request: u64, text: &str) -> Option<Self> {
        // 系统代管的临时上下文在会话结束后通常不暴露已上屏正文。
        // 提前回退到原有接续词，避免刚打开候选又因无法复核而关闭。
        if crate::com::key::inject::transitory(context) {
            return None;
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let length = i32::try_from(text.len()).ok()?;
        if length == 0 {
            return None;
        }
        let range = selection_range(context, ec).or_else(|| {
            crate::com::log::log("association anchor: selection unavailable");
            None
        })?;
        if private_for_association(context, ec, &range) {
            crate::com::log::log("association anchor: private input");
            return None;
        }
        if !unsafe { range.IsEmpty(ec) }.ok()?.as_bool() {
            crate::com::log::log("association anchor: selection is not empty");
            return None;
        }
        let mut shifted = 0;
        unsafe { range.ShiftStart(ec, -length, &mut shifted, std::ptr::null()) }.ok()?;
        if shifted != -length {
            crate::com::log::log("association anchor: unable to reach committed text");
            return None;
        }
        let mut actual = vec![0; text.len()];
        let mut fetched = 0;
        // 某些宿主的 GetText 会移动传入范围，保留锚点本体并用克隆读取。
        let read_range = unsafe { range.Clone() }.ok()?;
        unsafe { read_range.GetText(ec, 0, &mut actual, &mut fetched) }.ok()?;
        if fetched as usize != text.len() || actual != text {
            crate::com::log::log("association anchor: committed text did not match");
            return None;
        }
        Some(Self {
            request,
            context: context.clone(),
            range,
            text,
        })
    }

    pub(crate) fn matches(&self, context: &ITfContext, ec: u32, request: u64) -> bool {
        if self.request != request || self.context != *context {
            crate::com::log::log("association check: different request or context");
            return false;
        }
        let Some(selection) = selection_range(context, ec) else {
            crate::com::log::log("association check: selection unavailable");
            return false;
        };
        if private_for_association(context, ec, &selection) {
            crate::com::log::log("association check: private input");
            return false;
        }
        let empty = unsafe { selection.IsEmpty(ec) }.is_ok_and(|empty| empty.as_bool());
        let same_end = unsafe { selection.IsEqualStart(ec, &self.range, TF_ANCHOR_END) }
            .is_ok_and(|equal| equal.as_bool());
        if !empty || !same_end {
            crate::com::log::log(&format!(
                "association check: selection empty={empty} at_anchor_end={same_end}"
            ));
            return false;
        }
        let mut actual = vec![0; self.text.len()];
        let mut fetched = 0;
        // 部分宿主在编辑会话结束时重建正文，导致已保存的非空范围折叠；
        // 它的末端仍跟踪插入点。每次从已核对的选区向前重建短范围读取。
        let read_range = match unsafe { selection.Clone() } {
            Ok(range) => range,
            Err(error) => {
                crate::com::log::log(&format!(
                    "association check: clone selection failed: {error}"
                ));
                return false;
            }
        };
        let Ok(length) = i32::try_from(self.text.len()) else {
            return false;
        };
        let mut shifted = 0;
        let result = unsafe { read_range.ShiftStart(ec, -length, &mut shifted, std::ptr::null()) };
        if result.is_err() || shifted != -length {
            crate::com::log::log(&format!(
                "association check: unable to reach text, shifted={shifted} length={length} result={result:?}"
            ));
            return false;
        }
        let valid = unsafe { read_range.GetText(ec, 0, &mut actual, &mut fetched) }.is_ok()
            && fetched as usize == self.text.len()
            && actual == self.text;
        if !valid {
            crate::com::log::log(&format!(
                "association check: anchor text mismatch, fetched={fetched} expected={}",
                self.text.len()
            ));
        }
        valid
    }
}
