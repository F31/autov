//! Application and pure domain logic. Infrastructure is injected only through
//! ports defined by `autov-contracts`.

pub mod backup;
pub mod capability_disclosure;
pub mod capability_registry;
pub mod checks;
pub mod clock;
pub mod commands;
pub mod compiler;
pub mod component_detach;
pub mod component_expand;
pub mod component_packs;
pub mod composition_dsl;
pub mod content_library;
pub mod content_refs;
pub mod delivery;
pub mod draft;
pub mod editor;
pub mod events;
pub mod export_binding;
pub mod host_skills;
pub mod ids;
pub mod job;
pub mod knowledge;
pub mod pack_documents;
pub mod plan;
pub mod plan_observation;
pub mod plan_support;
pub mod policy;
pub mod project;
pub mod project_cards;
pub mod proposal;
pub mod render_cache;
pub mod retention;
pub mod semantic_targets;
pub mod timeline;
pub mod transaction;
