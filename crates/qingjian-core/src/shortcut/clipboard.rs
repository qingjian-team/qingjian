//! 把剪贴板内容当成 v 模式的参数：用户**手打** `cb` 才读，不猜、不自动补。
//!
//! 一个关键字管所有子模式：`vstat;cb`、`vcol;cb`、`vbit;cb`、`vtrans;sort;cb`、`vbase;16;cb`
//! 都走这里——判定在 [`substitute`]，各子模式自己的解析一行都不用改。剪贴板内容不进日志。

/// 用户打的字：参数位置上出现它（不分大小写），换成剪贴板内容。
pub const KEYWORD: &str = "cb";

/// 剪贴板文本里哪些字符算参数分隔：从表格、日志、代码里复制过来的东西基本是换行或这几个符号。
const SEPARATORS: &[char] = &['\n', '\r', ';', '；', ',', '，', '\t', ' ', '\u{3000}'];

/// 单条参数最多几个字符，超了截断：剪贴板里常常是整篇文章，全拉进参数会拖慢一次查询。
const MAX_CHARS: usize = 2048;

/// 拆出来的参数最多几条，超了丢弃。
const MAX_ARGS: usize = 256;

/// 剪贴板内容的取值口径。壳各自实现一份（Windows / macOS / Linux），Core 不碰系统接口。
pub trait Source: Send + Sync {
    /// 当前剪贴板里的文本；不是文本、读不到、或已经很大时返回 `None`。
    fn text(&self) -> Option<String>;
}

/// 没有剪贴板可用时的空实现：开着开关也只会得到 `None`，`cb` 原样留着当普通参数。
pub struct NoClipboard;

impl Source for NoClipboard {
    fn text(&self) -> Option<String> {
        None
    }
}

/// 这一段参数是不是关键字本身。
fn is_keyword(part: &str) -> bool {
    part.eq_ignore_ascii_case(KEYWORD)
}

/// 这一段参数里有没有要求用剪贴板（只看用户打的字，不读剪贴板）。
///
/// 输入日志要靠它判断「这次上屏的内容是剪贴板带来的，不是用户打的」，所以单独拆出来：
/// 判定口径必须和 [`substitute`] 一致，改一处就够。
pub fn requested(args: &str) -> bool {
    args.split([';', '；']).any(|part| is_keyword(part.trim()))
}

/// 参数里出现 `cb` 时，把整串参数改写成「剪贴板内容铺开」的样子；没有 `cb` 就返回 `None`。
///
/// `args` 是子模式名之后的那一段（`cb`、`cb;16`、`sort;cb`）。判定按参数逐个来，只有整段
/// 等于 [`KEYWORD`] 才算，`cba`、`cb1` 这类普通参数不受影响。
pub fn substitute(args: &str, source: &dyn Source) -> Option<String> {
    if !requested(args) {
        return None;
    }
    let text = source.text()?;
    let mut tokens: Vec<String> = Vec::new();
    for part in args.split([';', '；']) {
        let part = part.trim();
        if is_keyword(part) {
            tokens.extend(clipboard_tokens(&text));
        } else if !part.is_empty() {
            tokens.push(part.to_owned());
        }
    }
    tokens.truncate(MAX_ARGS);
    (!tokens.is_empty()).then(|| tokens.join(";"))
}

/// 剪贴板文本 → 参数列表：按 [`SEPARATORS`] 拆，去掉空项与首尾空白，逐条截断。
fn clipboard_tokens(text: &str) -> Vec<String> {
    text.split(SEPARATORS)
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .take(MAX_ARGS)
        .map(|piece| piece.chars().take(MAX_CHARS).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Option<&'static str>);

    impl Source for Fixed {
        fn text(&self) -> Option<String> {
            self.0.map(str::to_owned)
        }
    }

    #[test]
    fn only_a_whole_token_is_the_keyword() {
        let source = Fixed(Some("42"));
        assert_eq!(substitute("cb", &source).as_deref(), Some("42"));
        assert_eq!(substitute("CB", &source).as_deref(), Some("42"));
        assert_eq!(substitute("sort;cb", &source).as_deref(), Some("sort;42"));
        // 长得像但不是同一个词：照旧当普通参数
        assert_eq!(substitute("cba", &source), None);
        assert_eq!(substitute("cb1;2", &source), None);
        // 没有 cb 时不碰剪贴板
        assert_eq!(substitute("1;2;3", &source), None);
        // 判定与 substitute 同一口径
        assert!(requested("cb") && requested("sort; cb") && requested("sort;CB"));
        assert!(!requested("cba") && !requested("cb1;2") && !requested("1;2"));
    }

    #[test]
    fn clipboard_text_is_split_into_arguments() {
        let source = Fixed(Some("1\n2\n2\n4"));
        assert_eq!(substitute("cb", &source).as_deref(), Some("1;2;2;4"));
        let source = Fixed(Some(" 7 , 8 ；9 "));
        assert_eq!(substitute("cb", &source).as_deref(), Some("7;8;9"));
        let source = Fixed(Some("1 2\t3"));
        assert_eq!(substitute("cb", &source).as_deref(), Some("1;2;3"));
        // 与手打的参数混着用：cb 展开后前后都在
        let source = Fixed(Some("2;3"));
        assert_eq!(substitute("1;cb;4", &source).as_deref(), Some("1;2;3;4"));
    }

    #[test]
    fn empty_or_missing_clipboard_leaves_the_keyword_alone() {
        assert_eq!(substitute("cb", &Fixed(None)), None);
        assert_eq!(substitute("cb", &Fixed(Some(" \n\t "))), None);
        assert_eq!(substitute("1;2", &NoClipboard), None);
    }

    #[test]
    fn oversized_clipboard_is_cut_down() {
        let long = "x".repeat(MAX_CHARS + 10);
        let source = Fixed(Some(Box::leak(long.into_boxed_str())));
        let resolved = substitute("cb", &source).expect("resolved");
        assert_eq!(resolved.chars().count(), MAX_CHARS);

        let many: String = (0..MAX_ARGS + 50)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(";");
        let source = Fixed(Some(Box::leak(many.into_boxed_str())));
        let resolved = substitute("cb", &source).expect("resolved");
        assert_eq!(resolved.split(';').count(), MAX_ARGS);
    }
}
