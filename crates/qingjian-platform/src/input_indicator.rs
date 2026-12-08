//! 当前在打哪种语言的指示字：候选窗的模式标签与状态条的模式格共用。注音、双拼、形码这类打法是方案，由方案名表示，不在这里。

/// 越南语优先于英文（越南语是英文那一侧的打法），其余「中」。
pub fn input_indicator(english: bool, vietnamese: bool) -> &'static str {
    if vietnamese {
        "越"
    } else if english {
        "英"
    } else {
        "中"
    }
}

#[cfg(test)]
mod tests {
    use super::input_indicator;

    #[test]
    fn indicator_follows_language() {
        assert_eq!(input_indicator(false, false), "中");
        assert_eq!(input_indicator(true, false), "英");
        assert_eq!(input_indicator(true, true), "越");
    }
}
