//! Pure unit coverage for hashing, URL parsing/redaction, content sniffing,
//! IP classification, destination policy and rights defaults.

mod support;

use autov_glink_security::content::{self, ContentRejection, Detected, MediaKind};
use autov_glink_security::policy::{classify_ip, DestinationError, DestinationPolicy, IpClass};
use autov_glink_security::sha256::{self, Sha256};
use autov_glink_security::store::{ImportAuthorization, RightStatus, RightsRecord};
use autov_glink_security::url::{Host, LinkUrl, Scheme, UrlError};
use std::net::IpAddr;

#[test]
fn sha256_known_vectors_and_streaming_match() {
    assert_eq!(
        sha256::hex(&sha256::digest(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256::hex(&sha256::digest(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256::hex(&sha256::digest(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );

    let mut million = Sha256::new();
    let block = vec![b'a'; 1000];
    for _ in 0..1000 {
        million.update(&block);
    }
    assert_eq!(
        sha256::hex(&million.finalize()),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );

    let sample = support::fixture("samples/pixel.png");
    let one_shot = sha256::digest(&sample);
    let mut incremental = Sha256::new();
    for chunk in sample.chunks(7) {
        incremental.update(chunk);
    }
    assert_eq!(incremental.finalize(), one_shot);
    assert_eq!(
        sha256::hex(&one_shot),
        "c414cd0e204de974f73753c7e28d7638e7b3691bb8b1a2bab6b25bb7fed7ce77"
    );
}

#[test]
fn url_parsing_normalizes_host_and_redacts_query() {
    let url = LinkUrl::parse(
        "HTTP://Files.Test:80/files/a.png?X-Amz-Signature=SECRET_TOKEN#section",
        2048,
    )
    .expect("valid URL");
    assert_eq!(url.scheme(), Scheme::Http);
    assert_eq!(url.host(), &Host::Domain("files.test".to_string()));
    assert_eq!(url.port(), 80);
    assert_eq!(url.path(), "/files/a.png");
    assert_eq!(url.authority_header(), "files.test");
    assert_eq!(
        url.request_target(),
        "/files/a.png?X-Amz-Signature=SECRET_TOKEN"
    );
    let redacted = url.redacted().to_string();
    assert_eq!(redacted, "http://files.test/files/a.png?<redacted>");
    assert!(!redacted.contains("SECRET_TOKEN"));
    assert!(!redacted.contains("X-Amz-Signature"));
    assert!(!format!("{url:?}").contains("SECRET_TOKEN"));
    assert!(!format!("{url}").contains("SECRET_TOKEN"));
    assert!(!url.secret_fingerprint().contains("SECRET_TOKEN"));
    assert_eq!(url.secret_fingerprint().len(), 64);

    let same = LinkUrl::parse(
        "http://files.test/files/a.png?X-Amz-Signature=SECRET_TOKEN",
        2048,
    )
    .expect("valid URL");
    assert_eq!(url.secret_fingerprint(), same.secret_fingerprint());
    let different = LinkUrl::parse("http://files.test/files/a.png?X-Amz-Signature=OTHER", 2048)
        .expect("valid URL");
    assert_ne!(url.secret_fingerprint(), different.secret_fingerprint());
}

#[test]
fn url_parsing_handles_ports_ip_literals_and_https() {
    let https = LinkUrl::parse("https://cdn.test/a.bin?q=1", 2048).expect("valid URL");
    assert_eq!(https.scheme(), Scheme::Https);
    assert_eq!(https.port(), 443);
    assert_eq!(https.authority_header(), "cdn.test");
    assert_eq!(
        https.redacted().to_string(),
        "https://cdn.test/a.bin?<redacted>"
    );

    let explicit = LinkUrl::parse("http://files.test:8080/x", 2048).expect("valid URL");
    assert_eq!(explicit.port(), 8080);
    assert_eq!(explicit.authority_header(), "files.test:8080");

    let ipv6 = LinkUrl::parse("http://[::1]:8080/x", 2048).expect("valid URL");
    assert_eq!(
        ipv6.host(),
        &Host::Ipv6("::1".parse().expect("loopback v6"))
    );
    assert_eq!(ipv6.authority_header(), "[::1]:8080");
    assert_eq!(ipv6.request_target(), "/x");

    let ipv4 = LinkUrl::parse("http://127.0.0.1/x", 2048).expect("literal IPv4 is parsed");
    assert_eq!(
        ipv4.host(),
        &Host::Ipv4("127.0.0.1".parse().expect("loopback v4"))
    );

    let no_path = LinkUrl::parse("http://files.test", 2048).expect("valid URL");
    assert_eq!(no_path.path(), "/");
    assert_eq!(no_path.request_target(), "/");

    let fragment_only = LinkUrl::parse("http://files.test/x#frag", 2048).expect("valid URL");
    assert_eq!(fragment_only.request_target(), "/x");
}

#[test]
fn url_parsing_rejects_ambiguous_or_dangerous_inputs() {
    let cases: &[(&str, UrlError)] = &[
        ("", UrlError::Empty),
        ("   ", UrlError::InvalidCharacter),
        ("http://files.test/a b", UrlError::InvalidCharacter),
        ("http://files.test/\u{00e9}", UrlError::NonAscii),
        ("http:\\\\files.test\\x", UrlError::Backslash),
        ("file:///etc/passwd", UrlError::UnsupportedScheme),
        ("ftp://files.test/x", UrlError::UnsupportedScheme),
        ("ws://files.test/x", UrlError::UnsupportedScheme),
        ("gopher://files.test/x", UrlError::UnsupportedScheme),
        ("javascript:alert(1)", UrlError::MissingScheme),
        ("data:text/plain,hello", UrlError::MissingScheme),
        ("http://user:pass@files.test/x", UrlError::UserInfo),
        ("http://@files.test/x", UrlError::UserInfo),
        ("http://files.test@evil.test/x", UrlError::UserInfo),
        ("http:///x", UrlError::MissingHost),
        ("http://localhost/x", UrlError::InvalidHost),
        ("http://metadata/x", UrlError::InvalidHost),
        ("http://127.1/x", UrlError::InvalidHost),
        ("http://2130706433/x", UrlError::InvalidHost),
        ("http://files.test./x", UrlError::InvalidHost),
        ("http://.files.test/x", UrlError::InvalidHost),
        ("http://files..test/x", UrlError::InvalidHost),
        ("http://-files.test/x", UrlError::InvalidHost),
        ("http://files-.test/x", UrlError::InvalidHost),
        ("http://files.test:0/x", UrlError::InvalidPort),
        ("http://files.test:65536/x", UrlError::InvalidPort),
        ("http://files.test:abc/x", UrlError::InvalidPort),
        ("http://files.test:/x", UrlError::InvalidPort),
        ("http://[::1/x", UrlError::InvalidHost),
        ("http://::1/x", UrlError::InvalidHost),
    ];
    for (input, expected) in cases {
        assert_eq!(
            LinkUrl::parse(input, 2048).err(),
            Some(*expected),
            "input {input:?}"
        );
    }

    let too_long = format!("http://files.test/{}", "a".repeat(2048));
    assert_eq!(
        LinkUrl::parse(&too_long, 2048).err(),
        Some(UrlError::TooLong)
    );
    // Non-ASCII triggers before length.
    let non_ascii = format!("http://files.test/{}", "\u{4e2d}".repeat(3000));
    assert_eq!(
        LinkUrl::parse(&non_ascii, 2048).err(),
        Some(UrlError::NonAscii)
    );
}

#[test]
fn origins_and_redirect_resolution_preserve_security_rules() {
    let base =
        LinkUrl::parse("http://files.test:8080/a/b/start?token=SECRET", 2048).expect("valid URL");
    let default_port = LinkUrl::parse("http://files.test/a", 2048).expect("valid URL");
    let explicit_port = LinkUrl::parse("http://files.test:80/a", 2048).expect("valid URL");
    assert_eq!(default_port.origin(), explicit_port.origin());
    assert_eq!(
        default_port.secret_fingerprint(),
        explicit_port.secret_fingerprint()
    );
    assert_ne!(base.origin(), default_port.origin());
    assert_eq!(default_port.origin().to_string(), "http://files.test");
    assert_eq!(base.origin().to_string(), "http://files.test:8080");

    let absolute = base
        .resolve_redirect("https://cdn.test/x.png", 2048)
        .expect("absolute redirect");
    assert_eq!(absolute.origin().to_string(), "https://cdn.test");
    assert_eq!(absolute.path(), "/x.png");

    let scheme_relative = base
        .resolve_redirect("//cdn.test/y.png", 2048)
        .expect("scheme-relative redirect");
    assert_eq!(scheme_relative.origin().to_string(), "http://cdn.test");
    assert_eq!(scheme_relative.path(), "/y.png");

    let relative = base
        .resolve_redirect("next.png", 2048)
        .expect("relative redirect");
    assert_eq!(relative.origin(), base.origin());
    assert_eq!(relative.path(), "/a/b/next.png");
    assert_eq!(relative.request_target(), "/a/b/next.png");

    let absolute_path = base
        .resolve_redirect("/root.png?q=1", 2048)
        .expect("absolute path redirect");
    assert_eq!(absolute_path.path(), "/root.png");
    assert_eq!(absolute_path.request_target(), "/root.png?q=1");

    let query_only = base
        .resolve_redirect("?other=2", 2048)
        .expect("query-only redirect");
    assert_eq!(query_only.path(), "/a/b/start");
    assert_eq!(query_only.request_target(), "/a/b/start?other=2");

    let fragment_only = base
        .resolve_redirect("#section", 2048)
        .expect("fragment-only redirect");
    assert_eq!(fragment_only.request_target(), base.request_target());

    let dot_segments = base
        .resolve_redirect("/a/b/../c/./d.png", 2048)
        .expect("dot segments");
    assert_eq!(dot_segments.path(), "/a/c/d.png");

    assert_eq!(
        base.resolve_redirect("ftp://evil.test/x", 2048).err(),
        Some(UrlError::UnsupportedScheme)
    );
    assert_eq!(
        base.resolve_redirect("http://user@evil.test/x", 2048).err(),
        Some(UrlError::UserInfo)
    );
    assert_eq!(
        base.resolve_redirect("\\\\evil.test\\x", 2048).err(),
        Some(UrlError::Backslash)
    );
    assert_eq!(
        base.resolve_redirect(&format!("/{}", "a".repeat(2048)), 2048)
            .err(),
        Some(UrlError::TooLong)
    );
}

#[test]
fn fixture_samples_sniff_and_validate_as_registered() {
    let cases: &[(&str, &str, Detected, Result<MediaKind, ContentRejection>)] = &[
        (
            "samples/pixel.png",
            "image/png",
            Detected::Media(MediaKind::Png),
            Ok(MediaKind::Png),
        ),
        (
            "samples/photo.jpg",
            "image/jpeg",
            Detected::Media(MediaKind::Jpeg),
            Ok(MediaKind::Jpeg),
        ),
        (
            "samples/clip.mp4",
            "video/mp4",
            Detected::Media(MediaKind::Mp4),
            Ok(MediaKind::Mp4),
        ),
        (
            "samples/tone.wav",
            "audio/wav",
            Detected::Media(MediaKind::Wav),
            Ok(MediaKind::Wav),
        ),
        (
            "samples/tone.mp3",
            "audio/mpeg",
            Detected::Media(MediaKind::Mp3),
            Ok(MediaKind::Mp3),
        ),
        (
            "samples/subs.vtt",
            "text/vtt",
            Detected::Media(MediaKind::Vtt),
            Ok(MediaKind::Vtt),
        ),
        (
            "samples/subs.srt",
            "application/x-subrip",
            Detected::Media(MediaKind::Srt),
            Ok(MediaKind::Srt),
        ),
        (
            "samples/login.html",
            "text/html",
            Detected::Html,
            Err(ContentRejection::UnsupportedSource),
        ),
        (
            "samples/playlist.m3u8",
            "application/vnd.apple.mpegurl",
            Detected::Hls,
            Err(ContentRejection::UnsupportedSource),
        ),
        (
            "samples/archive.zip",
            "application/zip",
            Detected::Unknown,
            Err(ContentRejection::UnsupportedContentType),
        ),
        (
            "samples/unknown.bin",
            "application/octet-stream",
            Detected::Unknown,
            Err(ContentRejection::UnsupportedContentType),
        ),
    ];
    for (file, declared, detected, expected) in cases {
        let bytes = support::fixture(file);
        assert_eq!(content::sniff(&bytes), *detected, "sniff {file}");
        assert_eq!(
            content::validate_declared(Some(declared), *detected),
            *expected,
            "validate {file}"
        );
    }
}

#[test]
fn content_validation_rejects_spoofed_and_missing_types() {
    let png = support::fixture("samples/pixel.png");
    let detected = content::sniff(&png);
    assert_eq!(
        content::validate_declared(Some("image/png; charset=binary"), detected),
        Ok(MediaKind::Png)
    );
    assert_eq!(
        content::validate_declared(Some("application/octet-stream"), detected),
        Ok(MediaKind::Png)
    );
    assert_eq!(
        content::validate_declared(Some("image/jpeg"), detected),
        Err(ContentRejection::ContentTypeMismatch)
    );
    assert_eq!(
        content::validate_declared(Some("image/gif"), detected),
        Err(ContentRejection::UnsupportedContentType)
    );
    assert_eq!(
        content::validate_declared(None, detected),
        Err(ContentRejection::MissingContentType)
    );
    assert_eq!(
        content::normalize_media_type(" Image/PNG ; charset=x"),
        "image/png"
    );

    let html = content::sniff(b"<!doctype html><html><body>login</body></html>");
    assert_eq!(html, Detected::Html);
    // A login page served with an image content type is still rejected.
    assert_eq!(
        content::validate_declared(Some("image/png"), html),
        Err(ContentRejection::UnsupportedSource)
    );
    assert_eq!(
        content::validate_declared(Some("text/html"), Detected::Media(MediaKind::Png)),
        Err(ContentRejection::UnsupportedSource)
    );
    assert_eq!(
        content::sniff(b"#EXTM3U\n#EXT-X-TARGETDURATION:10\n"),
        Detected::Hls
    );
    assert_eq!(
        content::validate_declared(Some("application/vnd.apple.mpegurl"), Detected::Hls),
        Err(ContentRejection::UnsupportedSource)
    );
    assert_eq!(
        content::sniff(&[0xff, 0xfb, 0x90, 0x00]),
        Detected::Media(MediaKind::Mp3)
    );
    assert_eq!(content::sniff(b"\x00\x01\x02"), Detected::Unknown);
}

#[test]
fn ip_classification_covers_ssrf_ranges() {
    let cases: &[(&str, IpClass)] = &[
        ("8.8.8.8", IpClass::Public),
        ("93.184.216.34", IpClass::Public),
        ("2606:4700:4700::1111", IpClass::Public),
        ("127.0.0.1", IpClass::Loopback),
        ("127.255.255.254", IpClass::Loopback),
        ("::1", IpClass::Loopback),
        ("10.0.0.1", IpClass::Private),
        ("172.16.0.1", IpClass::Private),
        ("172.31.255.255", IpClass::Private),
        ("192.168.1.1", IpClass::Private),
        ("fc00::1", IpClass::Private),
        ("fd12:3456::1", IpClass::Private),
        ("fec0::1", IpClass::Private),
        ("169.254.1.1", IpClass::LinkLocal),
        ("fe80::1", IpClass::LinkLocal),
        ("169.254.169.254", IpClass::Metadata),
        ("169.254.170.2", IpClass::Metadata),
        ("100.64.0.1", IpClass::Cgnat),
        ("100.127.255.254", IpClass::Cgnat),
        ("192.0.2.1", IpClass::Documentation),
        ("198.51.100.1", IpClass::Documentation),
        ("203.0.113.1", IpClass::Documentation),
        ("2001:db8::1", IpClass::Documentation),
        ("198.18.0.1", IpClass::Benchmarking),
        ("198.19.255.255", IpClass::Benchmarking),
        ("2001:2::1", IpClass::Benchmarking),
        ("224.0.0.1", IpClass::Multicast),
        ("ff02::1", IpClass::Multicast),
        ("255.255.255.255", IpClass::Broadcast),
        ("0.0.0.0", IpClass::Unspecified),
        ("::", IpClass::Unspecified),
        ("192.0.0.1", IpClass::Reserved),
        ("192.88.99.1", IpClass::Reserved),
        ("240.0.0.1", IpClass::Reserved),
        ("100::1", IpClass::Reserved),
        ("2001:10::1", IpClass::Reserved),
        ("2001:20::1", IpClass::Reserved),
        ("::ffff:127.0.0.1", IpClass::Loopback),
        ("::ffff:10.0.0.1", IpClass::Private),
        ("::ffff:169.254.169.254", IpClass::Metadata),
        ("::ffff:8.8.8.8", IpClass::Public),
        ("2002:7f00:1::1", IpClass::NonGlobalTransition),
        ("64:ff9b::7f00:1", IpClass::NonGlobalTransition),
        ("2001::1", IpClass::NonGlobalTransition),
        ("fd00:ec2::254", IpClass::Private),
    ];
    for (text, expected) in cases {
        let ip: IpAddr = text.parse().expect("test IP address");
        assert_eq!(classify_ip(ip), *expected, "classification of {text}");
    }
}

#[test]
fn destination_policy_is_public_only_by_default_and_loopback_only_for_fixture_hosts() {
    let loopback: IpAddr = "127.0.0.1".parse().expect("loopback");
    let private: IpAddr = "10.1.2.3".parse().expect("private");
    let metadata: IpAddr = "169.254.169.254".parse().expect("metadata");
    let public: IpAddr = "93.184.216.34".parse().expect("public");
    let mapped_loopback: IpAddr = "::ffff:127.0.0.1".parse().expect("mapped loopback");
    let host = Host::Domain("files.test".to_string());
    let other = Host::Domain("other.test".to_string());
    let literal_loopback = Host::Ipv4("127.0.0.1".parse().expect("loopback v4"));

    let production = DestinationPolicy::PublicOnly;
    assert_eq!(
        production.check_resolved(&host, &[loopback]),
        Err(DestinationError::AddressRejected {
            ip: loopback,
            class: IpClass::Loopback,
        })
    );
    assert_eq!(
        production.check_resolved(&host, &[private]),
        Err(DestinationError::AddressRejected {
            ip: private,
            class: IpClass::Private,
        })
    );
    assert_eq!(
        production.check_resolved(&host, &[metadata]),
        Err(DestinationError::AddressRejected {
            ip: metadata,
            class: IpClass::Metadata,
        })
    );
    let validated = production
        .check_resolved(&host, &[public])
        .expect("public address allowed");
    assert_eq!(validated.ip, public);
    assert_eq!(validated.class, IpClass::Public);
    assert_eq!(
        production.check_resolved(&host, &[]),
        Err(DestinationError::NoAddresses)
    );

    let fixture = DestinationPolicy::fixture_loopback(&["files.test"]);
    assert_eq!(
        fixture
            .check_resolved(&host, &[loopback])
            .expect("fixture host loopback allowed")
            .ip,
        loopback
    );
    assert!(matches!(
        fixture.check_resolved(&other, &[loopback]),
        Err(DestinationError::AddressRejected {
            class: IpClass::Loopback,
            ..
        })
    ));
    assert!(matches!(
        fixture.check_resolved(&host, &[private]),
        Err(DestinationError::AddressRejected {
            class: IpClass::Private,
            ..
        })
    ));
    assert!(matches!(
        fixture.check_resolved(&host, &[metadata]),
        Err(DestinationError::AddressRejected {
            class: IpClass::Metadata,
            ..
        })
    ));
    assert!(matches!(
        fixture.check_resolved(&host, &[mapped_loopback]),
        Err(DestinationError::AddressRejected {
            class: IpClass::Loopback,
            ..
        })
    ));
    assert!(matches!(
        fixture.check_resolved(&literal_loopback, &[loopback]),
        Err(DestinationError::AddressRejected {
            class: IpClass::Loopback,
            ..
        })
    ));
    // Any disallowed record rejects the whole destination.
    assert!(matches!(
        fixture.check_resolved(&host, &[loopback, private]),
        Err(DestinationError::AddressRejected {
            class: IpClass::Private,
            ..
        })
    ));
    let mixed = fixture
        .check_resolved(&host, &[public, loopback])
        .expect("public and fixture loopback are both allowed");
    assert_eq!(mixed.ip, public);
}

#[test]
fn rights_preserve_unknown_commercial_distribution_and_attribution() {
    let url = LinkUrl::parse("http://files.test/pixel.png?token=SECRET", 2048).expect("valid URL");
    let authorization = ImportAuthorization {
        purpose: autov_glink_security::store::DownloadPurpose::ImportForEditing,
        declarant: "tester".to_string(),
        acquired_at: "2026-12-15T00:00:00Z".to_string(),
        confirmed_access_right: true,
        confirmed_use_right: true,
    };
    let rights =
        RightsRecord::from_authorization(&authorization, url.redacted(), url.secret_fingerprint());
    assert_eq!(rights.access, RightStatus::DeclaredByUser);
    assert_eq!(rights.use_right, RightStatus::DeclaredByUser);
    assert_eq!(rights.commercial, RightStatus::Unknown);
    assert_eq!(rights.distribution, RightStatus::Unknown);
    assert_eq!(rights.attribution, RightStatus::Unknown);
    assert_eq!(
        rights.source.to_string(),
        "http://files.test/pixel.png?<redacted>"
    );
    assert!(!rights.source.to_string().contains("SECRET"));

    let unconfirmed = ImportAuthorization {
        confirmed_access_right: false,
        confirmed_use_right: false,
        ..authorization
    };
    let rights =
        RightsRecord::from_authorization(&unconfirmed, url.redacted(), url.secret_fingerprint());
    assert_eq!(rights.access, RightStatus::Unknown);
    assert_eq!(rights.use_right, RightStatus::Unknown);
}
