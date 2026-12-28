use autov_contracts::component_pack::ComponentPackLicense;
use autov_contracts::content::{
    Asset, AssetKind, AssetRef, ContentHash, RightsRecord, RightsStatus,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, KnowledgeEntryId, PackId};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::scenario_kit::{
    ComponentPackPin, RecipePackRef, ScenarioKitManifest, SkillPackRef, SCENARIO_KIT_SCHEMA_VERSION,
};
use autov_contracts::template_pack::TemplatePackPin;
use autov_core::pack_documents::{
    validate_scenario_kit_example_assets, validate_scenario_kit_references,
};
use autov_infra::SqliteUnitOfWork;
use std::collections::BTreeSet;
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

fn kit(example_hash: ContentHash) -> ScenarioKitManifest {
    ScenarioKitManifest {
        schema_version: SCENARIO_KIT_SCHEMA_VERSION,
        pack_id: PackId::new("pack-scenario-assets").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: None,
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        templates: vec![TemplatePackPin {
            pack_id: PackId::new("pack-template").expect("pack id"),
            version: "1.0.0".to_owned(),
            template_id: "title-card".to_owned(),
        }],
        components: vec![ComponentPackPin {
            pack_id: PackId::new("pack-component").expect("pack id"),
            version: "1.0.0".to_owned(),
            component_id: "card".to_owned(),
        }],
        knowledge_refs: Vec::new(),
        skills: vec![SkillPackRef {
            skill_id: "playbook-1".to_owned(),
            version: "1.0.0".to_owned(),
        }],
        recipes: vec![RecipePackRef {
            recipe_id: "recipe-1".to_owned(),
            version: "1.0.0".to_owned(),
        }],
        review_rule_refs: vec![KnowledgeEntryId::new("review-rule-1").expect("rule id")],
        examples: vec![AssetRef {
            asset_id: AssetId::new("asset-example-1").expect("asset id"),
            content_hash: example_hash,
        }],
    }
}

#[test]
fn scenario_kit_example_assets_must_exist_match_hash_and_have_granted_use(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("scenario-assets")?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let good_hash = ContentHash::from_bytes(b"example asset");
    let good = kit(good_hash.clone());
    let error = validate_scenario_kit_example_assets(&mut uow, &good)
        .expect_err("missing example asset must reject");
    assert_eq!(error.code, ErrorCode::NotFound);
    let asset = Asset {
        asset_id: AssetId::new("asset-example-1")?,
        content_hash: good_hash.clone(),
        media_type: "image/png".to_owned(),
        byte_len: 13,
        original_name: Some("example.png".to_owned()),
        rights: RightsRecord {
            status: RightsStatus::Declared,
            use_right: RightsStatus::Declared,
            ..RightsRecord::default()
        },
        created_at_ms: 1_000,
        kind: AssetKind::SourceAsset,
    };
    uow.transaction(&mut |repositories| repositories.content().insert_asset(&asset))?;
    validate_scenario_kit_example_assets(&mut uow, &good).expect("valid example asset");
    let wrong_hash = kit(ContentHash::from_bytes(b"different example"));
    assert_eq!(
        validate_scenario_kit_example_assets(&mut uow, &wrong_hash)
            .expect_err("hash mismatch rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    Ok(())
}

#[test]
fn scenario_kit_references_must_exist_before_a_kit_is_ready(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("scenario-references")?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let kit = kit(ContentHash::from_bytes(b"example asset"));
    let error = validate_scenario_kit_references(&mut uow, &kit)
        .expect_err("unregistered template/component/skill/knowledge refs must reject");
    assert_eq!(error.code, ErrorCode::NotFound);
    Ok(())
}
