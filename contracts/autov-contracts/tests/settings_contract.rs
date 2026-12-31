use autov_contracts::error::ErrorCode;
use autov_contracts::settings::{
    is_loopback_endpoint, redact_diagnostic_text, DiagnosticBundle, WorkspaceSettings,
    DIAGNOSTIC_BUNDLE_SCHEMA_VERSION,
};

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
fn loopback_endpoint_classification_accepts_only_local_forms() {
    for endpoint in [
        "http://127.0.0.1",
        "http://127.0.0.1:11434",
        "http://localhost",
        "http://localhost:8080",
        "http://[::1]",
        "http://[::1]:11434",
        "HTTP://LOCALHOST:11434",
        "  http://127.0.0.1:11434  ",
    ] {
        assert!(
            is_loopback_endpoint(endpoint),
            "{endpoint} must be classified as loopback"
        );
    }
    for endpoint in [
        "https://127.0.0.1:11434",
        "http://127.0.0.1.evil.example:11434",
        "http://localhost.evil.example:11434",
        "http://10.0.0.1:11434",
        "http://192.168.1.5:11434",
        "http://example.com:11434",
        "http://user@127.0.0.1:11434",
        "http://[::ffff:127.0.0.1]:11434",
        "http://[::1",
    ] {
        assert!(
            !is_loopback_endpoint(endpoint),
            "{endpoint} must not be classified as loopback"
        );
    }
    let mut settings = WorkspaceSettings::default();
    settings.model_connection.enabled = true;
    settings.model_connection.endpoint = Some("http://localhost:11434".to_owned());
    settings
        .validate()
        .expect("localhost endpoint is allowed without remote opt-in");
    settings.model_connection.endpoint = Some("http://[::1]:11434".to_owned());
    settings
        .validate()
        .expect("IPv6 loopback endpoint is allowed without remote opt-in");
    settings.model_connection.endpoint = Some("http://127.0.0.1.evil.example:11434".to_owned());
    assert!(
        settings.validate().is_err(),
        "loopback lookalike endpoint must still require remote opt-in"
    );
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

#[test]
fn diagnostic_bundle_redacts_local_paths_and_secrets_by_default() {
    let mut settings = WorkspaceSettings::default();
    settings.paths.cache_dir = Some("C:\\Users\\bob\\cache".to_owned());
    let entries = vec!["cache at C:\\Users\\bob\\autov with token super-secret".to_owned()];
    let bundle =
        DiagnosticBundle::new(settings, 1_000, &entries, &["super-secret"]).expect("bundle");
    assert_eq!(bundle.schema_version, DIAGNOSTIC_BUNDLE_SCHEMA_VERSION);
    assert!(bundle.redacted_by_default);
    assert!(!bundle.entries[0].contains("bob"));
    assert!(!bundle.entries[0].contains("super-secret"));
    let json = serde_json::to_string(&bundle).expect("serialize");
    assert!(!json.contains("bob"));
    assert!(!json.contains("super-secret"));
    let error = DiagnosticBundle::new(WorkspaceSettings::default(), 0, &[], &[])
        .expect_err("non-positive generated time rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}
