/// Monotonic-enough wall clock used for durable timestamps. Tests inject a
/// deterministic implementation; plan identity never depends on this clock.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

#[derive(Debug)]
pub struct ManualClock {
    current_ms: std::sync::atomic::AtomicI64,
}

impl ManualClock {
    pub fn new(initial_ms: i64) -> Self {
        Self {
            current_ms: std::sync::atomic::AtomicI64::new(initial_ms),
        }
    }

    pub fn set(&self, value: i64) {
        self.current_ms
            .store(value, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> i64 {
        self.current_ms.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Default for ManualClock {
    fn default() -> Self {
        Self::new(0)
    }
}
