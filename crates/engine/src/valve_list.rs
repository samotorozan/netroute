//! Keeps the cached Valve relay list fresh in the background.

use anyhow::{Context, Result};
use netroute_core::store::Store;
use netroute_core::valve;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const RECHECK: Duration = Duration::from_secs(3600);
const FIRST_RETRY: Duration = Duration::from_secs(30);

/// Downloads the current relay networks.
pub fn fetch() -> Result<Vec<String>> {
    let body = ureq::get(valve::SDR_CONFIG_URL)
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .call()
        .context("downloading the Valve relay list")?
        .body_mut()
        .read_to_string()?;
    Ok(valve::relay_networks(&body)?)
}

fn is_stale(age: Option<Duration>) -> bool {
    age.is_none_or(|a| a > MAX_AGE)
}

/// Refreshes the list whenever it is missing or old, until `stop` is set.
/// Calls `updated` after each download that was saved.
pub fn keep_fresh(store: &Store, stop: &AtomicBool, updated: impl Fn(Vec<String>)) {
    let mut retry = FIRST_RETRY;
    while !stop.load(Ordering::SeqCst) {
        let mut wait = RECHECK;
        if is_stale(store.valve_age()) {
            match fetch().and_then(|n| Ok(store.save_valve_nets(&n).map(|()| n)?)) {
                Ok(nets) => {
                    retry = FIRST_RETRY;
                    updated(nets);
                }
                Err(_) => {
                    wait = retry;
                    retry = (retry * 2).min(RECHECK);
                }
            }
        }
        for _ in 0..wait.as_secs() {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_week_old_lists_are_stale() {
        assert!(is_stale(None));
        assert!(!is_stale(Some(Duration::from_secs(3600))));
        assert!(is_stale(Some(MAX_AGE + Duration::from_secs(1))));
    }
}
