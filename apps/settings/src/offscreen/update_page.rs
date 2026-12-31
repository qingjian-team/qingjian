//! 测试：「关于」页下载与安装更新。

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bamboo_slip::{FontLibrary, Interaction, Key, Look, Runner, Ui, WidgetTheme};
use qingjian_download::Package;
use qingjian_update::Available;

use crate::jobs::update_package::{Step, UpdatePackage};
use crate::page_id::PageId;
use crate::settings::Settings;
use crate::view;

use super::snapshot::click;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qingjian-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn available() -> Available {
    Available {
        version: "0.4.3".to_owned(),
        channel: "stable".to_owned(),
        date: "2026-12-31".to_owned(),
        notes: vec!["**重点**：说明".to_owned(), "一条更新".to_owned()],
        url: String::new(),
        package: Some(Package {
            file: "qingjian-0.4.3-macos-arm64.pkg".to_owned(),
            size: 3,
            sha256: "a".repeat(64),
            urls: vec!["https://example.com/a.pkg".to_owned()],
        }),
        mirrors: Vec::new(),
    }
}

/// 没下、下好、索引条目不全（只能去官网）三种，三套外观都建得出来。
#[test]
fn new_version_row_builds_in_every_look() {
    let dir = temp_dir("looks");
    let mut settings = Settings::load(dir.join("config.toml"));
    settings.update_package = UpdatePackage::in_dir(dir.clone());
    let found = available();
    let package = found.package.clone().unwrap();
    let old = Available {
        package: None,
        ..found.clone()
    };
    for (expected, entry) in [
        (Step::Available, &found),
        (Step::Ready, &found),
        (Step::Ready, &old),
    ] {
        if expected == Step::Ready {
            std::fs::write(dir.join(&package.file), "abc").unwrap();
        }
        assert_eq!(settings.update_package.step(&package), expected);
        for look in [Look::Mac, Look::Fluent, Look::Plain] {
            let palette = view::palette::palette(look, false, false);
            let theme = match look {
                Look::Mac => WidgetTheme::mac(palette.widgets, 1.0),
                Look::Fluent => WidgetTheme::fluent(palette.widgets, 1.0),
                Look::Plain => WidgetTheme::new(palette.widgets, 1.0),
            };
            let page = view::Page {
                settings: &settings,
                theme,
                palette: &palette,
                scale: 1.0,
                content_width: 600.0,
                window: (900.0, 640.0),
                expand_all: false,
            };
            let interaction = Interaction::new();
            let mut ui = Ui::new(&interaction);
            view::new_version(&mut ui, &page, entry).unwrap();
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 照用户的点法走一遍：检查 → 下载 → 取消 → 再下载 → 等到能安装，每步存一张图。
#[test]
#[ignore = "联网下约 100 MB；要设 QINGJIAN_UPDATE_VERSION（如 0.4.2），图存在 QINGJIAN_UPDATE_PNG 目录"]
fn downloads_the_newest_beta_by_clicking() {
    let out = PathBuf::from(std::env::var_os("QINGJIAN_UPDATE_PNG").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let dir = temp_dir("click");
    let config = dir.join("config.toml");
    std::fs::write(&config, "[update]\nchannel = \"beta\"\n").unwrap();
    let mut settings = Settings::load(config);
    settings.update.redirect(dir.join("update.json"));
    settings.update_package = UpdatePackage::in_dir(dir.join("updates"));
    settings.page = PageId::About;
    let mut runner = Runner::new(settings, FontLibrary::system("zh-CN").unwrap());
    runner.stage().set_animations(false);
    let mut shots = 0;
    let mut shot = |runner: &mut Runner<Settings>| {
        let painted = runner.rebuild(2.0, (1800, 1360), Instant::now()).unwrap();
        shots += 1;
        painted
            .pixmap
            .save_png(out.join(format!("{shots}.png")))
            .unwrap();
    };
    let step = |runner: &mut Runner<Settings>| {
        runner.wake();
        let app = runner.app_mut();
        let found = app.update.available(&app.config.update)?;
        Some(app.update_package.step(&found.package?))
    };
    let wait = |runner: &mut Runner<Settings>, done: &dyn Fn(&Option<Step>) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(170);
        loop {
            let now = step(runner);
            if done(&now) {
                return now;
            }
            assert!(Instant::now() < deadline, "stuck at {now:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let button = |text: &'static str| Key::ROOT.child(("update", crate::i18n::tr(text)));

    runner.rebuild(2.0, (1800, 1360), Instant::now()).unwrap();
    click(&mut runner, Key::ROOT.child("check-update")).unwrap();
    wait(&mut runner, &|step| *step == Some(Step::Available));
    shot(&mut runner);
    click(&mut runner, button("about.download_update")).unwrap();
    let far = |step: &Option<Step>| matches!(step, Some(Step::Downloading { done, .. }) if *done > 5_000_000);
    wait(&mut runner, &far);
    shot(&mut runner);
    click(&mut runner, button("experimental.cancel")).unwrap();
    assert_eq!(step(&mut runner), Some(Step::Available));
    click(&mut runner, button("about.download_update")).unwrap();
    let end = wait(&mut runner, &|step| {
        matches!(step, Some(Step::Ready | Step::Failed(_)))
    });
    assert_eq!(end, Some(Step::Ready));
    shot(&mut runner);
    assert!(runner.interaction().rect(button("about.install")).is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}
