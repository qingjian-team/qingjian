//! 测试：词库清单给了投稿页时，「词库与短语」页有「贡献词条」一行；没给就没有。

use std::time::Instant;

use bamboo_slip::{FontLibrary, Key, Runner};
use qingjian_download::dicts::DictIndex;

use crate::i18n::tr;
use crate::page_id::PageId;
use crate::settings::Settings;

fn offers_link(name: &str, index: &str) -> bool {
    let dir = std::env::temp_dir().join(format!("qingjian-dicts-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dict-index.json"), index).unwrap();
    let mut settings = Settings::load(dir.join("config.toml"));
    settings.dict_index = DictIndex::new(Some(dir.clone()));
    settings.page = PageId::Words;
    let mut runner = Runner::new(settings, FontLibrary::system("zh-CN").unwrap());
    runner.rebuild(1.0, (900, 560), Instant::now()).unwrap();
    let found = runner
        .interaction()
        .rect(Key::ROOT.child(("row", tr("words.contribute"))))
        .is_some();
    let _ = std::fs::remove_dir_all(&dir);
    found
}

#[test]
fn contribute_link_follows_the_index() {
    let with = r#"{"format": 1, "contribute_url": "https://qingjian.app/contribute", "dicts": []}"#;
    let without = r#"{"format": 1, "dicts": []}"#;
    assert!(offers_link("with", with));
    assert!(!offers_link("without", without));
}
