//! A host list's D3D12 command list wrapper with barrier call coalescing.
//!
//! Ported and adapted from `ReTerryDavis/ReVIctory` (`GPL-3.0`,
//! commit `b90eeea4a9ddd03dcb7a797b07094700e606efee`).
//!
//! State transitions and UAV barriers recorded through [`Rec::barriers`] are
//! buffered instead of issuing immediate `ID3D12GraphicsCommandList::ResourceBarrier`
//! calls. They are emitted in order, in a single `ResourceBarrier` call, at the
//! next command recorded on the list (every command goes through [`Rec`]'s
//! `Deref<Target = ID3D12GraphicsCommandList>`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// Whether barriers are coalesced (`VICTORY_JOIN_BARRIERS=0` disables; default on).
pub(crate) fn on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_JOIN_BARRIERS") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_JOIN_BARRIERS").is_none_or(|v| v != "0"))
}

/// Whether consecutive transitions of the same resource are folded
/// (`VICTORY_JOIN_BARRIERS_MORE=0` disables; default on when [`on`] is on).
pub(crate) fn more() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_JOIN_BARRIERS_MORE") {
        return on && self::on();
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    on() && *ON.get_or_init(|| std::env::var_os("VICTORY_JOIN_BARRIERS_MORE").is_none_or(|v| v != "0"))
}

struct Held(Vec<D3D12_RESOURCE_BARRIER>);

// SAFETY: borrowed interface pointers of free-threaded D3D12 objects.
unsafe impl Send for Held {}

/// Since the last frame-rate line: `[asked, emitted, folded]`.
pub(crate) static STATS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn uav_covered(held: &[D3D12_RESOURCE_BARRIER], b: &D3D12_RESOURCE_BARRIER) -> bool {
    if b.Type != D3D12_RESOURCE_BARRIER_TYPE_UAV {
        return false;
    }
    // SAFETY: `Type` checked above.
    let res = unsafe { b.Anonymous.UAV.pResource.as_ref() }
        .map(|r| windows::core::Interface::as_raw(r) as usize);
    held.iter().any(|h| {
        if h.Type != D3D12_RESOURCE_BARRIER_TYPE_UAV {
            return false;
        }
        // SAFETY: `Type` checked above.
        let h_res = unsafe { h.Anonymous.UAV.pResource.as_ref() }
            .map(|r| windows::core::Interface::as_raw(r) as usize);
        h_res.is_none() || (res.is_some() && h_res == res)
    })
}

fn is_aliasing(b: &D3D12_RESOURCE_BARRIER) -> bool {
    b.Type == D3D12_RESOURCE_BARRIER_TYPE_ALIASING
}

fn transition_resource(b: &D3D12_RESOURCE_BARRIER) -> Option<usize> {
    if b.Type != D3D12_RESOURCE_BARRIER_TYPE_TRANSITION {
        return None;
    }
    // SAFETY: `Type` checked above; pointer read only.
    unsafe { b.Anonymous.Transition.pResource.as_ref() }
        .map(|r| windows::core::Interface::as_raw(r) as usize)
}

fn barrier_resource(b: &D3D12_RESOURCE_BARRIER) -> Option<usize> {
    // SAFETY: union variant matches `b.Type`; pointer read only.
    unsafe {
        let p: Option<&ID3D12Resource> = match b.Type {
            D3D12_RESOURCE_BARRIER_TYPE_TRANSITION => b.Anonymous.Transition.pResource.as_ref(),
            D3D12_RESOURCE_BARRIER_TYPE_UAV => b.Anonymous.UAV.pResource.as_ref(),
            _ => None,
        };
        p.map(|r| windows::core::Interface::as_raw(r) as usize)
    }
}

fn blocks_transition_fold(b: &D3D12_RESOURCE_BARRIER, resource: usize) -> bool {
    match b.Type {
        D3D12_RESOURCE_BARRIER_TYPE_ALIASING => true,
        D3D12_RESOURCE_BARRIER_TYPE_UAV => {
            // SAFETY: `Type` checked above; pointer read only.
            unsafe { b.Anonymous.UAV.pResource.as_ref() }
                .is_none_or(|r| windows::core::Interface::as_raw(r) as usize == resource)
        }
        D3D12_RESOURCE_BARRIER_TYPE_TRANSITION => transition_resource(b) == Some(resource),
        _ => false,
    }
}

fn conflicts(a: &D3D12_RESOURCE_BARRIER, b: &D3D12_RESOURCE_BARRIER) -> bool {
    match (a.Type, b.Type) {
        (D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION)
        | (D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_BARRIER_TYPE_UAV)
        | (D3D12_RESOURCE_BARRIER_TYPE_UAV, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION) => {
            barrier_resource(a).is_some_and(|ra| barrier_resource(b) == Some(ra))
        }
        _ => false,
    }
}

const READ_ONLY: i32 = D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER.0
    | D3D12_RESOURCE_STATE_INDEX_BUFFER.0
    | D3D12_RESOURCE_STATE_DEPTH_READ.0
    | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0
    | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0
    | D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT.0
    | D3D12_RESOURCE_STATE_COPY_SOURCE.0
    | D3D12_RESOURCE_STATE_RESOLVE_SOURCE.0;

fn round_trip(state: D3D12_RESOURCE_STATES) -> Option<bool> {
    let s = state.0;
    if state == D3D12_RESOURCE_STATE_UNORDERED_ACCESS {
        return Some(true);
    }
    if state == D3D12_RESOURCE_STATE_RENDER_TARGET
        || state == D3D12_RESOURCE_STATE_DEPTH_WRITE
        || (s != 0 && s & !READ_ONLY == 0)
    {
        return Some(false);
    }
    None
}

fn fold(held: &mut Vec<D3D12_RESOURCE_BARRIER>, b: &D3D12_RESOURCE_BARRIER) -> bool {
    if b.Type != D3D12_RESOURCE_BARRIER_TYPE_TRANSITION || b.Flags != D3D12_RESOURCE_BARRIER_FLAG_NONE {
        return false;
    }
    if held.iter().any(is_aliasing) {
        return false;
    }
    let Some(resource) = transition_resource(b) else {
        return false;
    };
    let mut found = None;
    for (i, h) in held.iter().enumerate() {
        if transition_resource(h) == Some(resource) {
            if found.is_some() {
                return false;
            }
            found = Some(i);
        }
    }
    let Some(i) = found else {
        return false;
    };
    if held[i + 1..].iter().any(|h| blocks_transition_fold(h, resource)) {
        return false;
    }
    let h = &held[i];
    if h.Type != D3D12_RESOURCE_BARRIER_TYPE_TRANSITION || h.Flags != D3D12_RESOURCE_BARRIER_FLAG_NONE {
        return false;
    }
    // SAFETY: both `h` and `b` are verified transitions.
    let (was, now) = unsafe { (&h.Anonymous.Transition, &b.Anonymous.Transition) };
    if was.Subresource != now.Subresource || was.StateAfter != now.StateBefore {
        return false;
    }
    if was.StateBefore != now.StateAfter {
        let (subresource, from, to) = (was.Subresource, was.StateBefore, now.StateAfter);
        // SAFETY: transition barrier; updating plain state fields only.
        unsafe {
            let t = &mut *held[i].Anonymous.Transition;
            t.Subresource = subresource;
            t.StateBefore = from;
            t.StateAfter = to;
        }
        return true;
    }
    let Some(wait) = round_trip(was.StateBefore) else {
        return false;
    };
    let gone = held.remove(i);
    if wait {
        // SAFETY: transition barrier; copying borrowed pointer (`ManuallyDrop`).
        let pointer: std::mem::ManuallyDrop<Option<ID3D12Resource>> =
            unsafe { std::ptr::read(&gone.Anonymous.Transition.pResource) };
        let covered = held.iter().any(|h| {
            // SAFETY: union variant checked via `h.Type`.
            h.Type == D3D12_RESOURCE_BARRIER_TYPE_UAV
                && unsafe { h.Anonymous.UAV.pResource.as_ref() }
                    .is_none_or(|r| windows::core::Interface::as_raw(r) as usize == resource)
        });
        if !covered {
            held.push(D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: pointer }),
                },
            });
        }
    }
    true
}

fn enqueue_barriers(
    held: &mut Vec<D3D12_RESOURCE_BARRIER>,
    barriers: &[D3D12_RESOURCE_BARRIER],
    allow_fold: bool,
    mut emit: impl FnMut(&[D3D12_RESOURCE_BARRIER]),
) -> (u64, u64) {
    let mut folded = 0u64;
    let mut emitted = 0u64;
    let incoming_aliasing = barriers.iter().any(is_aliasing);
    if incoming_aliasing || held.iter().any(is_aliasing) {
        if !held.is_empty() {
            emit(held);
            emitted += 1;
            held.clear();
        }
        if incoming_aliasing {
            for b in barriers {
                // SAFETY: plain copy of borrowed `ManuallyDrop` descriptors.
                held.push(unsafe { std::ptr::read(b) });
            }
            return (0, emitted);
        }
    }
    if barriers.len() <= 64 {
        let mut keep = 0u64;
        for (i, b) in barriers.iter().enumerate() {
            let blocked = keep != 0
                && transition_resource(b).is_some_and(|r| {
                    barriers[..i]
                        .iter()
                        .enumerate()
                        .any(|(j, prev)| keep & (1u64 << j) != 0 && blocks_transition_fold(prev, r))
                });
            if uav_covered(held, b) || (allow_fold && !blocked && fold(held, b)) {
                folded += 1;
            } else {
                keep |= 1u64 << i;
            }
        }
        if keep != 0 {
            let conflict = !held.is_empty()
                && barriers.iter().enumerate().any(|(i, b)| {
                    keep & (1u64 << i) != 0 && held.iter().any(|h| conflicts(h, b))
                });
            if conflict {
                emit(held);
                emitted += 1;
                held.clear();
            }
            for (i, b) in barriers.iter().enumerate() {
                if keep & (1u64 << i) != 0 && !uav_covered(held, b) {
                    // SAFETY: plain copy of borrowed `ManuallyDrop` descriptors.
                    held.push(unsafe { std::ptr::read(b) });
                }
            }
        }
    } else {
        let mut rest: Vec<&D3D12_RESOURCE_BARRIER> = Vec::with_capacity(barriers.len());
        for b in barriers {
            let blocked = transition_resource(b)
                .is_some_and(|r| rest.iter().any(|prev| blocks_transition_fold(prev, r)));
            if uav_covered(held, b) || (allow_fold && !blocked && fold(held, b)) {
                folded += 1;
            } else {
                rest.push(b);
            }
        }
        if !held.is_empty() && rest.iter().any(|b| held.iter().any(|h| conflicts(h, b))) {
            emit(held);
            emitted += 1;
            held.clear();
        }
        for b in rest {
            if !uav_covered(held, b) {
                // SAFETY: plain copy of borrowed `ManuallyDrop` descriptors.
                held.push(unsafe { std::ptr::read(b) });
            }
        }
    }
    (folded, emitted)
}

/// D3D12 graphics command list with deferred barrier coalescing.
pub(crate) struct Rec {
    list: ID3D12GraphicsCommandList,
    any: AtomicBool,
    held: Mutex<Held>,
}

impl Rec {
    pub(crate) fn new(list: ID3D12GraphicsCommandList) -> Self {
        Self {
            list,
            any: AtomicBool::new(false),
            held: Mutex::new(Held(Vec::new())),
        }
    }

    /// Records `barriers` now, or buffers them to coalesce with adjacent barrier
    /// calls until the next command on the list.
    ///
    /// # Safety
    /// Open command list; all referenced resources must remain alive until flushed.
    pub(crate) unsafe fn barriers(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
        if barriers.is_empty() {
            return;
        }
        if !on() {
            if self.any.load(Relaxed) {
                self.flush();
            }
            // SAFETY: caller's contract.
            unsafe { self.list.ResourceBarrier(barriers) };
            return;
        }
        let allow_fold = more();
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        let (folded, emitted) = enqueue_barriers(&mut held.0, barriers, allow_fold, |batch| {
            // SAFETY: open list; all resources in `batch` remain alive.
            unsafe { self.list.ResourceBarrier(batch) };
        });
        if folded > 0 {
            STATS[2].fetch_add(folded, Relaxed);
        }
        if emitted > 0 {
            STATS[1].fetch_add(emitted, Relaxed);
        }
        STATS[0].fetch_add(1, Relaxed);
        self.any.store(!held.0.is_empty(), Relaxed);
    }

    /// Emits any buffered barriers immediately in a single `ResourceBarrier` call.
    pub(crate) fn flush(&self) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        self.any.store(false, Relaxed);
        if !held.0.is_empty() {
            // SAFETY: open list; resources in `held` are live for this recording.
            unsafe { self.list.ResourceBarrier(&held.0) };
            held.0.clear();
            STATS[1].fetch_add(1, Relaxed);
        }
    }

    /// Discards any buffered barriers without emitting them.
    pub(crate) fn clear_held(&self) {
        if self.any.swap(false, Relaxed) {
            self.held.lock().unwrap_or_else(|e| e.into_inner()).0.clear();
        }
    }
}

impl std::ops::Deref for Rec {
    type Target = ID3D12GraphicsCommandList;

    fn deref(&self) -> &ID3D12GraphicsCommandList {
        if self.any.load(Relaxed) {
            self.flush();
        }
        &self.list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_transition(
        tag: usize,
        before: D3D12_RESOURCE_STATES,
        after: D3D12_RESOURCE_STATES,
        subresource: u32,
    ) -> D3D12_RESOURCE_BARRIER {
        // SAFETY: opaque pointer identity only; ManuallyDrop prevents COM release.
        let ptr: Option<ID3D12Resource> = unsafe { std::mem::transmute(tag) };
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(ptr),
                    Subresource: subresource,
                    StateBefore: before,
                    StateAfter: after,
                }),
            },
        }
    }

    fn fake_ptr(tag: Option<usize>) -> Option<ID3D12Resource> {
        match tag {
            // SAFETY: ManuallyDrop prevents COM AddRef/Release.
            Some(t) => unsafe { std::mem::transmute::<usize, Option<ID3D12Resource>>(t) },
            None => None,
        }
    }

    fn fake_uav(tag: Option<usize>) -> D3D12_RESOURCE_BARRIER {
        let ptr = fake_ptr(tag);
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(ptr),
                }),
            },
        }
    }

    fn fake_aliasing(before: Option<usize>, after: Option<usize>) -> D3D12_RESOURCE_BARRIER {
        let before_ptr = fake_ptr(before);
        let after_ptr = fake_ptr(after);
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Aliasing: std::mem::ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                    pResourceBefore: std::mem::ManuallyDrop::new(before_ptr),
                    pResourceAfter: std::mem::ManuallyDrop::new(after_ptr),
                }),
            },
        }
    }

    #[test]
    fn coalesces_folds_and_isolates_uav_and_aliasing_barriers() {
        let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let dest = D3D12_RESOURCE_STATE_COPY_DEST;
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let all = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;

        let mut held = vec![fake_transition(0x1000, rt, srv, all)];
        assert!(fold(&mut held, &fake_transition(0x1000, srv, dest, all)));
        assert_eq!(held.len(), 1);

        // UAV blocks folding across it.
        let mut held = vec![fake_transition(0x1000, srv, uav, all), fake_uav(Some(0x1000))];
        assert!(!fold(&mut held, &fake_transition(0x1000, uav, srv, all)));

        // Aliasing acts as hard boundary.
        let mut held = vec![fake_transition(0x1000, rt, srv, all)];
        let mut emitted = 0usize;
        let (_, em) = enqueue_barriers(&mut held, &[fake_aliasing(None, None)], true, |_| emitted += 1);
        assert_eq!(em, 1);
        assert_eq!(held.len(), 1);
    }
}
