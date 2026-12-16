use autov_contracts::capability::{SourceFetchPurpose, SourceFetchRequest};
use autov_contracts::ports::{CancelToken, SourceFetchProvider};
use autov_providers::SafeSourceFetchProvider;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Opt-in real-network acceptance test. Run with:
/// `AUTOV_PUBLIC_TEST_URL=https://example.test/file.png cargo test -p autov-providers --test public_source -- --ignored --nocapture`
#[test]
#[ignore = "requires an explicitly authorized public direct-file URL and network access"]
fn public_source_download_succeeds() {
    let url = std::env::var("AUTOV_PUBLIC_TEST_URL")
        .expect("AUTOV_PUBLIC_TEST_URL must name an authorized public direct-file URL");
    let mut destination = std::env::temp_dir();
    destination.push(format!(
        "autov-public-source-{}-{}",
        std::process::id(),
        now_ms()
    ));
    std::fs::create_dir_all(&destination).expect("create public acceptance destination");
    let provider = SafeSourceFetchProvider::from_system_roots().expect("system trust roots");
    let request = SourceFetchRequest {
        url,
        destination_dir: destination.to_string_lossy().into_owned(),
        max_bytes: 5 * 1024 * 1024,
        authorization_ref: "public-acceptance".to_owned(),
        purpose: SourceFetchPurpose::ImportForEditing,
        access_right_confirmed: true,
        use_right_confirmed: true,
        declarant: "public-acceptance".to_owned(),
        acquired_at_ms: Some(now_ms()),
    };
    let result = provider
        .fetch(&request, &CancelToken::new())
        .expect("authorized public direct-file fetch must succeed");
    assert!(!result.media_type.is_empty());
    assert!(result.byte_len > 0);
    assert!(PathBuf::from(&result.output_path).is_file());
    println!(
        "PUBLIC_SOURCE_RESULT media_type={} byte_len={} content_hash={} requested_url={} final_url={} redirects={}",
        result.media_type,
        result.byte_len,
        result.content_hash.as_str(),
        result.requested_url,
        result.final_url,
        result.redirect_count
    );
    let _ = std::fs::remove_dir_all(&destination);
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
