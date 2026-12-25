use autov_contracts::composition::Color;
use autov_contracts::error::CoreError;
use autov_contracts::project::CompositionCommand;
use autov_core::composition_dsl::parse_composition_dsl;
use serde_json::Value;

const VALID: &str = r#"{
  "schema_version": 1,
  "commands": [
    {"command":"set_canvas","width":640,"height":360,"background":{"r":8,"g":13,"b":28,"a":255}}
  ]
}"#;

fn extract_diagnostics(error: CoreError) -> Vec<Value> {
    error
        .details
        .expect("diagnostic details")
        .get("diagnostics")
        .and_then(Value::as_array)
        .expect("diagnostics array")
        .clone()
}

#[test]
fn dsl_parses_typed_commands_without_writing_or_extra_semantics() {
    let commands = parse_composition_dsl(VALID).expect("valid DSL");
    assert_eq!(
        commands,
        vec![CompositionCommand::SetCanvas {
            width: 640,
            height: 360,
            background: Color::opaque(8, 13, 28),
        }]
    );
}

#[test]
fn dsl_reports_json_pointer_for_partial_and_invalid_commands() {
    let source = r#"{
      "schema_version": 1,
      "commands": [
        {"command":"set_canvas","width":640,"height":360,"background":{"r":1,"g":2,"b":3,"a":255}},
        {"command":"set_canvas","width":640},
        {"command":"not_a_command"}
      ]
    }"#;
    let error = parse_composition_dsl(source).expect_err("invalid batch must be fully rejected");
    let diagnostics = extract_diagnostics(error);
    assert!(diagnostics.iter().any(|item| {
        item["pointer"] == "/commands/1/height" && item["code"] == "missing_field"
    }));
    assert!(diagnostics
        .iter()
        .any(|item| item["pointer"] == "/commands/2" && item["code"] == "invalid_command"));
}

#[test]
fn dsl_rejects_unresolved_cues_and_dataset_references_with_pointers() {
    let cue = r#"{
      "schema_version": 1,
      "commands": [{"command":"set_canvas","width":640,"height":360,"background":{"r":1,"g":2,"b":3,"a":255}}],
      "cues": [{"cue_id":"missing-cue","target_id":"title"}]
    }"#;
    let error = parse_composition_dsl(cue).expect_err("unresolved cue rejected");
    let diagnostics = extract_diagnostics(error);
    assert_eq!(diagnostics[0]["pointer"], "/cues/0");
    assert_eq!(diagnostics[0]["code"], "unresolved_cue");

    let dataset = r#"{
      "schema_version": 1,
      "commands": [{"command":"set_canvas","width":640,"height":360,"background":{"r":1,"g":2,"b":3,"a":255}}],
      "dataset_ref": "asset://not-resolved@1"
    }"#;
    let error = parse_composition_dsl(dataset).expect_err("unresolved dataset rejected");
    let diagnostics = extract_diagnostics(error);
    assert_eq!(diagnostics[0]["pointer"], "/dataset_ref");
    assert_eq!(diagnostics[0]["code"], "unresolved_data_reference");
}

#[test]
fn dsl_rejects_unknown_fields_and_unsupported_schema_without_execution() {
    let unknown = r#"{
      "schema_version": 1,
      "commands": [{"command":"set_canvas","width":640,"height":360,"background":{"r":1,"g":2,"b":3,"a":255}}],
      "script": "network or arbitrary code"
    }"#;
    let error = parse_composition_dsl(unknown).expect_err("unknown code field rejected");
    let diagnostics = extract_diagnostics(error);
    assert_eq!(diagnostics[0]["pointer"], "/script");
    assert_eq!(diagnostics[0]["code"], "unknown_field");

    let version = r#"{
      "schema_version": 99,
      "commands": [{"command":"set_canvas","width":640,"height":360,"background":{"r":1,"g":2,"b":3,"a":255}}]
    }"#;
    let error = parse_composition_dsl(version).expect_err("unsupported schema rejected");
    let diagnostics = extract_diagnostics(error);
    assert_eq!(diagnostics[0]["pointer"], "/schema_version");
    assert_eq!(diagnostics[0]["code"], "unsupported_schema_version");
}
