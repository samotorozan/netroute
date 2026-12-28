//! Mobile data usage from the phone adapter's raw byte counter.
//!
//! The adapter counter (not sing-box) is the source, because Valve game traffic
//! uses native routes and never passes through sing-box.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageBook {
    /// `YYYY-MM-DD` of `today_bytes`.
    pub day: String,
    pub today_bytes: u64,
    pub month_bytes: u64,
    /// Last raw counter seen. Not persisted: after a service restart the first
    /// sample is only a baseline, because the counter may have reset meanwhile.
    #[serde(skip)]
    last_raw: Option<u64>,
}

impl UsageBook {
    /// Records a raw `in + out` octet counter sample taken on `day` (`YYYY-MM-DD`).
    ///
    /// A counter lower than the previous one means it reset (phone re-plugged,
    /// reboot); the new value is then counted from zero.
    pub fn record(&mut self, raw_total: u64, day: &str) {
        let delta = match self.last_raw {
            Some(last) if raw_total >= last => raw_total - last,
            Some(_) => raw_total,
            None => 0,
        };
        self.last_raw = Some(raw_total);

        if self.day != day {
            if self.day.get(..7) != day.get(..7) {
                self.month_bytes = 0;
            }
            self.today_bytes = 0;
            self.day = day.to_owned();
        }
        self.today_bytes += delta;
        self.month_bytes += delta;
    }

    /// Forget the baseline, e.g. when the phone adapter changed.
    pub fn reset_baseline(&mut self) {
        self.last_raw = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sample_is_only_a_baseline() {
        let mut u = UsageBook::default();
        u.record(5_000_000, "2026-11-29");
        assert_eq!(u.today_bytes, 0);
        u.record(5_000_700, "2026-11-29");
        assert_eq!((u.today_bytes, u.month_bytes), (700, 700));
    }

    #[test]
    fn counter_reset_counts_from_zero() {
        let mut u = UsageBook::default();
        u.record(1_000, "2026-11-29");
        u.record(2_000, "2026-11-29");
        u.record(300, "2026-11-29"); // phone re-plugged
        assert_eq!(u.today_bytes, 1_300);
    }

    #[test]
    fn new_day_keeps_month_new_month_resets_both() {
        let mut u = UsageBook::default();
        u.record(0, "2026-11-29");
        u.record(100, "2026-11-29");
        u.record(150, "2026-11-30");
        assert_eq!((u.today_bytes, u.month_bytes), (50, 150));
        u.record(160, "2026-12-01");
        assert_eq!((u.today_bytes, u.month_bytes), (10, 10));
    }

    #[test]
    fn baseline_is_not_persisted() {
        let mut u = UsageBook::default();
        u.record(10, "2026-11-29");
        u.record(20, "2026-11-29");
        let mut back: UsageBook =
            serde_json::from_str(&serde_json::to_string(&u).expect("ser")).expect("de");
        back.record(5, "2026-11-29");
        assert_eq!(back.today_bytes, 10);
    }
}
