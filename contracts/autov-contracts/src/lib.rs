//! Base M0 contracts. This crate is pure: it must not depend on SQLite, the
//! host, renderers, FFmpeg or UI. The S0.5 contract freeze is tracked by
//! `build-base-v092` tasks 2.1-2.8.

pub mod api;
pub mod brand_pack;
pub mod canonical;
pub mod capability;
pub mod capability_schema;
pub mod checks;
pub mod component;
pub mod component_detach;
pub mod component_pack;
pub mod component_template;
pub mod composition;
pub mod composition_dsl;
pub mod content;
pub mod content_library;
pub mod delivery;
pub mod document_content;
pub mod draft;
pub mod editability;
pub mod editor;
pub mod error;
pub mod events;
pub mod export_binding;
pub mod ids;
pub mod illustration;
pub mod job;
pub mod observation;
pub mod overlay;
pub mod pack_document;
pub mod plan;
pub mod policy;
pub mod ports;
pub mod project;
pub mod project_backup;
pub mod project_cards;
pub mod proposal;
pub mod scenario_kit;
pub mod semantic;
pub mod semantic_source;
pub mod speech;
pub mod template_pack;
pub mod time;
pub mod time_model;
pub mod timeline;
pub mod worker;
