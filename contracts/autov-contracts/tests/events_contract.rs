use autov_contracts::events::{
    EventCursor, EventEnvelope, EVENT_SCHEMA_VERSION, MAX_EVENT_PAYLOAD_REF_LEN,
};

fn event() -> EventEnvelope {
    EventEnvelope {
        event_id: "event-1".to_owned(),
        event_type: "job.queued".to_owned(),
        schema_version: EVENT_SCHEMA_VERSION,
        aggregate_type: "job".to_owned(),
        aggregate_id: "job-1".to_owned(),
        aggregate_version: 1,
        occurred_at_ms: 1,
        actor: "test".to_owned(),
        run_context: None,
        causation_id: None,
        correlation_id: None,
        payload_ref: Some("artifact:content/abc".to_owned()),
    }
}

#[test]
fn event_envelopes_carry_references_not_inline_payloads() {
    let valid = event();
    valid.validate().expect("reference-only event");
    let json = serde_json::to_value(&valid).expect("serialize event");
    assert!(json.get("payload").is_none());
    assert!(json.get("media_bytes").is_none());

    let mut inline = valid.clone();
    inline.payload_ref = Some("data:image/png;base64,AAAA".to_owned());
    assert!(inline.validate().is_err());
    let mut oversized = valid;
    oversized.payload_ref = Some("x".repeat(MAX_EVENT_PAYLOAD_REF_LEN + 1));
    assert!(oversized.validate().is_err());
}

#[test]
fn event_cursors_require_bounded_ids_and_non_negative_timestamps() {
    let cursor = EventCursor {
        occurred_at_ms: 1,
        event_id: "event-1".to_owned(),
    };
    cursor.validate().expect("valid cursor");
    let invalid_id = EventCursor {
        occurred_at_ms: 1,
        event_id: " ".to_owned(),
    };
    assert!(invalid_id.validate().is_err());
    let negative = EventCursor {
        occurred_at_ms: -1,
        event_id: "event-1".to_owned(),
    };
    assert!(negative.validate().is_err());
}
