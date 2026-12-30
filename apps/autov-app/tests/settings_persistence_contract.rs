use autov_contracts::error::ErrorCode;
use autov_contracts::settings::{SaveUserPreferenceRequest, WorkspaceSettings};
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

#[test]
fn user_preferences_are_explicit_soft_preferences_and_removable(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("user-preferences")?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    assert!(autov_core::settings::list_user_preferences(&mut uow, None)?.is_empty());
    let saved = autov_core::settings::save_user_preference(
        &mut uow,
        &SaveUserPreferenceRequest {
            preference_id: "pref-1".to_owned(),
            actor_id: "alice".to_owned(),
            key: "caption_tone".to_owned(),
            value: "简洁中文".to_owned(),
            enabled: true,
        },
        1_000,
    )?;
    assert_eq!(saved.created_at_ms, 1_000);
    assert_eq!(saved.updated_at_ms, 1_000);
    assert!(saved.enabled);
    autov_core::settings::save_user_preference(
        &mut uow,
        &SaveUserPreferenceRequest {
            preference_id: "pref-2".to_owned(),
            actor_id: "bob".to_owned(),
            key: "caption_tone".to_owned(),
            value: "friendly".to_owned(),
            enabled: true,
        },
        1_100,
    )?;
    assert_eq!(
        autov_core::settings::list_user_preferences(&mut uow, Some("alice"))?.len(),
        1
    );
    let updated = autov_core::settings::save_user_preference(
        &mut uow,
        &SaveUserPreferenceRequest {
            preference_id: "pref-1".to_owned(),
            actor_id: "alice".to_owned(),
            key: "caption_tone".to_owned(),
            value: "更正式的中文".to_owned(),
            enabled: false,
        },
        2_000,
    )?;
    assert_eq!(updated.created_at_ms, 1_000);
    assert_eq!(updated.updated_at_ms, 2_000);
    assert!(!updated.enabled);
    assert_eq!(updated.value, "更正式的中文");
    let duplicate_key = autov_core::settings::save_user_preference(
        &mut uow,
        &SaveUserPreferenceRequest {
            preference_id: "pref-3".to_owned(),
            actor_id: "alice".to_owned(),
            key: "caption_tone".to_owned(),
            value: "another".to_owned(),
            enabled: true,
        },
        2_100,
    )
    .expect_err("duplicate actor/key must be rejected");
    assert_eq!(duplicate_key.code, ErrorCode::ValidationFailed);
    let rebound = autov_core::settings::save_user_preference(
        &mut uow,
        &SaveUserPreferenceRequest {
            preference_id: "pref-1".to_owned(),
            actor_id: "alice".to_owned(),
            key: "other_key".to_owned(),
            value: "x".to_owned(),
            enabled: true,
        },
        2_200,
    )
    .expect_err("preference id cannot be rebound to another actor/key");
    assert_eq!(rebound.code, ErrorCode::ValidationFailed);
    assert_eq!(
        autov_core::settings::list_user_preferences(&mut uow, None)?.len(),
        2
    );
    assert!(autov_core::settings::delete_user_preference(
        &mut uow, "pref-1", 2_300
    )?);
    assert!(!autov_core::settings::delete_user_preference(
        &mut uow, "pref-1", 2_400
    )?);
    assert!(autov_core::settings::list_user_preferences(&mut uow, Some("alice"))?.is_empty());
    drop(uow);
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let bob = autov_core::settings::list_user_preferences(&mut uow, Some("bob"))?;
    assert_eq!(bob.len(), 1);
    assert_eq!(bob[0].preference_id, "pref-2");
    let settings = autov_core::settings::get_workspace_settings(&mut uow)?;
    assert_eq!(settings.preferences, bob);
    Ok(())
}

#[test]
fn preference_is_not_authorization_and_does_not_advance_policy_epoch(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("preference-not-authorization")?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let workspace_id = autov_contracts::ids::WorkspaceId::default_workspace()?;
    let epoch_before = autov_core::policy::current_policy_epoch(&mut uow, &workspace_id)?;
    let saved = autov_core::settings::save_user_preference(
        &mut uow,
        &SaveUserPreferenceRequest {
            preference_id: "pref-allow-paid".to_owned(),
            actor_id: "alice".to_owned(),
            key: "allow_paid".to_owned(),
            value: "true".to_owned(),
            enabled: true,
        },
        1_000,
    )?;
    assert!(saved.enabled);
    assert_eq!(
        autov_core::policy::current_policy_epoch(&mut uow, &workspace_id)?,
        epoch_before
    );
    let check = autov_core::policy::AuthorizationCheck {
        workspace_id,
        project_id: Some(autov_contracts::ids::ProjectId::new(
            "preference-not-authorization-project",
        )?),
        actor: "alice".to_owned(),
        action: autov_contracts::policy::AuthorizationAction::Paid,
        plan_hash: autov_contracts::content::ContentHash::from_bytes(
            b"preference-not-authorization-plan",
        ),
        agent_run_id: Some("preference-not-authorization-run".to_owned()),
        cost: 0,
        destinations: Default::default(),
        data_classes: Default::default(),
        now_ms: 1_000,
        policy_epoch: epoch_before,
    };
    let decision = autov_core::policy::authorize_action(&check, None);
    assert!(!decision.allowed);
    let error = decision
        .error
        .expect("paid action without grant must be denied");
    assert_eq!(error.code, ErrorCode::AuthorizationRequired);
    assert_eq!(
        autov_core::settings::list_user_preferences(&mut uow, Some("alice"))?.len(),
        1
    );
    Ok(())
}
