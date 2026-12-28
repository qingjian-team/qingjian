//! Linux 本地输入服务；云联想与本地模型按配置加载，之后改配置由热加载应用。
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod paths;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use qingjian_core::Language;
    use qingjian_linux_server::{
        AssemblySpec, LanguageModelFiles, ModelDirs, Router, RouterConfig, assembly,
    };
    use qingjian_platform::pronunciations::ENGLISH_PRONUNCIATIONS_FILE;
    use qingjian_platform::{Config, UserDirs};
    use std::path::PathBuf;
    if std::env::args().any(|arg| arg == "--version") {
        println!("qingjian-linux-server {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let config_path = paths::config_path();
    if let Some(parent) = config_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Config::write_template_if_missing(&config_path)?;
    let config = Config::load(&config_path)?;
    std::fs::create_dir_all(paths::log_dir())?;
    let appender = tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("server")
        .filename_suffix("log")
        .max_log_files(7)
        .build(paths::log_dir())?;
    let (writer, _guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_ansi(false)
        .with_writer(writer)
        .init();
    let root = paths::resource_root().ok_or("product resources missing; set QINGJIAN_RESOURCES")?;
    let dictionary = std::env::var_os("QINGJIAN_DICT")
        .map(PathBuf::from)
        .or_else(|| paths::generated(&root, "dict.qj"))
        .unwrap_or_else(|| root.join("assets/sample/dict.tsv"));
    let user = UserDirs::at(paths::user_dir());
    user.prepare();
    let downloads = user.downloads();
    let mut spec = AssemblySpec {
        glossary: assembly::learning_language(&config).and_then(|lang| {
            assembly::glossary_file(&root, Some(&downloads), lang).map(|p| (lang, p))
        }),
        english_glossary: assembly::glossary_file(&root, Some(&downloads), Language::Chinese),
        english: paths::generated(&root, "english.qj")
            .or_else(|| paths::asset(&root, "sample/english.tsv")),
        english_ipa: paths::generated(&root, ENGLISH_PRONUNCIATIONS_FILE),
        emoji: ["emoji/emoji-zh.tsv", "emoji/emoji-en.tsv"]
            .into_iter()
            .filter_map(|n| paths::asset(&root, n))
            .collect(),
        language_model: LanguageModelFiles::find(&root.join("data/generated")),
        bundled_dicts_dir: Some(root.join("data/generated/dicts")),
        bundled_reigns: paths::generated(&root, "reigns.tsv"),
        bundled_misreadings: paths::generated(&root, "misreadings.tsv"),
        bundled_chars_dir: ["data/generated/chars", "assets/sample/chars"]
            .into_iter()
            .map(|dir| root.join(dir))
            .find(|dir| dir.is_dir()),
        dictionaries: config.dictionaries.clone(),
        blocked_words: config.blocked_words.clone(),
        user: Some(user.clone()),
        input_log: config.general.input_log,
        ..AssemblySpec::new(dictionary)
    };
    let mut engine = match assembly::assemble(&spec) {
        Ok(engine) => engine,
        Err(error) => {
            tracing::warn!(%error, "main dictionary unavailable, falling back to the sample");
            spec.dict = root.join("assets/sample/dict.tsv");
            assembly::assemble(&spec)?
        }
    };
    engine.set_fuzzy(config.fuzzy.clone());
    engine.set_shuangpin_raw_preedit(config.general.shuangpin_raw_preedit);
    engine.set_shuangpin_raw_window(config.general.shuangpin_raw_window);
    engine.set_shuangpin_full_pinyin(config.general.shuangpin_full_pinyin);
    engine.set_shuangpin_abbreviation(config.general.shuangpin_abbreviation);
    engine.set_hold_selections(config.general.hold_selections);
    engine.set_context_memory(config.model.context_memory_seconds);
    engine.set_shift_letter_compose(config.general.shift_letter.compose());
    engine.set_learning(config.general.learning);
    engine.set_vocabulary_enabled(config.general.vocabulary);
    engine.set_auto_phrase(config.auto_phrase.enabled, config.auto_phrase.max_chars);
    engine.set_chinese_first(config.general.chinese_first);
    engine.set_spelling_correction(config.general.spelling_correction);
    engine.set_misreading_correction(config.general.misreading_correction);
    engine.set_zero_initial_abbreviation(config.general.zero_initial_abbreviation);
    engine.set_emoji_limit(usize::from(config.general.emoji.get()));
    engine.set_kaomoji_limit(usize::from(config.general.kaomoji.get()));
    engine.set_symbol_limit(usize::from(config.general.symbols.get()));
    engine.set_traditional(config.general.traditional());
    engine.set_english_in_chinese(config.general.english_in_chinese);
    engine.set_english_max_in_chinese(config.general.english_max_in_chinese());
    engine.set_english_min_position(config.general.english_min_position());
    engine.set_calendar_shortcuts(config.general.calendar_shortcuts);
    engine.set_calendar_shortcuts_first(config.general.calendar_shortcuts_first);
    engine.set_mode_keys(config.shortcut.mode);
    engine
        .set_custom_phrases(config.custom_phrases.clone())
        .map_err(std::io::Error::other)?;
    engine.set_chinese_glossary(qingjian_platform::load_chinese_glossary(&config_path));
    let usage_path = user.records().join(qingjian_predict::API_USAGE_FILE);
    assembly::attach_cloud(&mut engine, &config.predict, Some(usage_path));
    engine.log_session(env!("CARGO_PKG_VERSION"), "linux");
    let mut router = Router::new(engine, RouterConfig::from(&config));
    router.configure_local_model(
        ModelDirs {
            downloaded: Some(user.models()),
            bundled_root: root.clone(),
        },
        &config.model,
    );
    router.watch_config(&config, config_path, root, user);
    extern "C" fn stop(_: libc::c_int) {
        qingjian_linux_server::ipc::request_shutdown();
    }
    unsafe {
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
    }
    let socket = qingjian_platform::protocol::linux::socket_path();
    tracing::info!(path = %socket.display(), "Qingjian Linux Server started");
    qingjian_linux_server::ipc::serve_socket(socket, &mut router)?;
    Ok(())
}
fn main() {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    if let Err(error) = run() {
        eprintln!("青简启动失败：{error}");
        std::process::exit(1);
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    eprintln!("qingjian-linux-server 仅支持 Linux 与 FreeBSD");
}
