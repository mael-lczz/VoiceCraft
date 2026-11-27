//! Shared "what is the app doing" counters.
//!
//! Every session holds an [`ActivityGuard`]; dropping it decrements the
//! counter, so an early return can never leave the app busy forever.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Kind of work being tracked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ActivityKind {
    Recording,
    Dictating,
    Transcribing,
}

/// Point-in-time copy of all counters.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ActivitySnapshot {
    pub recording: usize,
    pub dictating: usize,
    pub transcribing: usize,
}

impl ActivitySnapshot {
    /// True when any counter is non-zero.
    pub fn is_busy(&self) -> bool {
        self.recording + self.dictating + self.transcribing > 0
    }
}

type Callback = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Inner {
    recording: AtomicUsize,
    dictating: AtomicUsize,
    transcribing: AtomicUsize,
    pending: Mutex<Vec<Callback>>,
}

impl Inner {
    fn counter(&self, kind: ActivityKind) -> &AtomicUsize {
        match kind {
            ActivityKind::Recording => &self.recording,
            ActivityKind::Dictating => &self.dictating,
            ActivityKind::Transcribing => &self.transcribing,
        }
    }

    fn snapshot(&self) -> ActivitySnapshot {
        ActivitySnapshot {
            recording: self.recording.load(Ordering::SeqCst),
            dictating: self.dictating.load(Ordering::SeqCst),
            transcribing: self.transcribing.load(Ordering::SeqCst),
        }
    }

    fn take_pending(&self) -> Vec<Callback> {
        let mut guard = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }
}

/// Cheaply cloneable handle to the shared counters.
#[derive(Clone, Default)]
pub struct Activity {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Activity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Activity").field(&self.snapshot()).finish()
    }
}

impl Activity {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start an activity; it ends when the returned guard is dropped.
    pub fn begin(&self, kind: ActivityKind) -> ActivityGuard {
        self.inner.counter(kind).fetch_add(1, Ordering::SeqCst);
        ActivityGuard {
            inner: Arc::clone(&self.inner),
            kind,
        }
    }

    pub fn count(&self, kind: ActivityKind) -> usize {
        self.inner.counter(kind).load(Ordering::SeqCst)
    }

    pub fn snapshot(&self) -> ActivitySnapshot {
        self.inner.snapshot()
    }

    pub fn is_busy(&self) -> bool {
        self.snapshot().is_busy()
    }

    /// Run `f` now if idle, otherwise when the last guard drops.
    /// Callbacks never run while the internal lock is held.
    pub fn when_idle(&self, f: Box<dyn FnOnce() + Send>) {
        {
            let mut pending = self
                .inner
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // Check under the lock so a concurrent last-drop cannot miss us:
            // the drop path decrements first, then takes the lock.
            if self.inner.snapshot().is_busy() {
                pending.push(f);
                return;
            }
        }
        f();
    }
}

/// RAII token; decrements its counter on drop.
#[must_use = "dropping the guard immediately ends the activity"]
pub struct ActivityGuard {
    inner: Arc<Inner>,
    kind: ActivityKind,
}

impl std::fmt::Debug for ActivityGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActivityGuard")
            .field("kind", &self.kind)
            .finish()
    }
}

impl Drop for ActivityGuard {
    fn drop(&mut self) {
        self.inner.counter(self.kind).fetch_sub(1, Ordering::SeqCst);
        if !self.inner.snapshot().is_busy() {
            for cb in self.inner.take_pending() {
                cb();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn counter_cb(c: &Arc<AtomicUsize>) -> Box<dyn FnOnce() + Send> {
        let c = Arc::clone(c);
        Box::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        })
    }

    #[test]
    fn nested_guards() {
        let a = Activity::new();
        assert!(!a.is_busy());
        let g1 = a.begin(ActivityKind::Recording);
        let g2 = a.begin(ActivityKind::Recording);
        let g3 = a.begin(ActivityKind::Dictating);
        assert_eq!(a.count(ActivityKind::Recording), 2);
        assert_eq!(
            a.snapshot(),
            ActivitySnapshot {
                recording: 2,
                dictating: 1,
                transcribing: 0
            }
        );
        drop(g1);
        assert_eq!(a.count(ActivityKind::Recording), 1);
        drop(g3);
        assert!(a.is_busy());
        drop(g2);
        assert!(!a.is_busy());
    }

    #[test]
    fn drop_order_does_not_matter() {
        let a = Activity::new();
        let g1 = a.begin(ActivityKind::Transcribing);
        let g2 = a.begin(ActivityKind::Recording);
        drop(g1);
        assert!(a.is_busy());
        drop(g2);
        assert!(!a.is_busy());
    }

    #[test]
    fn when_idle_immediate() {
        let a = Activity::new();
        let c = Arc::new(AtomicUsize::new(0));
        a.when_idle(counter_cb(&c));
        assert_eq!(c.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn when_idle_deferred_until_last_guard() {
        let a = Activity::new();
        let c = Arc::new(AtomicUsize::new(0));
        let g1 = a.begin(ActivityKind::Recording);
        let g2 = a.begin(ActivityKind::Transcribing);
        a.when_idle(counter_cb(&c));
        assert_eq!(c.load(Ordering::SeqCst), 0);
        drop(g1);
        assert_eq!(c.load(Ordering::SeqCst), 0);
        drop(g2);
        assert_eq!(c.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn multiple_pending_run_once_each() {
        let a = Activity::new();
        let c = Arc::new(AtomicUsize::new(0));
        let g = a.begin(ActivityKind::Dictating);
        a.when_idle(counter_cb(&c));
        a.when_idle(counter_cb(&c));
        a.when_idle(counter_cb(&c));
        drop(g);
        assert_eq!(c.load(Ordering::SeqCst), 3);
        drop(a.begin(ActivityKind::Dictating));
        assert_eq!(c.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn callback_may_reenter_activity() {
        let a = Activity::new();
        let c = Arc::new(AtomicUsize::new(0));
        let g = a.begin(ActivityKind::Recording);
        let a2 = a.clone();
        let c2 = Arc::clone(&c);
        a.when_idle(Box::new(move || {
            // Would deadlock if the lock were held while running.
            a2.when_idle(counter_cb(&c2));
        }));
        drop(g);
        assert_eq!(c.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn concurrent_guards() {
        let a = Activity::new();
        let c = Arc::new(AtomicUsize::new(0));
        let main_guard = a.begin(ActivityKind::Recording);
        a.when_idle(counter_cb(&c));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let a = a.clone();
                std::thread::spawn(move || {
                    for _ in 0..200 {
                        let _g = a.begin(ActivityKind::Transcribing);
                    }
                })
            })
            .collect();
        for h in handles {
            assert!(h.join().is_ok());
        }
        assert_eq!(a.count(ActivityKind::Transcribing), 0);
        assert_eq!(c.load(Ordering::SeqCst), 0);
        drop(main_guard);
        assert_eq!(c.load(Ordering::SeqCst), 1);
        assert!(!a.is_busy());
    }
}
