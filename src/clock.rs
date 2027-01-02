//! Gorunen hareketlerin saati (alev, bosta duran canli, yerdeki esya).
//! macroquad'in saatinden farki: oyun dondurulunca (app/freeze.rs) durur.
use std::sync::atomic::{AtomicU64, Ordering};

/// Durdugu an (f64 bitleri); calisirken RUNNING
static STOPPED: AtomicU64 = AtomicU64::new(RUNNING);
const RUNNING: u64 = u64::MAX;

/// Oyun acildigindan beri gecen sure (sn)
pub fn now() -> f64 {
    match STOPPED.load(Ordering::Relaxed) {
        RUNNING => macroquad::time::get_time(),
        bits => f64::from_bits(bits),
    }
}

pub fn stop() {
    STOPPED.store(now().to_bits(), Ordering::Relaxed);
}

/// Saati sabit bir ana kurar: olcumde iki goruntu karsilastirilabilsin
pub fn stop_at(t: f64) {
    STOPPED.store(t.to_bits(), Ordering::Relaxed);
}

pub fn run() {
    STOPPED.store(RUNNING, Ordering::Relaxed);
}
