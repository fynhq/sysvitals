//! Settings config load/save and corrupt-file backup.

use std::path::{Path, PathBuf};

use sysvitals_core::Config;
use sysvitals_support::{log_event, log_sanitize_issues};

pub(crate) fn backup_corrupt_config(path: &Path, reason: &str) -> Option<PathBuf> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let backup = path.with_file_name(format!(
        "config.toml.corrupt-{stamp}-{}",
        std::process::id()
    ));
    match std::fs::rename(path, &backup) {
        Ok(()) => {
            log_event(
                "WARN",
                &format!(
                    "settings: {reason}; backed up to {}; using defaults",
                    backup.display()
                ),
            );
            Some(backup)
        }
        Err(e) => {
            log_event(
                "WARN",
                &format!(
                    "settings: {reason}; could not back up to {} ({e}); using defaults",
                    backup.display()
                ),
            );
            None
        }
    }
}

#[derive(Clone)]
pub(crate) enum ConfigLoadNotice {
    ResetAfterBackup { backup: PathBuf },
    ReadFailed,
}

pub(crate) struct LoadedConfig {
    pub(crate) config: Config,
    pub(crate) save_enabled: bool,
    pub(crate) notice: Option<ConfigLoadNotice>,
}

pub(crate) fn load_config_with_backup() -> LoadedConfig {
    let Ok(path) = sysvitals_core::config::config_path() else {
        log_event(
            "WARN",
            "settings: cannot resolve the config path; using defaults",
        );
        return LoadedConfig {
            config: Config::default(),
            save_enabled: false,
            notice: Some(ConfigLoadNotice::ReadFailed),
        };
    };
    load_config_at(&path)
}

pub(crate) fn load_config_at(path: &Path) -> LoadedConfig {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            log_event(
                "INFO",
                &format!(
                    "settings: config not found at {}; using defaults",
                    path.display()
                ),
            );
            return LoadedConfig {
                config: Config::first_run(),
                save_enabled: true,
                notice: None,
            };
        }
        Err(e) => {
            if e.kind() == std::io::ErrorKind::InvalidData {
                return reset_after_backup(path, &format!("config is not valid UTF-8: {e}"));
            }
            log_event(
                "WARN",
                &format!("settings: config read failed: {e}; using defaults and disabling saves"),
            );
            return LoadedConfig {
                config: Config::first_run(),
                save_enabled: false,
                notice: Some(ConfigLoadNotice::ReadFailed),
            };
        }
    };
    match Config::from_toml_str(&text) {
        Ok((cfg, issues)) => {
            log_sanitize_issues("settings: config repair", &issues);
            log_event(
                "INFO",
                &format!("settings: config loaded from {}", path.display()),
            );
            LoadedConfig {
                config: cfg,
                save_enabled: true,
                notice: None,
            }
        }
        Err(e) => reset_after_backup(path, &format!("config parse failed: {e}")),
    }
}

fn reset_after_backup(path: &Path, reason: &str) -> LoadedConfig {
    match backup_corrupt_config(path, reason) {
        Some(backup) => LoadedConfig {
            config: Config::default(),
            save_enabled: true,
            notice: Some(ConfigLoadNotice::ResetAfterBackup { backup }),
        },
        None => LoadedConfig {
            config: Config::default(),
            save_enabled: false,
            notice: Some(ConfigLoadNotice::ReadFailed),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{backup_corrupt_config, load_config_at, ConfigLoadNotice};
    use sysvitals_core::Config;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "sysvitals-settings-test-{tag}-{}-{stamp}",
            std::process::id()
        ))
    }

    #[test]
    fn a_corrupt_config_is_moved_aside_not_deleted() {
        let dir = temp_dir("corrupt");
        std::fs::create_dir_all(&dir).expect("create the temp directory");
        let path = dir.join("config.toml");
        std::fs::write(&path, "not = [valid").expect("write the corrupt file");

        let backup = backup_corrupt_config(&path, "test").expect("the rename succeeds");
        assert!(!path.exists(), "the original name must be gone");
        assert_eq!(
            std::fs::read_to_string(&backup).expect("read the backup"),
            "not = [valid"
        );
        assert!(backup
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .starts_with("config.toml.corrupt-"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_file_has_nothing_to_back_up() {
        let dir = temp_dir("missing");
        std::fs::create_dir_all(&dir).expect("create the temp directory");
        let path = dir.join("config.toml");
        assert!(backup_corrupt_config(&path, "test").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_config_keeps_saving_enabled_without_a_notice() {
        let dir = temp_dir("load-missing");
        std::fs::create_dir_all(&dir).expect("create the temp directory");
        let path = dir.join("config.toml");
        let loaded = load_config_at(&path);
        assert!(loaded.save_enabled);
        assert!(loaded.notice.is_none());
        let (indicator_defaults, _) =
            Config::load(&path).expect("the indicator loads first-run defaults");
        assert_eq!(
            loaded.config, indicator_defaults,
            "Settings must start from the same first-run defaults as the indicator"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_repaired_config_reports_its_backup_and_keeps_saving_enabled() {
        let dir = temp_dir("load-corrupt");
        std::fs::create_dir_all(&dir).expect("create the temp directory");
        let path = dir.join("config.toml");
        std::fs::write(&path, "not = [valid").expect("write the corrupt file");

        let loaded = load_config_at(&path);
        assert!(loaded.save_enabled);
        let Some(ConfigLoadNotice::ResetAfterBackup { backup }) = loaded.notice else {
            panic!("a backed-up reset must be reported to the UI");
        };
        assert_eq!(
            std::fs::read_to_string(&backup).expect("read the backup"),
            "not = [valid"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
