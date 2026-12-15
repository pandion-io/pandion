//! Protocol-agnostic core contracts for `pandion`.
//!
//! This crate is the bottom of the workspace dependency graph. It must not depend
//! on any other `pandion-*` crate, on wire-format libraries, or on a runtime.
//!
//! Design references:
//! - `docs/DESIGN.md`
//! - `docs/MEMORY.md`
//! - `docs/PARSING.md`

use std::sync::atomic::{AtomicUsize, Ordering};

/// Telemetry signal carried by the pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Signal {
    Traces,
    Metrics,
    Logs,
}

impl Signal {
    pub const ALL: [Signal; 3] = [Signal::Traces, Signal::Metrics, Signal::Logs];

    pub const fn as_str(self) -> &'static str {
        match self {
            Signal::Traces => "traces",
            Signal::Metrics => "metrics",
            Signal::Logs => "logs",
        }
    }
}

/// Error returned when a byte budget cannot satisfy an allocation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetError {
    Exhausted {
        requested: usize,
        available: usize,
    },
}

/// A simple byte-denominated budget.
///
/// This is the seed for the global/per-stage memory accounting described in
/// `docs/MEMORY.md`. Final implementation will wrap a leak-free permit type and
/// report live/peak bytes through internal metrics.
#[derive(Debug)]
pub struct ByteBudget {
    limit: usize,
    used: AtomicUsize,
}

impl ByteBudget {
    pub const fn new(limit: usize) -> Self {
        Self {
            limit,
            used: AtomicUsize::new(0),
        }
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    pub fn used(&self) -> usize {
        self.used.load(Ordering::Acquire)
    }

    pub fn available(&self) -> usize {
        self.limit.saturating_sub(self.used())
    }

    /// Try to reserve `bytes` without blocking.
    pub fn try_acquire(&self, bytes: usize) -> Result<(), BudgetError> {
        let mut current = self.used.load(Ordering::Acquire);
        loop {
            let available = self.limit.saturating_sub(current);
            if bytes > available {
                return Err(BudgetError::Exhausted {
                    requested: bytes,
                    available,
                });
            }
            match self.used.compare_exchange_weak(
                current,
                current + bytes,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(()),
                Err(actual) => current = actual,
            }
        }
    }

    /// Release previously acquired bytes.
    pub fn release(&self, bytes: usize) {
        let previous = self.used.fetch_sub(bytes, Ordering::AcqRel);
        debug_assert!(previous >= bytes, "ByteBudget released more than acquired");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_tracks_usage() {
        let budget = ByteBudget::new(100);
        assert!(budget.try_acquire(60).is_ok());
        assert_eq!(budget.used(), 60);
        assert_eq!(
            budget.try_acquire(50),
            Err(BudgetError::Exhausted {
                requested: 50,
                available: 40
            })
        );
        budget.release(60);
        assert_eq!(budget.used(), 0);
        assert!(budget.try_acquire(100).is_ok());
    }
}
