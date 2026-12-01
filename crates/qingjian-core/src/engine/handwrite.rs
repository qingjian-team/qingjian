//! 手写上屏：识别结果从壳进 Core，与打字同样记历史与统计。

use super::Engine;
use super::commit::LastCommit;
use super::input_log::InputSource;

impl Engine {
    /// 手写识别出的一个字上屏，返回交给应用的文字（繁体输出开着时转成繁体）。
    ///
    /// 记进输入历史（云联想的上文）、例句、输入日志与输入统计；不记词频：字不是从候选里
    /// 按拼音挑的，学习侧没有可记的音节。组句要由调用方先落下，这里不碰缓冲区。
    pub fn commit_handwrite(&mut self, text: &str) -> String {
        if text.trim().is_empty() {
            return String::new();
        }
        *self.last_query.borrow_mut() = None;
        self.log_commit("", text, InputSource::Handwrite);
        self.meter_commit(text, InputSource::Handwrite, false);
        self.remember_commit(LastCommit::plain(text));
        self.punctuation.note_committed(text);
        self.note_text(text);
        self.chain.reset();
        self.traditional.convert(text)
    }
}
