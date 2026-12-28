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
