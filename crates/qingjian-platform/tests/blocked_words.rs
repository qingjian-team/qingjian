//! 屏蔽词文件：读写往返、从 `config.toml` 搬过来时不丢词。

use std::path::PathBuf;

use qingjian_core::BlockedWord;
use qingjian_platform::{
    Config, blocked_words_path, format_blocked_words, load_blocked_words, parse_blocked_words,
};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("qingjian-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn config(&self, source: &str) -> PathBuf {
        let path = self.0.join("config.toml");
        std::fs::write(&path, source).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn exact(text: &str) -> BlockedWord {
    BlockedWord::exact(text).unwrap()
}

fn containing(text: &str) -> BlockedWord {
    BlockedWord::containing(text).unwrap()
}

#[test]
fn files_round_trip_and_plain_lists_mean_containing() {
    let words = [exact("Nina"), containing("优惠券"), exact("#话题")];
    assert_eq!(parse_blocked_words(&format_blocked_words(&words)), words);
    assert_eq!(
        parse_blocked_words("\u{feff}优惠券\r\n\n# 注释\n广告\n优惠券\texact\n"),
        [containing("优惠券"), containing("广告")]
    );
}

/// `config.toml` 里的并进已有的文件，再从 `config.toml` 移走；别的设置与注释不动，再读一次结果一样。
#[test]
fn inline_words_move_into_the_file_once() {
    let dir = Dir::new("blocked-move");
    let path = dir.config(
        "# 我的注释\n[dictionaries]\nbase = false\nblocked = [\"优惠券\", \"Nina\", \" \"]\n",
    );
    Config::set_blocked_words(&path, &[exact("Nina")]).unwrap();
    for _ in 0..2 {
        let config = Config::load(&path).unwrap();
        assert_eq!(config.blocked_words, [exact("Nina"), containing("优惠券")]);
        assert!(!config.dictionaries.base);
    }
    let source = std::fs::read_to_string(&path).unwrap();
    assert!(source.contains("# 我的注释") && source.contains("base = false"));
    assert!(!source.contains("blocked"), "{source}");
    assert_eq!(load_blocked_words(&path).len(), 2);
}

/// 文件读不了（这里是同名目录）时词照样生效，`config.toml` 里的留着等下次再搬。
#[test]
fn a_failed_move_keeps_the_words_in_the_config() {
    let dir = Dir::new("blocked-move-failed");
    let path = dir.config("[dictionaries]\nblocked = [\"优惠券\"]\n");
    std::fs::create_dir(blocked_words_path(&path)).unwrap();
    let config = Config::load(&path).unwrap();
    assert_eq!(config.blocked_words, [containing("优惠券")]);
    assert!(std::fs::read_to_string(&path).unwrap().contains("优惠券"));
    assert!(Config::set_blocked_words(&path, &[]).is_err());
}
