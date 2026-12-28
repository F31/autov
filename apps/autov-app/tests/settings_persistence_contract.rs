use autov_contracts::error::ErrorCode;
use autov_contracts::settings::WorkspaceSettings;
use autov_infra::SqliteUnitOfWork;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }

    fn database(&self) -> PathBuf {
        self.path.join(".autov").join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn workspace_settings_default_round_trip_and_invalid_rejection(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("settings-persistence")?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let defaults = autov_core::settings::get_workspace_settings(&mut uow)?;
    assert_eq!(defaults, WorkspaceSettings::default());
    let mut settings = defaults.clone();
    settings.paths.cache_dir = Some("C:/Users/public/autov-cache".to_owned());
    settings.capability_pack_dirs = vec!["D:/autov/packs".to_owned()];
    settings.model_connection.enabled = true;
    settings.model_connection.endpoint = Some("http://127.0.0.1:11434".to_owned());
    settings.model_connection.model = Some("local-test-model".to_owned());
    settings.privacy.background_analysis_enabled = true;
    let saved = autov_core::settings::update_workspace_settings(&mut uow, &settings, 10_000)?;
    assert_eq!(saved, settings);
    drop(uow);

    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let reopened = autov_core::settings::get_workspace_settings(&mut uow)?;
    assert_eq!(reopened, settings);
    assert!(reopened.effective_model_connection_enabled());
    assert!(reopened.effective_background_analysis_enabled());
    let mut invalid = settings.clone();
    invalid.paths.cache_dir = Some(" ".to_owned());
    let error = autov_core::settings::update_workspace_settings(&mut uow, &invalid, 10_100)
        .expect_err("invalid settings rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        autov_core::settings::get_workspace_settings(&mut uow)?,
        settings
    );
    Ok(())
}

#[test]
fn workspace_setting_directories_fall_back_when_unavailable(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("settings-paths")?;
    let existing_dir = workspace.path.join("configured-diagnostics");
    std::fs::create_dir_all(&existing_dir)?;
    let existing_pack = workspace.path.join("packs-ok");
    std::fs::create_dir_all(&existing_pack)?;
    let not_a_dir = workspace.path.join("not-a-dir");
    std::fs::write(&not_a_dir, b"file")?;
    let missing = workspace.path.join("missing-cache");
    let mut settings = WorkspaceSettings::default();
    settings.paths.cache_dir = Some(missing.to_string_lossy().into_owned());
    settings.paths.model_dir = Some(not_a_dir.to_string_lossy().into_owned());
    settings.paths.diagnostics_dir = Some(existing_dir.to_string_lossy().into_owned());
    settings.capability_pack_dirs = vec![
        not_a_dir.to_string_lossy().into_owned(),
        missing.to_string_lossy().into_owned(),
        existing_pack.to_string_lossy().into_owned(),
    ];
    let resolved = autov_core::settings::resolve_workspace_directories(&settings, &workspace.path)?;
    assert_eq!(resolved.len(), 3);
    let cache = &resolved[0];
    assert!(cache.used_fallback);
    assert_eq!(
        cache.effective_path,
        workspace.path.join(".autov").join("cache")
    );
    assert!(cache.effective_path.is_dir());
    let model = &resolved[1];
    assert!(model.used_fallback);
    assert_eq!(
        model.effective_path,
        workspace.path.join(".autov").join("models")
    );
    let diagnostics = &resolved[2];
    assert!(!diagnostics.used_fallback);
    assert_eq!(diagnostics.effective_path, existing_dir);
    let packs = autov_core::settings::usable_capability_pack_directories(&settings)?;
    assert_eq!(packs, vec![existing_pack]);
    Ok(())
}
