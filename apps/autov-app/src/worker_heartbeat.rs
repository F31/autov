//! Host-side registry of Worker liveness heartbeats. Entry presence makes a
//! lease subject to Worker-freshness filtering; absence preserves the old
//! Host-only heartbeat path for non-Worker providers and legacy tests.

use autov_contracts::ports::AttemptContext;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Default)]
pub struct WorkerHeartbeatRegistry {
    entries: Mutex<HashMap<AttemptContext, HeartbeatEntry>>,
}

#[derive(Debug, Clone, Copy)]
struct HeartbeatEntry {
    last_seen: Instant,
    count: u64,
}

impl WorkerHeartbeatRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(self: &Arc<Self>, context: &AttemptContext) -> WorkerHeartbeatGuard {
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(
                context.clone(),
                HeartbeatEntry {
                    last_seen: Instant::now(),
                    count: 0,
                },
            );
        }
        WorkerHeartbeatGuard {
            registry: Arc::clone(self),
            context: context.clone(),
        }
    }

    pub fn record_heartbeat(&self, context: &AttemptContext) {
        self.record_heartbeat_at(context, Instant::now());
    }

    pub fn record_heartbeat_at(&self, context: &AttemptContext, at: Instant) {
        if let Ok(mut entries) = self.entries.lock() {
            let count = entries
                .get(context)
                .map(|entry| entry.count.saturating_add(1))
                .unwrap_or(1);
            entries.insert(
                context.clone(),
                HeartbeatEntry {
                    last_seen: at,
                    count,
                },
            );
        }
    }

    pub fn last_heartbeat(&self, context: &AttemptContext) -> Option<Instant> {
        self.entries
            .lock()
            .ok()
            .and_then(|entries| entries.get(context).map(|entry| entry.last_seen))
    }

    pub fn heartbeat_count(&self, context: &AttemptContext) -> Option<u64> {
        self.entries
            .lock()
            .ok()
            .and_then(|entries| entries.get(context).map(|entry| entry.count))
    }
}

#[derive(Debug)]
pub struct WorkerHeartbeatGuard {
    registry: Arc<WorkerHeartbeatRegistry>,
    context: AttemptContext,
}

impl Drop for WorkerHeartbeatGuard {
    fn drop(&mut self) {
        if let Ok(mut entries) = self.registry.entries.lock() {
            entries.remove(&self.context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autov_contracts::ids::{JobId, LeaseId, NodeId};
    use std::time::Duration;

    fn context() -> AttemptContext {
        AttemptContext {
            job_id: JobId::new("job-heartbeat").expect("job id"),
            node_id: NodeId::new("probe-1").expect("node id"),
            attempt_no: 1,
            lease_epoch: 3,
            lease_id: LeaseId::new("lease-heartbeat").expect("lease id"),
        }
    }

    #[test]
    fn guard_removes_the_registered_attempt() {
        let registry = Arc::new(WorkerHeartbeatRegistry::new());
        let context = context();
        {
            let _guard = registry.begin(&context);
            assert!(registry.last_heartbeat(&context).is_some());
        }
        assert!(registry.last_heartbeat(&context).is_none());
    }

    #[test]
    fn heartbeat_timestamp_can_be_aged() {
        let registry = WorkerHeartbeatRegistry::new();
        let context = context();
        let aged = Instant::now() - Duration::from_secs(30);
        registry.record_heartbeat_at(&context, aged);
        let recorded = registry
            .last_heartbeat(&context)
            .expect("recorded heartbeat");
        assert!(recorded.saturating_duration_since(aged) < Duration::from_secs(1));
        assert!(Instant::now().saturating_duration_since(recorded) > Duration::from_secs(20));
    }
}
