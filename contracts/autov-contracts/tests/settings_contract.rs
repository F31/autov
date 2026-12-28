use autov_contracts::error::ErrorCode;
use autov_contracts::settings::{redact_diagnostic_text, WorkspaceSettings};

#[test]
fn workspace_settings_defaults_are_privacy_safe_and_valid() {
    let settings = WorkspaceSettings::default();
    settings.validate().expect("default settings valid");
    assert!(!settings.privacy.telemetry_enabled);
    assert!(!settings.privacy.remote_providers_enabled);
    assert!(!settings.privacy.background_analysis_enabled);
    assert!(!settings.model_connection.enabled);
    assert!(!settings.effective_model_connection_enabled());
    assert!(!settings.effective_background_analysis_enabled());
    assert!(!settings.diagnostics.include_local_paths);
    assert!(!settings.diagnostics.include_environment);
}

#[test]
fn workspace_settings_reject_empty_paths_and_remote_models_by_default() {
    let mut settings = WorkspaceSettings::default();
    settings.paths.cache_dir = Some(" ".to_owned());
    let error = settings.validate().expect_err("blank path rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut settings = WorkspaceSettings::default();
    settings.model_connection.enabled = true;
    settings.model_connection.endpoint = Some("https://api.example.com/v1".to_owned());
    let error = settings
        .validate()
        .expect_err("remote endpoint disabled by default");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    settings.privacy.remote_providers_enabled = true;
    settings
        .validate()
        .expect("explicit remote provider opt-in");
    assert!(settings.effective_model_connection_enabled());
}

#[test]
fn workspace_settings_loopback_model_and_background_analysis_are_gated() {
    let mut settings = WorkspaceSettings::default();
    settings.model_connection.enabled = true;
    settings.model_connection.endpoint = Some("http://127.0.0.1:11434".to_owned());
    settings.validate().expect("loopback model is allowed");
    assert!(settings.effective_model_connection_enabled());
    assert!(!settings.effective_background_analysis_enabled());
    settings.privacy.background_analysis_enabled = true;
    assert!(settings.effective_background_analysis_enabled());
    settings.model_connection.enabled = false;
    assert!(!settings.effective_model_connection_enabled());
    assert!(!settings.effective_background_analysis_enabled());
}

#[test]
fn diagnostic_text_redacts_secrets_and_local_paths_by_default() {
    let text =
        "failed C:\\Users\\alice\\secret.mp4 at /home/alice/private.txt with token sk-live-123";
    let redacted = redact_diagnostic_text(text, &["sk-live-123"]);
    assert!(!redacted.contains("alice"));
    assert!(!redacted.contains("secret.mp4"));
    assert!(!redacted.contains("private.txt"));
    assert!(!redacted.contains("sk-live-123"));
    assert!(redacted.contains("<redacted-path>"));
    assert!(redacted.contains("<redacted>"));
    assert!(redacted.contains("failed"));
}
