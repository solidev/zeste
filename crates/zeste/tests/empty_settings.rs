//! A variable set to nothing is one not set, for every reader of zeste's
//! own (`zeste_db::settings`): what a `.env` or a compose file with
//! `ZESTE_STORAGE=` gives. One test in its own binary: it sets the
//! process's environment and its current folder.

#![cfg(all(feature = "storage", feature = "mail", feature = "cache"))]

#[test]
fn an_empty_variable_is_one_not_set() {
    let folder = std::env::temp_dir().join(format!("zeste-empty-settings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::env::set_current_dir(&folder).unwrap();
    for name in [
        "ZESTE_STORAGE",
        "ZESTE_MEDIA_URL",
        "ZESTE_STORAGE_PRIVATE",
        "ZESTE_STORAGE_ACCEL",
        "ZESTE_MAIL_URL",
        "ZESTE_MAIL_FROM",
        "ZESTE_MAIL_REDIRECT",
    ] {
        // SAFETY: the only test of this binary, before anything reads the
        // environment.
        unsafe { std::env::set_var(name, "") };
    }
    unsafe { std::env::set_var("ZESTE_CACHE_URL", "   ") };

    // The default folder, `./media`, rather than an error.
    zeste::storage::Storage::from_env().unwrap();
    assert!(folder.join("media").is_dir());
    // The console, rather than an error.
    zeste::mail::Mailer::from_env().unwrap();
    // The memory store, rather than an error.
    zeste::cache::Cache::from_env().unwrap();

    let _ = std::fs::remove_dir_all(&folder);
}
