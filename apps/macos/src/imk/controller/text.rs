//! 可打印字符的处理：中英文模式、直输段、表达式与问字模式的分流。

use objc2_app_kit::NSEventModifierFlags;
use qingjian_core::Engine;

use super::{QUESTION_PREFIX, QingjianInputController, TextClient, digit_offset, host};

impl QingjianInputController {
    pub(super) fn handle_text(
        &self,
        text: &str,
        keypad: bool,
        flags: NSEventModifierFlags,
        client: TextClient<'_>,
    ) -> bool {
        tracing::debug!(%text, "inputText");
        self.note_application(&client);
        let mut composing = host::with(|h| !h.engine.composition().is_empty()).unwrap_or(false);
        let english = host::with(|h| h.english_mode()).unwrap_or(false);
        // 不在白名单（`[apps] english_candidates_on`）里的应用，英文模式是纯直通
        let english_candidates = english
            && host::with(|h| h.english_candidates_in(client.bundle_identifier().as_deref()))
                .unwrap_or(false);
        // 英文模式组词中 Caps Lock 灭了（或开关关了）：敲的字母先原样上屏，别把它们当拼音
        if composing
            && !english_candidates
            && host::with(|h| h.engine.english_mode()).unwrap_or(false)
        {
            self.commit_raw(client);
            composing = false;
        }
        let [byte] = text.as_bytes() else {
            // 多字符文本（如输入法联动、粘贴）：先把当前候选（英文模式下是敲的字母）上屏，再交给应用
            if composing {
                if host::with(|h| h.engine.english_mode()).unwrap_or(false) {
                    self.commit_raw(client);
                } else {
                    self.commit_highlighted_then(client);
                }
            }
            return false;
        };
        let c = char::from(*byte);
        host::with(|h| {
            let vietnamese = h.vietnamese_mode();
            h.indicator.update(english, vietnamese);
        });
        // 缓冲区为空时敲 ? 先进问字模式（配置 `[shortcut] question_mark`，缺省关），中英文模式都行：
        // 后面跟字母就是在问字，跟别的键就还原成问号
        if !composing
            && c == QUESTION_PREFIX
            && host::with(|h| h.engine.takes_question_mark()).unwrap_or(false)
        {
            host::with(|h| {
                h.engine.set_english_mode(false);
                h.engine.push(c);
            });
            self.refresh(client);
            return true;
        }
        let question = composing && host::with(|h| h.engine.question_mode()).unwrap_or(false);
        // 英文模式下问字：Caps Lock 让字母以大写送来，按小写收进问题
        let c = if question && english && c.is_ascii_uppercase() {
            c.to_ascii_lowercase()
        } else {
            c
        };
        host::with(|h| h.engine.set_english_mode(english_candidates && !question));
        let page_step = Self::page_step(c);
        // Caps Lock 亮着 = 英文模式：不组句、不转标点，字母默认小写、按住 Shift 才大写
        if english && !question {
            // Caps Lock 亮着时 macOS 送来的都是大写，大小写只能自己定：Shift = 大写，
            // 勾了「单击 Shift」时 Caps Lock 退化成只管大小写，也跟着参与（见 Host::english_letter_uppercase）
            let letter = if host::with(|h| h.english_letter_uppercase()).unwrap_or(false) {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
            if !english_candidates {
                if composing {
                    self.commit_raw(client);
                }
                if c.is_ascii_alphabetic() {
                    // 自己插入的字母也过自动空格（不走 pass_through：这里不管补不补都由我们插入）
                    let lead =
                        host::with(|h| h.engine.auto_space_before(letter.encode_utf8(&mut [0; 4])))
                            .unwrap_or(false);
                    client.insert_text(&if lead {
                        format!(" {letter}")
                    } else {
                        letter.to_string()
                    });
                    host::with(|h| h.engine.note_passthrough(letter));
                    return true;
                }
                if !c.is_ascii_alphanumeric() && self.apply_paired(&c.to_string(), true, client) {
                    return true;
                }
                return self.pass_through(c, client);
            }
            // 英文候选：字母（以及组词中的 _ ' -）进缓冲区，候选来自英文词表。选词与中文模式一样：
            // 空格选高亮（词上屏后空格照样交给应用，接着打下一个词）、数字选当前页第 N 个、翻页键翻页；
            // 数字对应的格子没有候选（kubectl 这类词表没有的词、候选不足 N 个）时是标识符的一部分（foo1）。
            // 回车、标点先把敲的字母原样上屏再交给应用
            if composing
                && let Some(offset) = c.to_digit(10).filter(|d| *d > 0)
                && let Some(index) =
                    host::with(|h| h.session.index_on_page(offset as usize - 1)).flatten()
            {
                return self.commit_index(index, client);
            }
            if c.is_ascii_alphabetic()
                || (composing && (c.is_ascii_digit() || matches!(c, '_' | '\'' | '-')))
            {
                host::with(|h| h.engine.push(letter));
                self.refresh(client);
                return true;
            }
            // 翻页键：翻得动就翻页；`=` 没有下一页时按普通字符走（先把英文词原样上屏再交给应用）
            if composing && self.page_key(c, page_step, true, client) {
                return true;
            }
            if composing {
                if c == ' ' {
                    self.commit_highlighted(client);
                } else {
                    self.commit_raw(client);
                }
            }
            if !c.is_ascii_alphanumeric() && self.apply_paired(&c.to_string(), true, client) {
                return true;
            }
            return self.pass_through(c, client);
        }
        // 辅码态：字母进码段（逐键即筛），不进拼音缓冲区
        if c.is_ascii_lowercase() && host::with(|h| h.engine.push_aux_code(c)).unwrap_or(false) {
            self.refresh(client);
            return true;
        }
        // 辅码触发键：拼音打完整了、这个键也没被双拼方案当韵母吃掉 → 进辅码态（触发键不进缓冲区）
        if host::with(|h| h.engine.aux_trigger(c)).unwrap_or(false) {
            host::with(|h| h.engine.enter_aux());
            self.refresh(client);
            return true;
        }
        let aux = host::with(|h| h.engine.in_aux()).unwrap_or(false);
        if aux {
            let (key, filtering, empty) = host::with(|h| {
                (
                    h.engine.aux_code_key(),
                    !h.engine.aux_code().is_empty(),
                    h.session.candidate(0).is_none(),
                )
            })
            .unwrap_or((';', false, false));
            // 已在辅码态再敲触发键是幂等的；码段筛空时空格、标点、数字都吞掉，停在辅码态等退格
            if c == key || (filtering && empty) {
                return true;
            }
        }
        // 表达式模式（v 开头）：数字与运算符进缓冲区，不当选词 / 翻页键
        let expression = composing && host::with(|h| h.engine.expression_mode()).unwrap_or(false);
        // 英文直输段（缓冲区里已有 `-` 这类字符）：可见字符一律追加，空格 / 回车整段原样上屏
        let raw = composing && host::with(|h| h.engine.raw_mode()).unwrap_or(false);
        // 组句中敲 `-`：进入英文直输段（`no-way`）；配成翻页键（`[general] page_keys` 或 `[shortcut] extra_page_keys` 里的 `-=`）时才翻页
        let hyphen = composing && !question && !aux && c == '-' && page_step.is_none();
        // 问字模式下敲的还可能是码点（`u4e00`、`u+1f600`）：数字与 `+` 进缓冲区而不是选词
        let unicode = question && host::with(|h| h.engine.unicode_entry()).unwrap_or(false);
        // 微软 / 搜狗双拼的 `;` 是 ing 键：末尾有落单声母时进缓冲区，其他时候还是标点
        let semicolon =
            composing && c == ';' && host::with(|h| h.engine.takes_semicolon()).unwrap_or(false);
        // 双拼直接辅码的聚拢键（缺省 `/`）：4 码后进缓冲区锁定前 4 码为「2 码双拼 + 2 码辅码」单字
        let aux_gather = composing && host::with(|h| h.engine.takes_aux_gather(c)).unwrap_or(false);
        // 组句中敲不会转全角的符号（`/` `@`，`-` 由上面的 hyphen 接）：进缓冲区，整段成为英文直输段（`a@b`），
        // 中文模式下也能打带符号的英文；翻页键除外。
        // 会转全角的标点（`,` `.` `?` `!` 引号、括号这些）不进缓冲区：落到下方先把高亮候选上屏再补全角标点
        //（`nihao,` 一气打完「你好，」），与 Windows / Linux 壳一致；这条上屏行为由 `[general] punct_commits`
        // 控制（缺省开），关掉恢复老行为：标点也进缓冲区（英文直输段）。
        // 单用形码时标点总是先上屏（五笔的习惯），不看这个开关
        let punct_commits =
            host::with(|h| h.punct_commits || h.engine.composing_code()).unwrap_or(false);
        let punctuation = composing
            && !question
            && !aux
            && !expression
            && c.is_ascii_punctuation()
            && c != '\''
            && page_step.is_none()
            && !(punct_commits && qingjian_core::punctuation::converts(c));
        // 大千注音模式：小键盘数字与运算符直接出数字/半角符号；主键盘数字与 `- ; , . /` 进注音缓冲区
        // （方向键选候选中时数字仍选词，与 Windows / Linux 对齐）。
        let zhuyin = host::with(|h| h.engine.is_zhuyin_mode()).unwrap_or(false);
        let navigated = host::with(|h| h.session.navigated).unwrap_or(false);
        if zhuyin && keypad {
            if composing {
                self.commit_highlighted_then(client);
            }
            return self.pass_through(c, client);
        }
        let is_zhuyin_key = zhuyin
            && ((c.is_ascii_digit() && (!composing || !navigated))
                || matches!(c, '-' | ';' | ',' | '.' | '/'));
        // 组句中二三候选符号快捷键（`[shortcut] select_second` / `select_third`，缺省关）；
        // 必须在手动分词键之前判断，才能支持 `'` 选第 3 候选；
        // 避开问字、辅码、算式、直输段、双拼 `;` 韵母、辅码聚拢、翻页键与注音，不足 2 / 3 个候选时落回原语义。
        if composing
            && !question
            && !aux
            && !expression
            && !raw
            && !semicolon
            && !aux_gather
            && page_step.is_none()
            && !host::with(|h| h.engine.is_zhuyin_mode()).unwrap_or(false)
            && let Some(offset) = host::with(|h| h.quick_select.offset(c)).flatten()
            && let Some(index) = host::with(|h| h.session.index_on_page(offset)).flatten()
        {
            return self.commit_index(index, client);
        }
        // 形码满码再敲字母：有候选时先把高亮候选顶上屏，满码空码时直接清空错码重起（#1001）
        if host::with(|h| h.engine.code_tops(c)).unwrap_or(false) {
            self.commit_highlighted(client);
        } else if host::with(|h| h.engine.code_clears_empty(c)).unwrap_or(false) {
            host::with(|h| {
                h.engine.clear();
                // 新字母会在同一次按键里直接起码，中间没有收窗机会。
                h.window.reset_placement_preference();
            });
        }
        // Core 把缓冲区里的 `'` 一律当隔音符：问字 / 算式里的 `'` 照旧进缓冲区，拼音组句时只有手动分词键
        //（`[shortcut] separator`）换成 `'` 进去；分词键改走或关掉后 `'` 不进缓冲区，落到下方当普通标点。
        let is_separator = composing
            && !aux
            && if question || expression {
                c == '\''
            } else {
                !raw && !semicolon
                    && !aux_gather
                    && !zhuyin
                    && page_step.is_none()
                    && host::with(|h| h.separator_key == Some(c)).unwrap_or(false)
            };
        if c.is_ascii_lowercase()
            || is_zhuyin_key
            || is_separator
            || semicolon
            || aux_gather
            || (expression && host::with(|h| h.engine.expression_input(c)).unwrap_or(false))
            || (raw && c.is_ascii_graphic())
            || (unicode && (c.is_ascii_digit() || c == '+'))
            || hyphen
            || punctuation
        {
            let pushed = if is_separator { '\'' } else { c };
            host::with(|h| h.engine.push(pushed));
            if let Some(text) = host::with(|h| h.engine.commit_unique_code()).flatten() {
                tracing::debug!(%text, "commit unique code");
                client.insert_text(&text);
            }
            self.refresh(client);
            return true;
        }
        // 直输段里的空格：整段原样上屏，空格本身也交给应用（`hello, world` 里的空格要在）；
        // 高亮挪到邮箱地址上时只上屏地址
        if raw && c == ' ' {
            let address = host::with(|h| h.session.candidate(h.session.highlighted))
                .flatten()
                .is_some_and(|candidate| candidate.kind == qingjian_core::CandidateKind::Shortcut);
            self.commit_highlighted(client);
            if address {
                return true;
            }
            host::with(|h| h.engine.note_passthrough(c));
            return false;
        }
        if composing && self.restore_bare_question(client) {
            // 空格只是「把这个 ? 上屏」，不再多打一个空格；其他键按非组句状态继续处理
            if c == ' ' {
                return true;
            }
            return self.handle_text(text, keypad, flags, client);
        }
        // 按住 Shift 打的大写字母：缺省是临时打英文，先把拼音原样上屏，再把字母交给应用；
        // `[general] shift_letter = "compose"` 时进缓冲区（Core 按小写匹配、原样上屏时还原大写）
        if c.is_ascii_uppercase() {
            if host::with(|h| push_uppercase(&mut h.engine, c, flags)).unwrap_or(false) {
                self.refresh(client);
                return true;
            }
            if composing {
                self.commit_raw(client);
            }
            return self.pass_through(c, client);
        }
        if composing {
            match c {
                ' ' => {
                    if host::with(|h| h.engine.zhuyin_needs_tone()).unwrap_or(false) {
                        host::with(|h| h.engine.push(c));
                        self.refresh(client);
                        return true;
                    }
                    return self.commit_highlighted(client);
                }
                c if let Some(offset) = digit_offset(c) => {
                    if let Some(index) = host::with(|h| h.session.index_on_page(offset)).flatten() {
                        return self.commit_index(index, client);
                    }
                    // 这一页没有这一格（`gpt6` 只有三个候选）：数字当内容进缓冲区，成为英文直输段；
                    // 问字模式里数字不是问题的一部分，不算
                    if !question {
                        host::with(|h| h.engine.push(c));
                        self.refresh(client);
                    }
                    return true;
                }
                // 翻页键：翻得动就翻页；`-` / `=` 翻不动时当普通字符落进英文直输段
                //（没有上一页时 `-` 就是 `-`，见 docs/user/personalize/keys-settings.md 的「翻页键」）
                c if page_step.is_some() => {
                    if !self.page_key(c, page_step, !question, client) {
                        host::with(|h| h.engine.push(c));
                        self.refresh(client);
                    }
                    return true;
                }
                // 其他字符：把当前高亮候选上屏，再按非组句状态处理这个字符
                _ => {
                    self.commit_highlighted_then(client);
                }
            }
        }
        // 小键盘的键一律半角
        if keypad {
            return self.pass_through(c, client);
        }
        // 数字与字母的自动空格要在 punctuate 之前判：它转不了时清掉上屏记录，之后就不知道上文了
        let lead = c.is_ascii_alphanumeric()
            && host::with(|h| h.engine.auto_space_before(c.encode_utf8(&mut [0; 4])))
                .unwrap_or(false);
        // 中文模式下的全角标点；转不了的（数字、字母以外的其他键）按半角查成对或原样交给应用
        match host::with(|h| h.engine.punctuate(c)).flatten() {
            Some(full_width) => {
                if !self.apply_paired(full_width, false, client) {
                    client.insert_text(full_width);
                }
                true
            }
            None => {
                if !lead
                    && !c.is_ascii_alphanumeric()
                    && self.apply_paired(&c.to_string(), false, client)
                {
                    return true;
                }
                host::with(|h| h.engine.note_passthrough(c));
                if lead {
                    client.insert_text(&format!(" {c}"));
                }
                lead
            }
        }
    }

    /// 字符原样交给应用（返回 false）；开了自动空格且与上文是中西文交界时改由我们连同空格一起插入（返回 true）。
    fn pass_through(&self, c: char, client: TextClient<'_>) -> bool {
        let lead = host::with(|h| {
            let lead = h.engine.auto_space_before(c.encode_utf8(&mut [0; 4]));
            h.engine.note_passthrough(c);
            lead
        })
        .unwrap_or(false);
        if lead {
            client.insert_text(&format!(" {c}"));
        }
        lead
    }
}

/// 中文模式下敲的大写字母该不该进缓冲区，该进就放进去并返回 `true`；`false` 由调用方原样上屏。
/// `Caps Lock` 亮着打出的大写一律不进，按住 Shift 打的才看设置。
pub(super) fn push_uppercase(engine: &mut Engine, c: char, flags: NSEventModifierFlags) -> bool {
    if flags.contains(NSEventModifierFlags::CapsLock) {
        return false;
    }
    // 双拼下 Shift+V / Shift+U 进表达式 / 问字模式，不受「Shift + 字母」设置影响。
    let mode_letter = engine.composition().is_empty() && engine.takes_mode_letter(c);
    if !mode_letter && !engine.shift_letter_compose() {
        return false;
    }
    // 码段不清会挂在变了的拼音上接着筛
    engine.clear_aux();
    engine.push(c);
    true
}
