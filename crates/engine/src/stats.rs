//! Pure metric helpers: ping statistics and byte-counter rates.

use std::collections::{HashMap, VecDeque};

pub const PING_WINDOW: usize = 60;

/// Rolling ping samples; `None` is a lost probe.
#[derive(Debug, Clone, Default)]
pub struct PingStats {
    samples: VecDeque<Option<u32>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PingSummary {
    /// Latest sample (None if the latest probe was lost).
    pub last_ms: Option<u32>,
    /// Mean absolute difference between consecutive answered probes (last 10).
    pub jitter_ms: Option<f32>,
    pub loss_pct: f32,
    /// Answered probes, oldest first.
    pub history: Vec<u32>,
}

impl PingStats {
    pub fn push(&mut self, sample: Option<u32>) {
        if self.samples.len() == PING_WINDOW {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn summary(&self) -> PingSummary {
        let history: Vec<u32> = self.samples.iter().flatten().copied().collect();
        let recent = &history[history.len().saturating_sub(10)..];
        let jitter_ms = (recent.len() >= 2).then(|| {
            let sum: u32 = recent.windows(2).map(|w| w[0].abs_diff(w[1])).sum();
            ((sum as f32 / (recent.len() - 1) as f32) * 10.0).round() / 10.0
        });
        let lost = self.samples.iter().filter(|s| s.is_none()).count();
        let loss_pct = if self.samples.is_empty() {
            0.0
        } else {
            ((lost as f32 / self.samples.len() as f32) * 1000.0).round() / 10.0
        };
        PingSummary {
            last_ms: self.samples.back().copied().flatten(),
            jitter_ms,
            loss_pct,
            history,
        }
    }
}

/// Turns monotonically growing byte counters into bits per second.
#[derive(Debug, Default)]
pub struct Rates<K> {
    last: HashMap<K, u64>,
}

impl<K: std::hash::Hash + Eq + Clone> Rates<K> {
    /// Feeds the current counters (all keys at once) measured `secs` after the previous call.
    /// Returns bits per second per key. New keys and counters that went down count as 0.
    /// Keys missing from `now` are forgotten.
    pub fn update(&mut self, now: &HashMap<K, u64>, secs: f64) -> HashMap<K, u64> {
        let out = now
            .iter()
            .map(|(k, &v)| {
                let bps = match self.last.get(k) {
                    Some(&prev) if v >= prev && secs > 0.0 => {
                        ((v - prev) as f64 * 8.0 / secs) as u64
                    }
                    _ => 0,
                };
                (k.clone(), bps)
            })
            .collect();
        self.last = now.clone();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_summary() {
        let mut p = PingStats::default();
        for s in [Some(20), Some(24), None, Some(22)] {
            p.push(s);
        }
        let s = p.summary();
        assert_eq!(s.last_ms, Some(22));
        assert_eq!(s.history, [20, 24, 22]);
        assert_eq!(s.loss_pct, 25.0);
        assert_eq!(s.jitter_ms, Some(3.0));
    }

    #[test]
    fn ping_window_is_bounded_and_last_loss_shows() {
        let mut p = PingStats::default();
        for _ in 0..100 {
            p.push(Some(10));
        }
        p.push(None);
        let s = p.summary();
        assert_eq!(s.history.len(), PING_WINDOW - 1);
        assert_eq!(s.last_ms, None);
    }

    #[test]
    fn empty_ping_stats() {
        let s = PingStats::default().summary();
        assert_eq!((s.last_ms, s.jitter_ms, s.loss_pct), (None, None, 0.0));
    }

    #[test]
    fn rates_from_counters() {
        let mut r = Rates::default();
        let first = r.update(&HashMap::from([("a", 1000u64)]), 1.0);
        assert_eq!(first["a"], 0);
        let second = r.update(&HashMap::from([("a", 2000u64), ("b", 5u64)]), 0.5);
        assert_eq!(second["a"], 16_000);
        assert_eq!(second["b"], 0);
        let reset = r.update(&HashMap::from([("a", 10u64)]), 1.0);
        assert_eq!(reset["a"], 0);
    }
}
