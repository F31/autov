use autov_contracts::component_pack::{
    ComponentDefinition, ComponentPackLicense, ComponentPackManifest, RegisteredComponentPack,
    COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentLayerContent, ComponentLayerTemplate, ComponentRectTemplate, ComponentTemplate,
    TemplateNumber,
};
use autov_contracts::composition::Color;
use autov_contracts::content::{
    Asset, AssetKind, AssetRef, ContentHash, KnowledgeApplicability, KnowledgeEntry, KnowledgeKind,
    KnowledgeScope, KnowledgeStatus, KnowledgeTrustTier, RightsRecord, RightsStatus,
};
use autov_contracts::editability::{ComponentEditability, EditabilityLevel};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, KnowledgeEntryId, PackId};
use autov_contracts::pack_document::{PackDocumentKind, RegisteredPackDocument};
use autov_contracts::pack_lifecycle::{CapabilityPackSupplyChain, HostSkillInstallRecord};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::recipe::{RecipeManifest, RECIPE_SCHEMA_VERSION};
use autov_contracts::scenario_kit::{
    ComponentPackPin, RecipePackRef, ScenarioKitManifest, SkillPackRef, SCENARIO_KIT_SCHEMA_VERSION,
};
use autov_contracts::template_pack::TemplatePackPin;
use autov_core::pack_documents::{
    register_ready_scenario_kit, validate_scenario_kit_example_assets,
    validate_scenario_kit_references,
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

#[test]
fn scenario_kit_recipe_references_must_exist_before_a_kit_is_ready(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("scenario-recipe-refs")?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let mut ready = kit(ContentHash::from_bytes(b"example asset"));
    ready.templates.clear();
    ready.knowledge_refs.clear();
    ready.components = vec![ComponentPackPin {
        pack_id: PackId::new("pack-component")?,
        version: "1.0.0".to_owned(),
        component_id: "card".to_owned(),
    }];
    ready.skills = vec![SkillPackRef {
        skill_id: "playbook-1".to_owned(),
        version: "1.0.0".to_owned(),
    }];
    ready.recipes = vec![RecipePackRef {
        recipe_id: "recipe-1".to_owned(),
        version: "1.0.0".to_owned(),
    }];
    ready.review_rule_refs = vec![KnowledgeEntryId::new("review-rule-1")?];
    ready.examples = vec![AssetRef {
        asset_id: AssetId::new("asset-example-1")?,
        content_hash: ContentHash::from_bytes(b"example asset"),
    }];

    let pack_manifest = ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack-component")?,
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: None,
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec!["background".to_owned()],
            semantics: Vec::new(),
            slots: Vec::new(),
            template: ComponentTemplate {
                layers: vec![ComponentLayerTemplate {
                    subobject_id: "background".to_owned(),
                    parent: None,
                    transform: Default::default(),
                    opacity: TemplateNumber::Literal { value: 1.0 },
                    content: ComponentLayerContent::Rect(ComponentRectTemplate {
                        width: TemplateNumber::Literal { value: 16.0 },
                        height: TemplateNumber::Literal { value: 9.0 },
                        color: Color::opaque(0, 0, 0),
                        corner_radius: 0.0,
                    }),
                }],
                animations: Vec::new(),
                dataset: None,
            },
            illustration: None,
            styles: Vec::new(),
            animation_intents: Vec::new(),
            required_features: BTreeSet::from(["2d".to_owned()]),
            editability: Some(ComponentEditability {
                levels: BTreeSet::from([EditabilityLevel::E2]),
                operations: BTreeSet::new(),
            }),
        }],
    };
    let pack = RegisteredComponentPack::new(pack_manifest, "review:pack-component@1", 1_000)?;
    let skill = HostSkillInstallRecord::install(
        "playbook-1".to_owned(),
        "1.0.0".to_owned(),
        ContentHash::from_bytes(b"skill"),
        CapabilityPackSupplyChain {
            license_identifier: "Apache-2.0".to_owned(),
            license_notice: None,
            sbom_hash: ContentHash::from_bytes(b"sbom"),
        },
        1_000,
    )?;
    let rule = KnowledgeEntry {
        knowledge_id: KnowledgeEntryId::new("review-rule-1")?,
        kind: KnowledgeKind::DomainFact,
        scope: KnowledgeScope::Workspace,
        project_id: None,
        source_ref: "scenario-kit-test://review-rule".to_owned(),
        source_hash: ContentHash::from_bytes(b"review rule"),
        locator: "section-1".to_owned(),
        version: 1,
        status: KnowledgeStatus::Reviewed,
        trust_tier: KnowledgeTrustTier::T2,
        applicability: KnowledgeApplicability::default(),
        rights_ref: "rights:scenario-kit-test".to_owned(),
        review_ref: Some("review:scenario-kit-test".to_owned()),
        title: "Scenario kit review rule".to_owned(),
        body: "Check the scenario kit references.".to_owned(),
        tags: Vec::new(),
        keywords: Vec::new(),
        created_at_ms: 1_000,
        updated_at_ms: 1_000,
    };
    uow.transaction(&mut |repositories| {
        repositories.content().insert_component_pack(&pack)?;
        repositories.content().insert_host_skill(&skill)?;
        repositories.content().insert_knowledge_entry(&rule)?;
        Ok(())
    })?;

    let error = validate_scenario_kit_references(&mut uow, &ready)
        .expect_err("a scenario kit recipe that is not registered must be rejected");
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(
        error.message.contains("recipe-1@1.0.0"),
        "unexpected recipe error: {}",
        error.message
    );

    let recipe = RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe-1".to_owned(),
        version: "1.0.0".to_owned(),
        title: "Scenario kit recipe".to_owned(),
        summary: "Reviewed recipe referenced by a scenario kit.".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: Vec::new(),
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: Vec::new(),
        scenes: Vec::new(),
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let document = RegisteredPackDocument::new_recipe(&recipe, "review:recipe@1", 1_000)?;
    assert_eq!(document.kind, PackDocumentKind::Recipe);
    uow.transaction(&mut |repositories| repositories.content().insert_pack_document(&document))?;
    validate_scenario_kit_references(&mut uow, &ready)
        .expect("registered recipe must satisfy scenario kit reference validation");
    let error = register_ready_scenario_kit(&mut uow, &ready, "review:scenario-kit-ready@1", 1_000)
        .expect_err("ready kit registration must reject a missing example asset");
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(
        error.message.contains("asset-example-1"),
        "unexpected example asset error: {}",
        error.message
    );
    let asset = Asset {
        asset_id: AssetId::new("asset-example-1")?,
        content_hash: ContentHash::from_bytes(b"example asset"),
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
    let registered =
        register_ready_scenario_kit(&mut uow, &ready, "review:scenario-kit-ready@1", 1_000)
            .expect("complete scenario kit must register through the ready path");
    assert_eq!(registered.kind, PackDocumentKind::ScenarioKit);
    assert_eq!(registered.pack_id, ready.pack_id);
    assert_eq!(registered.version, ready.version);

    let mut wrong_version = ready;
    wrong_version.recipes[0].version = "2.0.0".to_owned();
    let error = validate_scenario_kit_references(&mut uow, &wrong_version)
        .expect_err("a missing recipe version must still reject");
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(
        error.message.contains("recipe-1@2.0.0"),
        "unexpected recipe version error: {}",
        error.message
    );
    Ok(())
}
