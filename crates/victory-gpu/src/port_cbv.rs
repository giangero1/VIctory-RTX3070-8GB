//! Renderer port #5: the title's constant buffers read by the card as raw SRVs
//! where they sit (`VICTORY_PORT_CBV=1`, off by default; read in [`on`]).
//!
//! The console allows constant buffers on 16-byte boundaries; D3D12 CBVs
//! require 256 bytes, forcing dynamic table CBVs into upload scratch copies
//! (`list.scratch` + `list.defer_fill`). When enabled, translated shaders read
//! constant buffers as raw buffer SRVs (`DXGI_FORMAT_R32_TYPELESS`), so 16-byte
//! aligned shadow/GPU buffers can bind in place via [`HostHeap::constant_raw_at`]
//! directly inside the single 1M-slot descriptor heap without twin heap doubling.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Whether renderer port #5 is on (`VICTORY_PORT_CBV=1`).
pub(crate) fn on() -> bool {
    victory_shader::emit::constants_raw()
}

/// Whether a table's 16-byte-aligned constant buffer in GPU shadow memory is
/// bound directly without scratch copies (`VICTORY_PORT_CBV_PLACE=0` copies).
pub(crate) fn in_place_on() -> bool {
    static PLACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    on() && *PLACE.get_or_init(|| std::env::var_os("VICTORY_PORT_CBV_PLACE").is_none_or(|v| v != "0"))
}

static STATS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

pub(crate) fn in_place(size: u32) {
    STATS[0].fetch_add(1, Relaxed);
    STATS[1].fetch_add(u64::from(size), Relaxed);
}

pub(crate) fn copied(aligned: bool) {
    STATS[if aligned { 2 } else { 3 }].fetch_add(1, Relaxed);
}

pub(crate) fn twinned() {
    STATS[4].fetch_add(1, Relaxed);
}

/// Raw buffer SRV views require 16-byte offset alignment (`FirstElement` granularity
/// for `D3D12_BUFFER_SRV_FLAG_RAW`).
pub(crate) fn raw_ok(gpu: u64) -> bool {
    gpu.is_multiple_of(16)
}

#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn log(frames: f64) {
    if !on() {
        return;
    }
    let s: Vec<f64> = STATS.iter().map(|s| s.swap(0, Relaxed) as f64 / frames.max(1e-9)).collect();
    tracing::info!(
        "renderer port 5 (VICTORY_PORT_CBV=1) per frame: {:.0} tables' constant buffers bound as raw SRVs ({:.1} KB not copied); \
         scratch fallback: {:.0} not in shadow, {:.0} unaligned/over-limit; {:.0} title heap CBVs as raw SRVs",
        s[0],
        s[1] / 1024.0,
        s[2],
        s[3],
        s[4],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_views_need_sixteen_bytes() {
        assert!(raw_ok(0x3500_0010));
        assert!(raw_ok(0x3500_0100));
        assert!(!raw_ok(0x3500_0008));
        assert!(!raw_ok(0x3500_0004));
    }
}
