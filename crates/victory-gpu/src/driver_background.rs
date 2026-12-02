//! The driver's background shader work while the title runs.
//!
//! After pipelines are made or loaded, the driver compiles their shaders
//! again on threads of its own in this process ("D3D Background Thread"s) and
//! keeps the result in its own cache. Until it has done so for the
//! translations in use (after each change of them, or a session that ended
//! first), those threads take one or two processors. On a processor the
//! title already fills, that costs the frame while the card's own work stays
//! the same.
//!
//! `VICTORY_D3D12_BACKGROUND`:
//! - unset or `1`: the driver works whenever it likes, as before;
//! - `0`: never (`D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK`,
//!   set when the device is made);
//! - `world`: not while the world is drawn ([`WORLD_DRAWS`] draws a frame or
//!   more), allowed in loading screens and menus, so that the work finishes
//!   over a few sessions without taking the processors play needs.

use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

/// Draws a frame from which the title is taken to draw the world: loading
/// screens and menus draw a few dozen.
const WORLD_DRAWS: f64 = 500.0;
/// How often the draws are counted and the mode set.
const EVERY: Duration = Duration::from_millis(500);
/// Counts in a row of the world before the work is switched off, and of no
/// world before it is allowed again.
const ENTER: u32 = 2;
const LEAVE: u32 = 10;

/// What `VICTORY_D3D12_BACKGROUND` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    Always,
    Never,
    OutsideWorld,
}

fn policy(variable: Option<&str>) -> Policy {
    match variable.map(str::trim) {
        Some("0") => Policy::Never,
        Some("world") => Policy::OutsideWorld,
        _ => Policy::Always,
    }
}

/// Whether the world is drawn, from the counts so far: entered after
/// [`ENTER`] counts in a row at [`WORLD_DRAWS`] or more, left after [`LEAVE`]
/// below. A count without a frame changes nothing.
#[derive(Default)]
struct World {
    drawn: bool,
    in_a_row: u32,
}

impl World {
    fn count(&mut self, draws: u64, frames: u64) -> bool {
        if frames == 0 {
            return self.drawn;
        }
        let world = draws as f64 / frames as f64 >= WORLD_DRAWS;
        if world == self.drawn {
            self.in_a_row = 0;
        } else {
            self.in_a_row += 1;
            if self.in_a_row >= if world { ENTER } else { LEAVE } {
                self.drawn = world;
                self.in_a_row = 0;
            }
        }
        self.drawn
    }
}

/// Whether the work is allowed now: `VICTORY_AB`'s phase if it names the
/// switch, else the policy (outside the world only, with `world`).
fn allowed(phase: Option<bool>, policy: Policy, world: bool) -> bool {
    phase.unwrap_or(match policy {
        Policy::Always => true,
        Policy::Never => false,
        Policy::OutsideWorld => !world,
    })
}

fn named_in_ab() -> bool {
    #[cfg(feature = "diagnostics")]
    return crate::ab::bit("VICTORY_D3D12_BACKGROUND").is_some();
    #[cfg(not(feature = "diagnostics"))]
    return false;
}

fn phase() -> Option<bool> {
    #[cfg(feature = "diagnostics")]
    return crate::ab::pick("VICTORY_D3D12_BACKGROUND");
    #[cfg(not(feature = "diagnostics"))]
    return None;
}

/// Starts the thread that sets the driver's background mode while the title
/// runs, when `world` or `VICTORY_AB` asks for one (nothing otherwise: `0`
/// is set when the device is made, and unset leaves the driver as it is).
pub(crate) fn start() {
    let policy = policy(std::env::var("VICTORY_D3D12_BACKGROUND").ok().as_deref());
    let ab = named_in_ab();
    if policy != Policy::OutsideWorld && !ab {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("victory-driver-bg".into())
        .spawn(move || {
            let mut world = World::default();
            let mut now: Option<bool> = None;
            let (mut draws, mut frames) = (crate::list::draws_so_far(), crate::queue::presented());
            loop {
                std::thread::sleep(EVERY);
                let (d, f) = (crate::list::draws_so_far(), crate::queue::presented());
                let drawn = world.count(d.saturating_sub(draws), f.saturating_sub(frames));
                (draws, frames) = (d, f);
                let want = allowed(phase(), policy, drawn);
                if now != Some(want) && set_mode(want) {
                    if phase().is_none() {
                        tracing::info!(
                            allowed = want,
                            "the driver's background shader work (VICTORY_D3D12_BACKGROUND=world)"
                        );
                    }
                    now = Some(want);
                }
            }
        });
}

/// Allows the driver's background work or switches it off; whether that took.
fn set_mode(allow: bool) -> bool {
    let Some(device6) = crate::host::host().and_then(|h| h.device.cast::<ID3D12Device6>().ok()) else {
        return false;
    };
    let mode = if allow {
        D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED
    } else {
        D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK
    };
    // SAFETY: a plain call on the host's device, no event, no out value.
    unsafe {
        device6.SetBackgroundProcessingMode(mode, D3D12_MEASUREMENTS_ACTION_KEEP_ALL, None, None)
    }
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::{ENTER, LEAVE, Policy, World, allowed, policy};

    #[test]
    fn the_variable_names_the_policy() {
        assert_eq!(policy(None), Policy::Always);
        assert_eq!(policy(Some("1")), Policy::Always);
        assert_eq!(policy(Some("0")), Policy::Never);
        assert_eq!(policy(Some("world")), Policy::OutsideWorld);
        assert_eq!(policy(Some(" world ")), Policy::OutsideWorld);
        assert_eq!(policy(Some("anything")), Policy::Always);
    }

    #[test]
    fn with_world_the_work_stops_only_in_the_world() {
        assert!(allowed(None, Policy::OutsideWorld, false));
        assert!(!allowed(None, Policy::OutsideWorld, true));
        assert!(allowed(None, Policy::Always, true));
        assert!(!allowed(None, Policy::Never, false));
        assert!(allowed(Some(true), Policy::Never, true));
        assert!(!allowed(Some(false), Policy::Always, false));
    }

    #[test]
    fn the_world_is_entered_and_left_after_counts_in_a_row() {
        let mut world = World::default();
        assert!(!world.count(40 * 30, 30));
        for _ in 1..ENTER {
            assert!(!world.count(4_000 * 15, 15));
        }
        assert!(world.count(4_000 * 15, 15));
        for _ in 1..LEAVE {
            assert!(world.count(20 * 15, 15));
        }
        assert!(world.count(4_000 * 15, 15));
        for _ in 1..LEAVE {
            assert!(world.count(20 * 15, 15));
        }
        assert!(!world.count(20 * 15, 15));
    }

    #[test]
    fn a_count_without_a_frame_changes_nothing() {
        let mut world = World::default();
        for _ in 0..ENTER {
            world.count(4_000 * 15, 15);
        }
        assert!(world.count(0, 0));
        assert!(world.count(1_000_000, 0));
    }
}
