use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Tracks recently changed files and computes fade-out intensity.
pub struct ChangeTracker {
    changed: HashMap<PathBuf, Instant>,
    pub fade_duration: Duration,
}

impl ChangeTracker {
    pub fn new() -> Self {
        Self {
            changed: HashMap::new(),
            fade_duration: Duration::from_secs(30),
        }
    }

    /// Mark a path as changed right now.
    pub fn mark_changed(&mut self, path: PathBuf) {
        self.changed.insert(path, Instant::now());
    }

    /// Get the highlight intensity for a path (0.0 = no highlight, 1.0 = just changed).
    pub fn intensity(&self, path: &Path) -> f64 {
        match self.changed.get(path) {
            Some(instant) => {
                let elapsed = instant.elapsed();
                if elapsed >= self.fade_duration {
                    0.0
                } else {
                    1.0 - (elapsed.as_secs_f64() / self.fade_duration.as_secs_f64())
                }
            }
            None => 0.0,
        }
    }

    /// Returns true if any entries have non-zero intensity (need re-render).
    #[allow(dead_code)]
    pub fn has_active(&self) -> bool {
        self.changed.values().any(|t| t.elapsed() < self.fade_duration)
    }

    /// Remove expired entries.
    pub fn prune_stale(&mut self) {
        self.changed
            .retain(|_, instant| instant.elapsed() < self.fade_duration);
    }
}
