//! Smart Memory Manager: prevents unbounded RAM growth by tracking loaded model slots
//! and choosing idle or least-recently-used components for eviction.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemorySlot {
    Embedder,
    Reranker,
    Ocr,
    LocalLlm,
}

impl MemorySlot {
    /// Lower numbers are evicted first under tight memory pressure.
    fn eviction_priority(self) -> u8 {
        match self {
            Self::Ocr => 0,
            Self::Reranker => 1,
            Self::Embedder => 2,
            Self::LocalLlm => 3,
        }
    }
}

#[derive(Debug, Clone)]
struct SlotEntry {
    estimated_bytes: u64,
    last_used: Instant,
    pinned: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct MemoryBudget {
    pub max_resident_bytes: u64,
    pub idle_evict_after: Duration,
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self {
            max_resident_bytes: 6 * 1024 * 1024 * 1024, // 6 GiB default soft budget
            idle_evict_after: Duration::from_secs(300),
        }
    }
}

#[derive(Debug, Default)]
pub struct MemoryManager {
    budget: MemoryBudget,
    slots: HashMap<MemorySlot, SlotEntry>,
}

impl MemoryManager {
    pub fn new(budget: MemoryBudget) -> Self {
        Self {
            budget,
            slots: HashMap::new(),
        }
    }

    pub fn mark_loaded(&mut self, slot: MemorySlot, estimated_bytes: u64, now: Instant) {
        self.slots.insert(
            slot,
            SlotEntry {
                estimated_bytes,
                last_used: now,
                pinned: false,
            },
        );
    }

    pub fn touch(&mut self, slot: MemorySlot, now: Instant) {
        if let Some(entry) = self.slots.get_mut(&slot) {
            entry.last_used = now;
        }
    }

    pub fn set_pinned(&mut self, slot: MemorySlot, pinned: bool) {
        if let Some(entry) = self.slots.get_mut(&slot) {
            entry.pinned = pinned;
        }
    }

    pub fn mark_unloaded(&mut self, slot: MemorySlot) {
        self.slots.remove(&slot);
    }

    pub fn resident_bytes(&self) -> u64 {
        self.slots.values().map(|e| e.estimated_bytes).sum()
    }

    /// Return unpinned slots that should be unloaded because they are idle past the timeout
    /// or because resident memory exceeds `max_resident_bytes`.
    pub fn eviction_candidates(&self, now: Instant) -> Vec<MemorySlot> {
        let mut to_evict = Vec::new();
        let mut remaining_bytes = self.resident_bytes();

        // 1. Evict slots idle past timeout (never evict pinned active slots).
        let mut idle: Vec<(MemorySlot, &SlotEntry)> = self
            .slots
            .iter()
            .filter(|(_, e)| !e.pinned && now.duration_since(e.last_used) >= self.budget.idle_evict_after)
            .map(|(&s, e)| (s, e))
            .collect();
        idle.sort_by_key(|(s, e)| (s.eviction_priority(), e.last_used));
        for (slot, entry) in idle {
            to_evict.push(slot);
            remaining_bytes = remaining_bytes.saturating_sub(entry.estimated_bytes);
        }

        // 2. If still over budget, evict remaining unpinned slots by priority then oldest use.
        if remaining_bytes > self.budget.max_resident_bytes {
            let mut rest: Vec<(MemorySlot, &SlotEntry)> = self
                .slots
                .iter()
                .filter(|(s, e)| !e.pinned && !to_evict.contains(s))
                .map(|(&s, e)| (s, e))
                .collect();
            rest.sort_by_key(|(s, e)| (s.eviction_priority(), e.last_used));
            for (slot, entry) in rest {
                if remaining_bytes <= self.budget.max_resident_bytes {
                    break;
                }
                to_evict.push(slot);
                remaining_bytes = remaining_bytes.saturating_sub(entry.estimated_bytes);
            }
        }
        to_evict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_idle_and_over_budget_slots_respecting_pins() {
        let start = Instant::now();
        let mut mgr = MemoryManager::new(MemoryBudget {
            max_resident_bytes: 3_000,
            idle_evict_after: Duration::from_secs(60),
        });
        mgr.mark_loaded(MemorySlot::Ocr, 500, start);
        mgr.mark_loaded(MemorySlot::Reranker, 600, start + Duration::from_secs(50));
        mgr.mark_loaded(MemorySlot::Embedder, 600, start + Duration::from_secs(55));
        mgr.mark_loaded(MemorySlot::LocalLlm, 2_500, start + Duration::from_secs(55));
        mgr.set_pinned(MemorySlot::LocalLlm, true);

        let now = start + Duration::from_secs(70);
        let evicted = mgr.eviction_candidates(now);
        assert_eq!(evicted[0], MemorySlot::Ocr); // idle > 60s
        assert!(evicted.contains(&MemorySlot::Reranker)); // over budget (3700 -> 3100 -> 2500)
        assert!(!evicted.contains(&MemorySlot::LocalLlm)); // pinned
    }
}
