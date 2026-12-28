use autov_contracts::component_pack::ComponentPackLicense;
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{AssetId, KnowledgeEntryId, PackId};
use autov_contracts::scenario_kit::{
    ComponentPackPin, RecipePackRef, ScenarioKitManifest, SkillPackRef, SCENARIO_KIT_SCHEMA_VERSION,
};
use autov_contracts::template_pack::TemplatePackPin;
use std::collections::BTreeSet;

fn ready_kit() -> ScenarioKitManifest {
    ScenarioKitManifest {
        schema_version: SCENARIO_KIT_SCHEMA_VERSION,
        pack_id: PackId::new("pack-scenario-ready").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: Some("reviewed scenario kit example".to_owned()),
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
        knowledge_refs: vec![KnowledgeEntryId::new("kb-1").expect("knowledge id")],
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
            content_hash: ContentHash::from_bytes(b"legal example asset"),
        }],
    }
}

#[test]
fn scenario_kit_readiness_requires_reviewed_recipe_skill_rules_examples_and_components() {
    let kit = ready_kit();
    kit.validate().expect("existing manifest contract");
    kit.validate_readiness().expect("ready kit");
    for mutate in [
        |kit: &mut ScenarioKitManifest| kit.components.clear(),
        |kit: &mut ScenarioKitManifest| kit.recipes.clear(),
        |kit: &mut ScenarioKitManifest| kit.skills.clear(),
        |kit: &mut ScenarioKitManifest| kit.review_rule_refs.clear(),
        |kit: &mut ScenarioKitManifest| kit.examples.clear(),
    ] {
        let mut candidate = kit.clone();
        mutate(&mut candidate);
        assert_eq!(
            candidate
                .validate_readiness()
                .expect_err("incomplete kit not ready")
                .code,
            ErrorCode::ValidationFailed
        );
    }
}
