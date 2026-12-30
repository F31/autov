use autov_app::service::HostService;
use autov_contracts::api::{
    HostRequest, HostResponse, RegisterKnowledgePackRequest, RevokeKnowledgeEntryRequest,
    SearchKnowledgeRequest,
};
use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use autov_contracts::content::{
    ContentHash, KnowledgeApplicability, KnowledgeEntry, KnowledgeKind, KnowledgePack,
    KnowledgePackEntry, KnowledgeScope, KnowledgeStatus,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{KnowledgeEntryId, ProjectId, WorkspaceId};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::project::{CreateProjectRequest, VideoGoalSpec};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

struct UnusedRenderer;
impl Scene2DRenderer for UnusedRenderer {
    fn render_frames(
        &self,
        _spec: &RenderSpec,
        _output_dir: &Path,
        _cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "knowledge test does not execute render nodes",
        ))
    }
}

struct UnusedProbe;
impl MediaProbeProvider for UnusedProbe {
    fn probe(
        &self,
        _request: &MediaProbeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "knowledge test does not execute media probe nodes",
        ))
    }
}

struct UnusedComposer;
impl MediaComposeProvider for UnusedComposer {
    fn compose_frames(
        &self,
        _request: &MediaComposeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "knowledge test does not execute compose nodes",
        ))
    }
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn trusted_path() -> PathBuf {
    std::env::current_exe().expect("test executable path")
}

fn service(workspace: &TestDir) -> HostService {
    let providers = Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    });
    HostService::new(workspace.path.clone(), workspace_id(), 1, providers)
        .with_trusted_approver(Some(trusted_path()))
}

fn create_project(service: &HostService, project_id: &str, name: &str) {
    let response = service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(ProjectId::new(project_id).expect("project id")),
        name: name.to_owned(),
        goal: VideoGoalSpec::new(name),
        initial_composition: None,
        actor: "knowledge-test".to_owned(),
    })));
    match response {
        HostResponse::ProjectCreated(_) => {}
        other => panic!("unexpected project creation response: {other:?}"),
    }
}

fn entry(
    id: &str,
    title: &str,
    body: &str,
    locator: &str,
    tags: &[&str],
    keywords: &[&str],
) -> KnowledgePackEntry {
    KnowledgePackEntry {
        knowledge_id: KnowledgeEntryId::new(id).expect("knowledge id"),
        kind: KnowledgeKind::DomainFact,
        locator: locator.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        tags: tags.iter().map(|value| (*value).to_owned()).collect(),
        keywords: keywords.iter().map(|value| (*value).to_owned()).collect(),
        applicability: KnowledgeApplicability::default(),
        review_ref: Some("review-test".to_owned()),
        version: 1,
        trust_tier: autov_contracts::content::KnowledgeTrustTier::T2,
    }
}

fn pack(source_ref: &str, entries: Vec<KnowledgePackEntry>) -> KnowledgePack {
    KnowledgePack {
        source_ref: source_ref.to_owned(),
        rights_ref: "rights-local-1".to_owned(),
        entries,
    }
}

fn write_pack(
    directory: &TestDir,
    name: &str,
    pack: &KnowledgePack,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = directory.path.join(name);
    let bytes = serde_json::to_vec_pretty(pack)?;
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn register(
    service: &HostService,
    path: &Path,
    project_id: Option<ProjectId>,
) -> CoreResult<Vec<KnowledgeEntry>> {
    match service.handle_for_client(
        HostRequest::RegisterKnowledgePack(RegisterKnowledgePackRequest {
            source_path: path.to_string_lossy().into_owned(),
            project_id,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant: "knowledge-test".to_owned(),
        }),
        Some(&trusted_path()),
    ) {
        HostResponse::KnowledgeEntries(entries) => Ok(entries),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected knowledge registration response: {other:?}"),
    }
}

fn search(
    service: &HostService,
    project_id: Option<ProjectId>,
    query: &str,
    reference: Option<&str>,
) -> CoreResult<Vec<KnowledgeEntry>> {
    let response = service.handle(HostRequest::SearchKnowledge(SearchKnowledgeRequest {
        query: query.to_owned(),
        reference: reference.map(str::to_owned),
        project_id,
    }));
    match response {
        HostResponse::KnowledgeEntries(entries) => Ok(entries),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected knowledge search response: {other:?}"),
    }
}

fn get(
    service: &HostService,
    knowledge_id: &str,
    project_id: Option<ProjectId>,
) -> CoreResult<Option<KnowledgeEntry>> {
    let response = service.handle(HostRequest::GetKnowledgeEntry {
        knowledge_id: KnowledgeEntryId::new(knowledge_id).expect("knowledge id"),
        project_id,
    });
    match response {
        HostResponse::KnowledgeEntry(entry) => Ok(entry),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected knowledge get response: {other:?}"),
    }
}

fn revoke(
    service: &HostService,
    knowledge_id: &str,
    project_id: Option<ProjectId>,
) -> CoreResult<KnowledgeEntry> {
    match service.handle_for_client(
        HostRequest::RevokeKnowledgeEntry(RevokeKnowledgeEntryRequest {
            knowledge_id: KnowledgeEntryId::new(knowledge_id).expect("knowledge id"),
            project_id,
        }),
        Some(&trusted_path()),
    ) {
        HostResponse::KnowledgeEntry(Some(entry)) => Ok(entry),
        HostResponse::KnowledgeEntry(None) => {
            Err(CoreError::not_found("knowledge entry not found"))
        }
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected knowledge revocation response: {other:?}"),
    }
}

#[test]
fn workspace_knowledge_recalls_chinese_terms_with_provenance() {
    let directory = TestDir::new("knowledge-search").expect("test dir");
    let service = service(&directory);
    let pack = pack(
        "handbook-2026",
        vec![
            entry(
                "k_cache_001",
                "缓存命中与版本",
                "缓存键必须包含版本信息；版本变化后应重建。",
                "第3页 §缓存",
                &["cache"],
                &["缓存", "版本"],
            ),
            entry(
                "k_gpu_001",
                "GPU 显存预算",
                "低显存设备应降低并发。",
                "第5页 §显存",
                &["gpu"],
                &["显存"],
            ),
        ],
    );
    let path = write_pack(&directory, "knowledge.json", &pack).expect("write pack");
    let expected_hash =
        ContentHash::from_bytes(&std::fs::read(&path).expect("read knowledge pack"));

    let untrusted = service.handle(HostRequest::RegisterKnowledgePack(
        RegisterKnowledgePackRequest {
            source_path: path.to_string_lossy().into_owned(),
            project_id: None,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant: "knowledge-test".to_owned(),
        },
    ));
    assert!(matches!(
        untrusted,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));

    let entries = register(&service, &path, None).expect("register workspace pack");
    assert_eq!(entries.len(), 2);
    for entry in &entries {
        assert_eq!(entry.status, KnowledgeStatus::Reviewed);
        assert_eq!(entry.scope, KnowledgeScope::Workspace);
        assert!(entry.project_id.is_none());
        assert_eq!(entry.source_ref, "handbook-2026");
        assert_eq!(entry.rights_ref, "rights-local-1");
        assert_eq!(entry.source_hash, expected_hash);
        assert_eq!(entry.version, 1);
    }

    let cache_hits = search(&service, None, "缓存", None).expect("Chinese term search");
    assert_eq!(cache_hits.len(), 1);
    assert_eq!(cache_hits[0].knowledge_id.as_str(), "k_cache_001");
    assert_eq!(cache_hits[0].locator, "第3页 §缓存");
    assert_eq!(cache_hits[0].source_ref, "handbook-2026");
    assert_eq!(cache_hits[0].source_hash, expected_hash);
    assert_eq!(cache_hits[0].status, KnowledgeStatus::Reviewed);

    assert_eq!(
        search(&service, None, "cache", None)
            .expect("tag search")
            .len(),
        1
    );
    let memory_hits = search(&service, None, "显存", None).expect("keyword search");
    assert_eq!(memory_hits.len(), 1);
    assert_eq!(memory_hits[0].knowledge_id.as_str(), "k_gpu_001");

    let reference_hits =
        search(&service, None, "", Some("handbook-2026")).expect("source reference search");
    assert_eq!(reference_hits.len(), 2);
    let id_hits = search(&service, None, "", Some("k_cache_001")).expect("direct reference search");
    assert_eq!(id_hits.len(), 1);
    assert_eq!(id_hits[0].locator, "第3页 §缓存");

    let empty = search(&service, None, "不存在的术语", None).expect("missing term search");
    assert!(empty.is_empty());
    let invalid = search(&service, None, "", None).expect_err("search requires query or ref");
    assert_eq!(invalid.code, ErrorCode::ValidationFailed);

    assert!(matches!(
        service.handle(HostRequest::ListAssets),
        HostResponse::Assets(assets) if assets.is_empty()
    ));
}

#[test]
fn project_knowledge_is_isolated_and_revocation_requires_scope() {
    let directory = TestDir::new("knowledge-projects").expect("test dir");
    let service = service(&directory);
    create_project(&service, "project-a", "Project A");
    create_project(&service, "project-b", "Project B");
    let project_a = ProjectId::new("project-a").expect("project id");
    let project_b = ProjectId::new("project-b").expect("project id");

    let workspace_pack = pack(
        "workspace-handbook",
        vec![entry(
            "k_workspace",
            "共享缓存规则",
            "工作区缓存规则适用于所有项目。",
            "workspace §1",
            &["cache"],
            &["缓存"],
        )],
    );
    let a_pack = pack(
        "project-a-handbook",
        vec![entry(
            "k_project_a",
            "项目 A 缓存规则",
            "项目 A 的缓存策略。",
            "A §2",
            &["cache"],
            &["缓存"],
        )],
    );
    let b_pack = pack(
        "project-b-handbook",
        vec![entry(
            "k_project_b",
            "项目 B 缓存规则",
            "项目 B 的缓存策略。",
            "B §2",
            &["cache"],
            &["缓存"],
        )],
    );
    let workspace_path = write_pack(&directory, "workspace.json", &workspace_pack).expect("pack");
    let a_path = write_pack(&directory, "project-a.json", &a_pack).expect("pack");
    let b_path = write_pack(&directory, "project-b.json", &b_pack).expect("pack");
    register(&service, &workspace_path, None).expect("register workspace knowledge");
    register(&service, &a_path, Some(project_a.clone())).expect("register project A knowledge");
    register(&service, &b_path, Some(project_b.clone())).expect("register project B knowledge");

    let ids = |entries: Vec<KnowledgeEntry>| {
        entries
            .into_iter()
            .map(|entry| entry.knowledge_id.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let a_hits = ids(search(&service, Some(project_a.clone()), "缓存", None).expect("project A"));
    assert!(a_hits.contains(&"k_workspace".to_owned()));
    assert!(a_hits.contains(&"k_project_a".to_owned()));
    assert!(!a_hits.contains(&"k_project_b".to_owned()));

    let b_hits = ids(search(&service, Some(project_b.clone()), "缓存", None).expect("project B"));
    assert!(b_hits.contains(&"k_workspace".to_owned()));
    assert!(b_hits.contains(&"k_project_b".to_owned()));
    assert!(!b_hits.contains(&"k_project_a".to_owned()));

    let workspace_hits = ids(search(&service, None, "缓存", None).expect("workspace search"));
    assert_eq!(workspace_hits, vec!["k_workspace".to_owned()]);

    let cross_get = get(&service, "k_project_a", Some(project_b.clone()))
        .expect_err("cross-project get must be rejected");
    assert_eq!(cross_get.code, ErrorCode::AuthorizationRequired);
    assert_eq!(
        get(&service, "k_project_a", Some(project_a.clone()))
            .expect("same project get")
            .expect("entry")
            .knowledge_id
            .as_str(),
        "k_project_a"
    );

    let cross_revoke = revoke(&service, "k_project_a", Some(project_b.clone()))
        .expect_err("cross-project revoke must be rejected");
    assert_eq!(cross_revoke.code, ErrorCode::AuthorizationRequired);
    let untrusted_revoke = service.handle(HostRequest::RevokeKnowledgeEntry(
        RevokeKnowledgeEntryRequest {
            knowledge_id: KnowledgeEntryId::new("k_project_a").expect("knowledge id"),
            project_id: Some(project_a.clone()),
        },
    ));
    assert!(matches!(
        untrusted_revoke,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));

    let revoked = revoke(&service, "k_project_a", Some(project_a.clone())).expect("revoke");
    assert_eq!(revoked.status, KnowledgeStatus::Revoked);
    let a_after = ids(search(&service, Some(project_a.clone()), "缓存", None).expect("search"));
    assert!(!a_after.contains(&"k_project_a".to_owned()));
    assert_eq!(
        get(&service, "k_project_a", Some(project_a))
            .expect("revoked entry remains inspectable")
            .expect("entry")
            .status,
        KnowledgeStatus::Revoked
    );

    let workspace_scope_error = revoke(&service, "k_workspace", Some(project_b))
        .expect_err("workspace knowledge must be revoked at workspace scope");
    assert_eq!(workspace_scope_error.code, ErrorCode::AuthorizationRequired);
    assert_eq!(
        revoke(&service, "k_workspace", None)
            .expect("workspace revoke")
            .status,
        KnowledgeStatus::Revoked
    );
}

#[test]
fn knowledge_search_index_can_be_rebuilt() {
    let directory = TestDir::new("knowledge-index").expect("test dir");
    let service = service(&directory);
    let pack = pack(
        "handbook-2026",
        vec![entry(
            "k_cache_001",
            "缓存命中与版本",
            "缓存键必须包含版本信息。",
            "第3页 §缓存",
            &["cache"],
            &["缓存"],
        )],
    );
    let path = write_pack(&directory, "knowledge.json", &pack).expect("write pack");
    register(&service, &path, None).expect("register knowledge");
    assert_eq!(
        search(&service, None, "缓存", None)
            .expect("search before corruption")
            .len(),
        1
    );

    let connection = rusqlite::Connection::open(directory.database()).expect("open database");
    connection
        .execute(
            "UPDATE content_knowledge_entries SET search_text = 'broken'",
            [],
        )
        .expect("corrupt derived index");
    assert!(search(&service, None, "缓存", None)
        .expect("search with broken index")
        .is_empty());

    let rebuilt = match service.handle(HostRequest::RebuildKnowledgeIndex) {
        HostResponse::KnowledgeIndex(rebuilt) => rebuilt,
        other => panic!("unexpected index rebuild response: {other:?}"),
    };
    assert_eq!(rebuilt, 1);
    assert_eq!(
        search(&service, None, "缓存", None)
            .expect("search after rebuild")
            .len(),
        1
    );
}
