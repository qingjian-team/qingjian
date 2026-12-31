//! 配置的读写测试：模板、分节解析、旧写法兼容、原地改键。

use super::*;

#[test]
fn template_parses_to_defaults() {
    let config: Config = toml::from_str(TEMPLATE).unwrap();
    assert_eq!(config, Config::default());
}

#[test]
fn partial_file_keeps_other_defaults() {
    let config: Config = toml::from_str("[predict]\nenabled = true\nlookback = 10\n").unwrap();
    assert!(config.predict.enabled);
    assert_eq!(config.predict.lookback, 10);
    assert_eq!(config.predict.model, "deepseek-flash");
    assert_eq!(config.predict.reasoning_effort, "none");
    assert_eq!(config.predict.api_key_env, "QINGJIAN_API_KEY");
    assert!(config.predict.automatic);
    assert_eq!(config.predict.debounce_ms, 300);
    assert_eq!(config.predict.min_interval_ms, 3000);
}

/// 含章·知微下线后，老配置里的 `name = "zhiwei"` 按通变读，不让整个配置读失败。
#[test]
fn retired_zhiwei_model_reads_as_tongbian() {
    let config: Config = toml::from_str("[model]\nenabled = true\nname = \"zhiwei\"\n").unwrap();
    assert!(config.model.enabled);
    assert_eq!(config.model.name, LocalModel::Tongbian);
}

/// 设置程序启动时把下线的 `zhiwei` 改写成 `tongbian`，注释与别的键原样留着；已经是现在的取值就不碰文件。
#[test]
fn retired_zhiwei_is_rewritten_to_tongbian() {
    let path = std::env::temp_dir().join("qingjian-config-retired-zhiwei-test.toml");
    std::fs::write(
        &path,
        "[model]\n# 我的注释\nenabled = true\nname = \"zhiwei\"\n",
    )
    .unwrap();
    assert!(Config::rewrite_retired_values(&path).unwrap());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("# 我的注释"));
    assert!(text.contains("name = \"tongbian\""));
    assert!(text.contains("enabled = true"));
    assert!(!Config::rewrite_retired_values(&path).unwrap());
    std::fs::remove_file(&path).unwrap();
    let missing = std::env::temp_dir().join("qingjian-config-retired-missing-test.toml");
    assert!(!Config::rewrite_retired_values(&missing).unwrap());
    assert!(!missing.exists());
}

#[test]
fn emoji_reads_counts_and_old_switch() {
    let emoji = |value: &str| {
        toml::from_str::<Config>(&format!("[general]\nemoji = {value}\n"))
            .unwrap()
            .general
            .emoji
            .get()
    };
    assert_eq!(emoji("true"), 3);
    assert_eq!(emoji("false"), 0);
    assert_eq!(emoji("2"), 2);
    assert_eq!(emoji("0"), 0);
    assert_eq!(emoji("9"), 3);
    assert_eq!(emoji("-1"), 0);
    assert_eq!(emoji("\"yes\""), 3);
    assert_eq!(emoji("1.5"), 3);
}

#[test]
fn fuzzy_section_parses() {
    let config: Config = toml::from_str("[fuzzy]\nz_zh = true\nan_ang = true\n").unwrap();
    assert!(config.fuzzy.z_zh && config.fuzzy.an_ang && !config.fuzzy.n_l);
    assert!(config.fuzzy.any());
}

#[test]
fn general_and_shortcut_sections_parse() {
    let config: Config = toml::from_str(
        "[general]\npage_size = 5\npage_keys = \"[]\"\ntheme = \"dark\"\nlayout = \"horizontal\"\npreedit = \"window\"\n[shortcut]\nexpression = \"i\"\n",
    )
    .unwrap();
    assert_eq!(config.general.page_size(), 5);
    assert_eq!(config.general.page_keys(), ('[', ']'));
    // 旧写法：外观写在 theme 里
    assert_eq!(config.general.appearance(), Appearance::Dark);
    assert_eq!(config.general.theme_id(), DEFAULT_THEME);
    assert_eq!(config.general.layout, LayoutMode::Horizontal);
    assert_eq!(config.general.preedit, PreeditMode::Window);
    assert_eq!(config.general.learning_language, "en");
    assert!(config.general.english_candidates);
    assert_eq!(config.general.emoji, EmojiCount::new(3));
    assert_eq!(config.general.kaomoji, EmojiCount::new(1));
    assert_eq!(config.general.symbols, EmojiCount::new(1));
    assert!(config.general.english_in_chinese);
    assert_eq!(
        config.general.english_max_in_chinese(),
        qingjian_core::ENGLISH_CANDIDATES_MAX
    );
    assert_eq!(config.general.english_min_position(), 1);
    assert_eq!(
        config.general.traditional(),
        qingjian_core::TraditionalVariant::Off
    );
    assert_eq!(config.general.shuangpin(), None);
    assert_eq!(config.general.log_level, LogLevel::Info);
    assert_eq!(config.shortcut.mode.expression, 'i');
    assert_eq!(config.shortcut.mode.question, 'u');
    // 译词修饰键缺省分平台（Windows 是 Ctrl 系，其余 Option 系，见 shortcut.rs），断言跟着 Default 走
    assert_eq!(
        config.shortcut.translation,
        Config::default().shortcut.translation
    );
    assert_eq!(config.shortcut.switch_mode, SwitchKeys::default());
    assert!(config.general.english_mode);
    assert!(config.general.menubar_indicator);
    assert!(!config.general.mode_hint_at_caret);
}

#[test]
fn menubar_indicator_can_be_disabled() {
    let config: Config = toml::from_str("[general]\nmenubar_indicator = false\n").unwrap();
    assert!(!config.general.menubar_indicator);
}

#[test]
fn appearance_reads_legacy_theme_key() {
    let parse = |text: &str| toml::from_str::<Config>(text).unwrap().general;
    // 旧写法：外观写在 theme 里
    let legacy = parse("[general]\ntheme = \"light\"\n");
    assert_eq!(legacy.appearance(), Appearance::Light);
    assert_eq!(legacy.theme_id(), DEFAULT_THEME);
    // 新旧都在（设置页写了 appearance，旧的 theme 还留着）：appearance 为准
    let both = parse("[general]\ntheme = \"dark\"\nappearance = \"system\"\n");
    assert_eq!(both.appearance(), Appearance::System);
    assert_eq!(both.theme_id(), DEFAULT_THEME);
    // 新写法
    let new = parse("[general]\nappearance = \"dark\"\ntheme = \"sakura\"\n");
    assert_eq!(new.appearance(), Appearance::Dark);
    assert_eq!(new.theme_id(), "sakura");
    // 都没写
    let empty = parse("[general]\n");
    assert_eq!(empty.appearance(), Appearance::System);
    assert_eq!(empty.theme_id(), DEFAULT_THEME);
}

#[test]
fn writing_appearance_migrates_legacy_theme_line() {
    assert!(TEMPLATE.contains(&format!("{APPEARANCE_COMMENT}appearance = ")));
    assert!(TEMPLATE.contains(&format!("{THEME_COMMENT}theme = ")));
    let path = std::env::temp_dir().join("qingjian-config-migrate-theme-test.toml");
    std::fs::write(
        &path,
        "[general]\n# 候选窗口外观：system 跟随系统 / light 浅色 / dark 深色\ntheme = \"dark\"\nlayout = \"vertical\"\n",
    )
    .unwrap();
    Config::set_value(&path, "general", "appearance", "light").unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("{THEME_COMMENT}theme = \"qingjian\"\nlayout")));
    assert!(text.contains(&format!("{APPEARANCE_COMMENT}appearance = \"light\"")));
    assert_eq!(text.matches("候选窗口外观").count(), 1);
    let general = Config::load(&path).unwrap().general;
    assert_eq!(general.appearance(), Appearance::Light);
    assert_eq!(general.theme_id(), DEFAULT_THEME);
    // 已迁移过（或新写法）的不再动
    Config::set_value(&path, "general", "appearance", "dark").unwrap();
    let again = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        again,
        text.replace("appearance = \"light\"", "appearance = \"dark\"")
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn writing_theme_first_keeps_legacy_appearance() {
    let path = std::env::temp_dir().join("qingjian-config-migrate-theme-first-test.toml");
    std::fs::write(
        &path,
        "[general]\n# 候选窗口外观：system 跟随系统 / light 浅色 / dark 深色\ntheme = \"dark\"\n",
    )
    .unwrap();
    // 没切过外观、直接选了主题：旧的深色不能丢，注释也要换掉
    Config::set_value(&path, "general", "theme", "wechat").unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("{THEME_COMMENT}theme = \"wechat\"")));
    assert!(text.contains(&format!("{APPEARANCE_COMMENT}appearance = \"dark\"")));
    assert_eq!(text.matches("候选窗口外观").count(), 1);
    let general = Config::load(&path).unwrap().general;
    assert_eq!(general.appearance(), Appearance::Dark);
    assert_eq!(general.theme_id(), "wechat");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn set_value_writes_strings_and_integers() {
    let path = std::env::temp_dir().join("qingjian-config-set-value-test.toml");
    let _ = std::fs::remove_file(&path);
    Config::set_value(&path, "general", "page_size", 5i64).unwrap();
    Config::set_value(&path, "general", "appearance", "dark").unwrap();
    Config::set_value(&path, "shortcut", "question", "i").unwrap();
    let config = Config::load(&path).unwrap();
    assert_eq!(config.general.page_size, 5);
    assert_eq!(config.general.appearance(), Appearance::Dark);
    assert_eq!(config.shortcut.mode.question, 'i');
    let _ = std::fs::remove_file(&path);
}

#[test]
fn mode_keys_disable_and_calendar_shortcuts_roundtrip() {
    let path = std::env::temp_dir().join("qingjian-config-mode-calendar-test.toml");
    let _ = std::fs::remove_file(&path);
    Config::set_value(&path, "shortcut", "question", "").unwrap();
    Config::set_bool(&path, "general", "calendar_shortcuts", false).unwrap();
    let config = Config::load(&path).unwrap();
    assert_eq!(
        config.shortcut.mode.question,
        qingjian_core::ModeKeys::DISABLED
    );
    assert_eq!(config.shortcut.mode.expression, 'v');
    assert!(config.shortcut.mode.is_valid());
    assert!(!config.general.calendar_shortcuts);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn per_scheme_code_rules_go_into_nested_sections() {
    let path = std::env::temp_dir().join("qingjian-config-code-rules-test.toml");
    std::fs::write(&path, "[general]\ncode = \"wubi86\"\n").unwrap();
    Config::set_value(&path, "code.wubi86", "top", false).unwrap();
    Config::set_value(&path, "code.wubi86", "auto_commit", true).unwrap();
    Config::set_value(&path, "code.wubi86", "mixed_auto_commit", true).unwrap();
    Config::set_value(&path, "code.wubi86", "mixed_top", false).unwrap();
    Config::set_value(&path, "code.wubi86", "show_code", true).unwrap();
    Config::set_value(&path, "code.wubi86", "clear_on_empty", true).unwrap();
    Config::set_value(&path, "code.huma", "top", true).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[code.wubi86]") && !text.contains("[code]\n"));
    let config = Config::load(&path).unwrap();
    assert_eq!(
        config.code_rules("wubi86"),
        CodeRules {
            auto_commit: Some(true),
            top: Some(false),
            mixed_auto_commit: Some(true),
            mixed_top: Some(false),
            show_code: Some(true),
            clear_on_empty: Some(true),
        }
    );
    assert_eq!(config.code_rules("huma").top, Some(true));
    assert_eq!(config.code_rules("zhengma"), CodeRules::default());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn setters_keep_the_rest_of_an_inline_table_section() {
    // 手写的配置可以把分节写成行内表，加载时照样认；改其中一个键不能把同节其余的键清掉。
    let path = std::env::temp_dir().join("qingjian-config-inline-section-test.toml");
    std::fs::write(
        &path,
        "general = { page_size = 7 }\nfuzzy = { z_zh = true, n_l = true }\ncode = { wubi86 = { auto_commit = true } }\n",
    )
    .unwrap();
    Config::set_bool(&path, "fuzzy", "an_ang", true).unwrap();
    Config::set_value(&path, "general", "appearance", "dark").unwrap();
    Config::set_value(&path, "code.wubi86", "top", true).unwrap();
    let config = Config::load(&path).unwrap();
    assert_eq!(config.general.page_size, 7);
    assert_eq!(config.general.appearance(), Appearance::Dark);
    assert!(config.fuzzy.z_zh && config.fuzzy.n_l && config.fuzzy.an_ang);
    assert_eq!(
        config.code_rules("wubi86"),
        CodeRules {
            auto_commit: Some(true),
            top: Some(true),
            ..CodeRules::default()
        }
    );
    // 改过的分节照旧写成标准表。
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("[fuzzy]") && text.contains("[code.wubi86]"),
        "{text}"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn set_bool_keeps_comments_and_flips_only_that_key() {
    let path = std::env::temp_dir().join("qingjian-config-set-bool-test.toml");
    std::fs::write(
        &path,
        "# 头注释\n[fuzzy]\n# 说明\nz_zh = false\nn_l = true\n",
    )
    .unwrap();
    Config::set_bool(&path, "fuzzy", "z_zh", true).unwrap();
    Config::set_bool(&path, "predict", "enabled", true).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("# 头注释\n[fuzzy]\n# 说明\nz_zh = true\nn_l = true\n"),
        "{text}"
    );
    let config = Config::load(&path).unwrap();
    assert!(config.fuzzy.z_zh && config.fuzzy.n_l && config.predict.enabled);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn writes_create_the_data_directory_for_a_fresh_account() {
    let dir = std::env::temp_dir().join("qingjian-config-fresh-account-test");
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("Qingjian").join("config.toml");
    assert!(Config::write_template_if_missing(&path).unwrap());
    assert!(!Config::write_template_if_missing(&path).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), TEMPLATE);
    // 没有模板直接保存也行
    std::fs::remove_dir_all(&dir).unwrap();
    Config::set_bool(&path, "predict", "enabled", true).unwrap();
    assert!(Config::load(&path).unwrap().predict.enabled);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn set_bool_starts_from_template_when_missing() {
    let path = std::env::temp_dir().join("qingjian-config-set-bool-missing-test.toml");
    let _ = std::fs::remove_file(&path);
    Config::set_bool(&path, "predict", "enabled", true).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("# 青简输入法配置"));
    assert!(Config::load(&path).unwrap().predict.enabled);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn set_bool_refuses_broken_file() {
    let path = std::env::temp_dir().join("qingjian-config-set-bool-broken-test.toml");
    std::fs::write(&path, "[fuzzy\nz_zh = false\n").unwrap();
    assert!(matches!(
        Config::set_bool(&path, "fuzzy", "z_zh", true),
        Err(ConfigError::Edit { .. })
    ));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[fuzzy\nz_zh = false\n"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn missing_file_is_default() {
    let path = std::env::temp_dir().join("qingjian-config-missing-test.toml");
    let _ = std::fs::remove_file(&path);
    assert_eq!(Config::load(&path).unwrap(), Config::default());
}

#[test]
fn font_sizes_and_animations_parse_and_default() {
    let config: Config = toml::from_str(
        "[general]\ncandidate_font_size = 20\npreedit_font_size = 15\nannotation_font_size = 13.5\nindex_font_size = 12\nanimations = false\ncandidate_diff_highlight = false\n",
    )
    .unwrap();
    assert_eq!(config.general.candidate_font_size.get(), Some(20.0));
    assert_eq!(config.general.preedit_font_size.get(), Some(15.0));
    assert_eq!(config.general.annotation_font_size.get(), Some(13.5));
    assert_eq!(config.general.index_font_size.get(), Some(12.0));
    assert!(!config.general.animations);
    assert!(!config.general.candidate_diff_highlight);
    let default = Config::default();
    assert_eq!(default.general.candidate_font_size.get(), None);
    assert_eq!(default.general.preedit_font_size.get(), None);
    assert_eq!(default.general.index_font_size.get(), None);
    assert!(default.general.animations);
    assert!(default.general.candidate_diff_highlight);
    assert_eq!(FontSize(-3.0).get(), None);
}

#[test]
fn font_weight_rounds_to_fifties_and_zero_follows_the_theme() {
    let weight = |value: u16| {
        let mut general = Config::default().general;
        general.candidate_font_weight = value;
        general.candidate_font_weight()
    };
    assert_eq!(weight(0), None);
    assert_eq!(weight(450), Some(450));
    assert_eq!(weight(500), Some(500));
    assert_eq!(weight(449), Some(450));
    assert_eq!(weight(424), Some(400));
    assert_eq!(weight(880), Some(900));
    assert_eq!(weight(99), None);
    assert_eq!(weight(1000), None);
}

#[test]
fn candidate_window_size_parses_clamps_and_defaults() {
    let config: Config = toml::from_str("[general]\ncandidate_window_size = 85\n").unwrap();
    assert_eq!(config.general.candidate_window_size, 85);
    assert!((config.general.candidate_window_scale() - 0.85).abs() < f32::EPSILON);
    let mut general = Config::default().general;
    assert_eq!(general.candidate_window_size, 100);
    assert!((general.candidate_window_scale() - 1.0).abs() < f32::EPSILON);
    // 手改配置写出范围时不报错，按 75%–150% 夹住。
    general.candidate_window_size = 10;
    assert!((general.candidate_window_scale() - 0.75).abs() < f32::EPSILON);
    general.candidate_window_size = 200;
    assert!((general.candidate_window_scale() - 1.5).abs() < f32::EPSILON);
    assert!((candidate_window_scale(0) - 0.75).abs() < f32::EPSILON);
    assert!((candidate_window_scale(255) - 1.5).abs() < f32::EPSILON);
}

#[test]
fn font_size_edits_ignore_echoed_theme_size() {
    let unset = FontSize::default();
    // 框里显示主题的 17，原样交回不写
    assert_eq!(unset.edited(Some(17.0), Some(17.0)), None);
    assert_eq!(unset.edited(Some(20.0), Some(17.0)), Some(FontSize(20.0)));
    // 设过 20：清空或填 0 回到主题的
    assert_eq!(FontSize(20.0).edited(None, Some(17.0)), Some(FontSize(0.0)));
    assert_eq!(
        FontSize(20.0).edited(Some(0.0), Some(17.0)),
        Some(FontSize(0.0))
    );
    // 设过 20 再填主题的 17：照写（用户明确要 17）
    assert_eq!(
        FontSize(20.0).edited(Some(17.0), Some(17.0)),
        Some(FontSize(17.0))
    );
    assert_eq!(unset.edited(None, Some(17.0)), None);
}

#[test]
fn cloud_trigger_settings_parse_and_round_trip() {
    let config: Config =
        toml::from_str("[predict]\nautomatic = true\ndebounce_ms = 1200\nmin_interval_ms = 5000\n")
            .unwrap();
    assert!(config.predict.automatic);
    assert_eq!(config.predict.debounce_ms, 1200);
    assert_eq!(config.predict.min_interval_ms, 5000);
    assert_eq!(
        toml::from_str::<Config>(&toml::to_string(&config).unwrap()).unwrap(),
        config
    );
}

#[test]
fn manual_prediction_shortcut_round_trips() {
    let config: Config = toml::from_str("[shortcut]\npredict = \"ctrl+alt+k\"\n").unwrap();
    assert_eq!(config.shortcut.predict.key, 'k');
    assert_eq!(
        toml::from_str::<Config>(&toml::to_string(&config).unwrap()).unwrap(),
        config
    );
}

/// 基础词库开关单独一项：旧配置没写 `base` 时开着，用户词库叫 base 也不影响它。
#[test]
fn base_dictionary_switch_is_separate_from_disabled_files() {
    let config: Config = toml::from_str("[dictionaries]\ndisabled = [\"base\"]\n").unwrap();
    assert!(config.dictionaries.base);
    assert!(!config.dictionaries.is_enabled("base"));
    let config: Config = toml::from_str("[dictionaries]\nbase = false\n").unwrap();
    assert!(!config.dictionaries.base);
}

#[test]
fn theme_fonts_remember_per_theme_and_fallback_to_legacy_font() {
    let legacy: Config =
        toml::from_str("[general]\ntheme = \"qingjian\"\nfont = \"Maple Mono NF CN\"\n").unwrap();
    assert_eq!(legacy.active_font(FontSlot::Candidate), "Maple Mono NF CN");

    let per_theme: Config = toml::from_str(
        "[general]\ntheme = \"retro-pixel\"\nfont = \"Legacy Font\"\n\n[theme_fonts]\nqingjian = \"Maple Mono NF CN\"\nretro-pixel = \"\"\n",
    )
    .unwrap();
    // 显式空串表示「跟随主题」，不再回退到旧全局 font
    assert_eq!(per_theme.active_font(FontSlot::Candidate), "");
    assert_eq!(
        per_theme.font_for_theme("qingjian", FontSlot::Candidate),
        "Maple Mono NF CN"
    );
    assert_eq!(
        per_theme.font_for_theme("sakura", FontSlot::Candidate),
        "Legacy Font"
    );

    let clean: Config = toml::from_str(
        "[general]\ntheme = \"retro-pixel\"\n\n[theme_fonts]\nqingjian = \"Maple Mono NF CN\"\n",
    )
    .unwrap();
    assert_eq!(clean.active_font(FontSlot::Candidate), "");
    assert_eq!(
        clean.font_for_theme("qingjian", FontSlot::Candidate),
        "Maple Mono NF CN"
    );
    assert_eq!(
        toml::from_str::<Config>(&toml::to_string(&clean).unwrap()).unwrap(),
        clean
    );
}

/// 六处字体各记各的；只有候选字认旧版的全局字体。
#[test]
fn font_slots_are_independent_and_only_the_candidate_reads_the_legacy_font() {
    let config: Config = toml::from_str(
        "[general]\ntheme = \"sakura\"\nfont = \"Legacy Font\"\n\n[theme_annotation_fonts]\nsakura = \" Kaiti SC \"\n",
    )
    .unwrap();
    let fonts = FontSlot::ALL.map(|slot| config.active_font(slot));
    assert_eq!(fonts, ["Legacy Font", "", "", "Kaiti SC", "", ""]);
    // 分节名就是配置里的字段名，写进去能读回来
    for slot in FontSlot::ALL {
        let text = format!("[{}]\nqingjian = \"Georgia\"\n", slot.section());
        let config: Config = toml::from_str(&text).unwrap();
        assert_eq!(config.font_for_theme("qingjian", slot), "Georgia");
    }
}
