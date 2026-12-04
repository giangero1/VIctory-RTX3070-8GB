//! Which processors our own threads run on, where a processor has two kinds
//! of cores. `cpu_sets` and `keep_on_fast_cores` are fxceless/victory-fork's
//! (`framelog.rs`, commit 0b0074e0, GPL-3.0-or-later, as this).

/// The system's processor sets of group 0: each one's id and its efficiency
/// class (higher is faster).
fn cpu_sets() -> Vec<(u32, u8)> {
    use windows_sys::Win32::System::SystemInformation::{GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut bytes = 0u32;
    // SAFETY: a size query, then the call into a buffer of that size.
    unsafe { GetSystemCpuSetInformation(std::ptr::null_mut(), 0, &mut bytes, GetCurrentProcess(), 0) };
    let mut buffer = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
    // SAFETY: as above; the buffer holds `bytes` bytes, aligned for the records.
    let ok = unsafe { GetSystemCpuSetInformation(buffer.as_mut_ptr().cast(), bytes, &mut bytes, GetCurrentProcess(), 0) };
    let mut sets = Vec::new();
    let mut at = 0usize;
    while ok != 0 && at + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= bytes as usize {
        // SAFETY: a record inside the buffer; each says its own size.
        let info = unsafe { &*(buffer.as_ptr().cast::<u8>().add(at).cast::<SYSTEM_CPU_SET_INFORMATION>()) };
        if info.Size == 0 {
            break;
        }
        // SAFETY: the record's type is CpuSet (the only one there is).
        let set = unsafe { &info.Anonymous.CpuSet };
        if set.Group == 0 {
            sets.push((set.Id, set.EfficiencyClass));
        }
        at += info.Size as usize;
    }
    sets
}

/// The sets of the fastest class, if there are slower ones too.
fn fast_of(sets: &[(u32, u8)]) -> Vec<u32> {
    let best = sets.iter().map(|c| c.1).max().unwrap_or(0);
    let fast: Vec<u32> = sets.iter().filter(|c| c.1 == best).map(|c| c.0).collect();
    if fast.len() == sets.len() { Vec::new() } else { fast }
}

/// `VICTORY_FAST_CORES`: 0: no thread asks; 1: the threads a frame waits for
/// one by one; 2 (the default): the threads they share their work with too;
/// 3: those that work beside the rest as well (lists translated, descriptors
/// made): more threads by then than the fast cores run at a time, while the
/// slow ones stood idle.
fn stage() -> u32 {
    static STAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *STAGE.get_or_init(|| std::env::var("VICTORY_FAST_CORES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(2))
}

/// Asks the system to run the calling thread, which a frame waits for, on
/// the fast cores only, where the processor has two kinds. That fork's submit
/// thread was found on a slow one in 1,529 looks of 24,021. (A selection of
/// processors is a preference the scheduler keeps unless nothing of it is
/// free.) The title's threads are not asked for.
pub(crate) fn keep_on_fast_cores(what: &str) {
    ask(what, 1);
}

/// [`keep_on_fast_cores`] for one of the threads a submission's preparing or
/// a landing shares its work with.
pub(crate) fn keep_helper_on_fast_cores(what: &str) {
    ask(what, 2);
}

/// [`keep_on_fast_cores`] for one of many threads whose work is ahead of what
/// a frame waits for.
pub(crate) fn keep_many_on_fast_cores(what: &str) {
    ask(what, 3);
}

/// The priority our own threads that a frame waits for, and those they share
/// their work with, run at (`VICTORY_HELPER_PRIORITY=<n>`, a thread priority
/// from -2 to 2) and [`lane_priority`] (`VICTORY_LANE_PRIORITY`, on; `0`: off).
///
/// Ported from `ReTerryDavis/ReVIctory` (`cores.rs` and PR #9 `7adf1b9`, GPL-3.0).
fn lane_priority() -> bool {
    crate::toggled!("VICTORY_LANE_PRIORITY")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    /// The submitting thread.
    Lane,
    /// One it or the title waits for.
    Helper,
    /// One whose work nothing waits for at once.
    Beside,
}

fn part_of(what: &str) -> Part {
    match what {
        "victory-submit" => Part::Lane,
        "victory-textures" | "victory-list" | "victory-records" | "victory-views" | "victory-wide-sub" => Part::Beside,
        _ => Part::Helper,
    }
}

fn priority_of(part: Part, raised: bool) -> i32 {
    match (part, raised) {
        (Part::Lane, true) => 2,
        (Part::Lane, false) | (Part::Helper, true) => 1,
        _ => 0,
    }
}

/// `VICTORY_HELPER_PRIORITY=<n>` (`explicit`) overrides only `Part::Helper`
/// so a helper override does not mask `VICTORY_LANE_PRIORITY` on
/// `victory-submit` (`Part::Lane`).
fn effective_priority(part: Part, raised: bool, explicit: Option<i32>) -> Option<i32> {
    match part {
        Part::Lane => Some(priority_of(Part::Lane, raised)),
        Part::Helper => Some(explicit.unwrap_or_else(|| priority_of(Part::Helper, raised))),
        Part::Beside => None,
    }
}

fn fast_cpu_sets() -> &'static (Vec<u32>, usize) {
    static FAST: std::sync::OnceLock<(Vec<u32>, usize)> = std::sync::OnceLock::new();
    FAST.get_or_init(|| {
        let sets = cpu_sets();
        (fast_of(&sets), sets.len())
    })
}

/// Pointer and count to pass to `SetThreadSelectedCpuSets`: `(null, 0)` when
/// `sets` is empty (uniform-core CPUs such as 5800X3D) so threads stay free
/// across all cores while still receiving their priority.
fn selected_cpu_sets_arg(sets: &[u32]) -> (*const u32, u32) {
    if sets.is_empty() {
        (std::ptr::null(), 0)
    } else {
        (sets.as_ptr(), sets.len() as u32)
    }
}

static ASKED: std::sync::Mutex<Vec<(u32, usize, Part)>> = std::sync::Mutex::new(Vec::new());

/// Applies fast-core selection and [`lane_priority`] to all registered threads.
pub(crate) fn settle() {
    use windows_sys::Win32::System::Threading::{SetThreadPriority, SetThreadSelectedCpuSets};
    if stage() == 0 {
        return;
    }
    let (fast, _) = fast_cpu_sets();
    let (at, count) = selected_cpu_sets_arg(fast);
    let raised = lane_priority();
    let explicit = helper_priority();
    for &(_, thread, part) in ASKED.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        // SAFETY: a handle kept open, and the system's own set ids (or null/0).
        unsafe { SetThreadSelectedCpuSets(thread as _, at, count) };
        if let Some(priority) = effective_priority(part, raised, explicit) {
            // SAFETY: as above.
            unsafe { SetThreadPriority(thread as _, priority) };
        }
    }
}

fn helper_priority() -> Option<i32> {
    static PRIORITY: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    *PRIORITY.get_or_init(|| {
        std::env::var("VICTORY_HELPER_PRIORITY").ok().and_then(|v| v.trim().parse::<i32>().ok()).map(|p| p.clamp(-2, 2))
    })
}

/// `VICTORY_PRIORITY_TIERS=<submit>,<helpers>,<many>` (local tuning; each -2 to 2): the submitting
/// thread, the threads that work for it or that a frame waits for one by one (`from` 1 and 2), and
/// those whose work is ahead of the frame (`from` 3: lists translated, some landing threads). With
/// `VICTORY_HELPER_PRIORITY` all of them ran at one priority, the eight list translators beside the
/// submitting thread and its helpers, and those were woken and not running yet while holding the
/// write watch's journal. Takes the place of `VICTORY_HELPER_PRIORITY` where given.
fn priority_tiers() -> Option<[i32; 3]> {
    static TIERS: std::sync::OnceLock<Option<[i32; 3]>> = std::sync::OnceLock::new();
    *TIERS.get_or_init(|| {
        let v = std::env::var("VICTORY_PRIORITY_TIERS").ok()?;
        let p: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse::<i32>().ok()).map(|p| p.clamp(-2, 2)).collect();
        (p.len() == 3).then(|| [p[0], p[1], p[2]])
    })
}

fn ask(what: &str, from: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, OpenThread, SetThreadPriority, THREAD_SET_LIMITED_INFORMATION,
    };
    let part = part_of(what);
    if let Some(tiers) = priority_tiers() {
        let priority = if what == "victory-submit" { tiers[0] } else if from <= 2 { tiers[1] } else { tiers[2] };
        // SAFETY: this thread's own priority.
        let set = unsafe { SetThreadPriority(GetCurrentThread(), priority) } != 0;
        tracing::info!(what, priority, set, "the thread's priority (VICTORY_PRIORITY_TIERS)");
        if stage() < from {
            return;
        }
    } else if part == Part::Helper
        && let Some(priority) = helper_priority()
    {
        // SAFETY: this thread's own priority.
        let set = unsafe { SetThreadPriority(GetCurrentThread(), priority) } != 0;
        tracing::debug!(what, priority, set, "the thread's priority (VICTORY_HELPER_PRIORITY)");
    }
    if stage() < from {
        return;
    }
    let (fast, of) = fast_cpu_sets();
    if priority_tiers().is_some() {
        use windows_sys::Win32::System::Threading::SetThreadSelectedCpuSets;
        if fast.is_empty() {
            return;
        }
        // SAFETY: our own thread and a list of the system's own set ids.
        let ok = unsafe { SetThreadSelectedCpuSets(GetCurrentThread(), fast.as_ptr(), fast.len() as u32) };
        if ok == 0 {
            tracing::warn!(what, error = %std::io::Error::last_os_error(), "the thread could not be kept on the fast cores");
        } else {
            tracing::info!(what, fast = fast.len(), of, "the thread is kept on the fast cores (VICTORY_FAST_CORES=0: not)");
        }
        return;
    }
    // Uniform-core CPUs (empty `fast`): still register and assign thread priority
    // under `VICTORY_LANE_PRIORITY` (`ReTerryDavis/ReVIctory` PR #9, GPL-3.0).
    // SAFETY: queries the current thread id.
    let tid = unsafe { GetCurrentThreadId() };
    let registered = {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = asked.iter_mut().find(|(id, _, _)| *id == tid) {
            entry.2 = part;
            true
        } else {
            false
        }
    };
    if !registered {
        // SAFETY: our own thread; the handle stays open unless deduplicated below.
        let thread = unsafe { OpenThread(THREAD_SET_LIMITED_INFORMATION, 0, tid) };
        if thread.is_null() {
            tracing::warn!(what, error = %std::io::Error::last_os_error(), "the thread could not be kept on the fast cores");
            return;
        }
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = asked.iter_mut().find(|(id, _, _)| *id == tid) {
            entry.2 = part;
            // SAFETY: duplicate handle opened for an already-registered thread.
            unsafe { CloseHandle(thread) };
        } else {
            asked.push((tid, thread as usize, part));
        }
    }
    settle();
    if fast.is_empty() {
        tracing::info!(what, of, "the processors are all alike: the thread is told its priority only (VICTORY_LANE_PRIORITY)");
    } else {
        tracing::info!(what, fast = fast.len(), of, "the thread is kept on the fast cores (VICTORY_FAST_CORES=0: not)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_cores_are_those_of_the_best_class_if_there_is_a_worse_one() {
        assert_eq!(fast_of(&[(256, 1), (257, 1), (258, 0)]), [256, 257]);
        assert!(fast_of(&[(256, 0), (257, 0)]).is_empty());
        assert!(fast_of(&[]).is_empty());
        assert!(!cpu_sets().is_empty());
        std::thread::spawn(|| keep_on_fast_cores("test")).join().unwrap();
    }

    #[test]
    fn lane_priority_parts_priorities_and_uniform_core_registration() {
        assert_eq!(part_of("victory-submit"), Part::Lane);
        assert_eq!(part_of("victory-list"), Part::Beside);
        assert_eq!(part_of("victory-textures"), Part::Beside);
        assert_eq!(part_of("victory-records"), Part::Beside);
        assert_eq!(part_of("victory-views"), Part::Beside);
        assert_eq!(part_of("victory-wide-sub"), Part::Beside);
        assert_eq!(part_of("victory-wide"), Part::Helper);
        assert_eq!(part_of("victory-send"), Part::Helper);

        assert_eq!(priority_of(Part::Lane, true), 2);
        assert_eq!(priority_of(Part::Lane, false), 1);
        assert_eq!(priority_of(Part::Helper, true), 1);
        assert_eq!(priority_of(Part::Helper, false), 0);
        assert_eq!(priority_of(Part::Beside, true), 0);
        assert_eq!(priority_of(Part::Beside, false), 0);

        assert_eq!(effective_priority(Part::Lane, true, None), Some(2));
        assert_eq!(effective_priority(Part::Lane, true, Some(1)), Some(2));
        assert_eq!(effective_priority(Part::Helper, true, None), Some(1));
        assert_eq!(effective_priority(Part::Helper, true, Some(0)), Some(0));
        assert_eq!(effective_priority(Part::Beside, true, None), None);

        let (null_ptr, zero_len) = selected_cpu_sets_arg(&[]);
        assert!(null_ptr.is_null());
        assert_eq!(zero_len, 0);

        let (tid, applied_priority, count_after_first, count_after_second) = std::thread::spawn(|| {
            keep_on_fast_cores("victory-submit");
            let c1 = ASKED.lock().unwrap_or_else(|e| e.into_inner()).len();
            keep_on_fast_cores("victory-submit");
            let c2 = ASKED.lock().unwrap_or_else(|e| e.into_inner()).len();
            // SAFETY: querying our own thread id and priority.
            let (tid, prio) = unsafe {
                (
                    windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                    windows_sys::Win32::System::Threading::GetThreadPriority(
                        windows_sys::Win32::System::Threading::GetCurrentThread(),
                    ),
                )
            };
            (tid, prio, c1, c2)
        })
        .join()
        .unwrap();
        let asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(asked.iter().filter(|(id, _, _)| *id == tid).count(), 1);
        assert_eq!(count_after_second, count_after_first);
        assert_eq!(applied_priority, priority_of(Part::Lane, lane_priority()));
    }
}
