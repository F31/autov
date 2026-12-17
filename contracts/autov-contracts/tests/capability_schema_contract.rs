use autov_contracts::capability::CapabilityId;
use autov_contracts::capability_schema::capability_input_schema;
use serde_json::Value;

fn property<'a>(schema: &'a Value, name: &str) -> &'a Value {
    schema
        .get("properties")
        .and_then(|properties| properties.get(name))
        .unwrap_or_else(|| panic!("schema is missing property {name}"))
}

fn definitions(schema: &Value) -> &Value {
    schema
        .get("$defs")
        .or_else(|| schema.get("definitions"))
        .expect("schema must contain local definitions")
}

#[test]
fn every_current_capability_exports_its_input_schema() {
    let source_fetch =
        capability_input_schema(CapabilityId::SourceFetch).expect("source.fetch schema");
    assert_eq!(property(&source_fetch, "url")["type"], "string");
    assert_eq!(property(&source_fetch, "max_bytes")["type"], "integer");
    assert!(property(&source_fetch, "authorization_ref").is_object());

    let probe = capability_input_schema(CapabilityId::MediaProbe).expect("media.probe schema");
    assert!(property(&probe, "source").is_object());
    assert!(definitions(&probe).get("FileSource").is_some());

    let compose =
        capability_input_schema(CapabilityId::MediaCompose).expect("media.compose schema");
    assert_eq!(property(&compose, "frames_dir")["type"], "string");
    assert!(property(&compose, "fps").is_object());
    assert!(definitions(&compose).get("Fps").is_some());

    let import =
        capability_input_schema(CapabilityId::ContentImport).expect("content.import schema");
    assert!(property(&import, "source").is_object());
    let _ = property(&import, "dataset");
    assert!(definitions(&import).get("DatasetImportSpec").is_some());
    assert!(definitions(&import).get("FileSource").is_some());

    let render =
        capability_input_schema(CapabilityId::Scene2DRender).expect("scene2d.render schema");
    assert_eq!(property(&render, "schema_version")["type"], "integer");
    assert!(property(&render, "composition").is_object());
    assert!(property(&render, "timeline").is_object());
    assert!(property(&render, "fps").is_object());
    assert!(property(&render, "frame_range").is_object());
    assert_eq!(property(&render, "fonts")["type"], "array");
    let definitions = definitions(&render);
    assert!(definitions.get("Composition").is_some());
    assert!(definitions.get("Scene").is_some());
    assert!(definitions.get("Layer").is_some());
    assert!(definitions.get("ResolvedTimeline").is_some());
    assert!(definitions.get("ComponentInstance").is_some());
    assert!(definitions.get("ComponentSlotValue").is_some());
    assert_eq!(property(&render, "revision_id")["type"], "string");
    assert_eq!(
        definitions
            .get("ContentHash")
            .and_then(|schema| schema.get("type")),
        Some(&serde_json::json!("string"))
    );
}
