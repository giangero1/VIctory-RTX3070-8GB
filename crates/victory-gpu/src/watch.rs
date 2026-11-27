//! Which title memory the title wrote since a host copy took it (decision
//! 0007, "Copies of title memory"). The runtime reserves title GPU memory
//! with write watching (`victory-hle` xmem), so the kernel keeps a dirty bit
//! per 4 KiB page; asking for a range's written pages also clears them. Host
//! copies of the same memory can overlap (nested buffers, textures in
//! buffers), so what one asks is kept here for the others: a journal of
//! each page's last write, numbered by the asking.
//!
//! Physical-page views (xmem's sections) cannot be write-watched. There a
//! copy leaves each 64 KiB block it took read-only, and our vectored handler
//! takes the first write to it: it notes the block as written and gives the
//! write access back. The runtime tells us when it maps or unmaps views
//! ([`title_memory_remapped`]), which resets their protection. Blocks found
//! wholly uncommitted are skipped while they remain so; one query can
//! confirm a whole region, including ordinary reservations between views.
//!
//! Writes into physical pages through another view are seen too: the
//! runtime tells us the views of the pages it wrote itself ([`writing`],
//! xmem's `write_physical` and DirectStorage's page destinations), and a
//! write by the title through any view of a guarded page faults like one
//! at the guarded address (the guard makes every view of the page
//! read-only, [`open`] gives them all back; not a page of more than
//! [`MANY_VIEWS`] views). A
//! system call writing into a guarded block fails (none is known to).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock, RwLock};

/// The unit tracked and copied: 64 KiB, the console's page (the kernel's
/// 4 KiB pages fold into it). Finer units made the checks of the world's
/// big buffers cost more than the copies they saved.
pub(crate) const PAGE: usize = 64 << 10;
/// The kernel's page, the unit of its answers.
const KERNEL_PAGE: usize = 4096;

/// A title-memory range whose changed pages another subsystem needs to read.
pub(crate) struct Tracked {
    start: usize,
    end: usize,
    seen: Mutex<BTreeMap<usize, u64>>,
}

/// Tracks a runtime GPU-memory range, including physical-page views when
/// `views` is true. Other process memory is not tracked.
pub(crate) fn track(start: usize, len: usize, views: bool) -> Option<Tracked> {
    let end = start.checked_add(len)?;
    if len == 0 || writes(start, end, views).is_none() {
        return None;
    }
    Some(Tracked {
        start,
        end,
        seen: Mutex::default(),
    })
}

/// The parts of a page.
const PARTS: usize = PAGE / KERNEL_PAGE;
/// All of them.
const WHOLE: u16 = u16::MAX;

/// Whether the parts of a page that the kernel names are kept, and a refresh
/// copies those (`VICTORY_PAGE_PARTS=0`: the 64 KiB page, as before).
fn parts_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PAGE_PARTS").is_none_or(|v| v != "0"))
}

/// Whether `Tracked::take` and `Shadow::copy_stale` take only the 4 KiB parts
/// written since (`VICTORY_TAKE_PARTS=0`: whole 64 KiB pages).
pub(crate) fn take_parts() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TAKE_PARTS").is_none_or(|v| v != "0"))
}

/// Pages `[first, last)` held in [`ASKING`] until dropped so two concurrent
/// kernel write-watch resets never race on overlapping pages.
/// Lock order: ALWAYS taken before [`JOURNAL`] or [`GUARDS`], never under them.
static ASKING: (Mutex<Vec<(usize, usize)>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

struct Asking(usize, usize);

impl Asking {
    fn hold(first: usize, last: usize) -> Asking {
        let mut held = ASKING.0.lock().unwrap_or_else(|e| e.into_inner());
        while held.iter().any(|&(a, b)| a < last && first < b) {
            held = ASKING.1.wait(held).unwrap_or_else(|e| e.into_inner());
        }
        held.push((first, last));
        Asking(first, last)
    }

    fn hold_all() -> Asking {
        Asking::hold(0, usize::MAX)
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        let mut held = ASKING.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = held.iter().rposition(|&r| r == (self.0, self.1)) {
            held.swap_remove(pos);
        }
        drop(held);
        ASKING.1.notify_all();
    }
}

/// Folds raw kernel 4 KiB addresses from `found` into `(64 KiB page, part mask)`.
fn fold_found(found: &[usize], mut emit: impl FnMut(usize, u16)) {
    let mut cur: Option<(usize, u16)> = None;
    for &addr in found {
        let page = addr / PAGE;
        let bit = 1u16 << ((addr % PAGE) / KERNEL_PAGE);
        match cur {
            Some((p, m)) if p == page => cur = Some((p, m | bit)),
            Some((p, m)) => {
                emit(p, m);
                cur = Some((page, bit));
            }
            None => cur = Some((page, bit)),
        }
    }
    if let Some((p, m)) = cur {
        emit(p, m);
    }
}

/// Sharded page-journal partition parameters (`SHARDS = 64`, `64 MiB` per shard span).
const SHARD_SHIFT: u32 = 10;
const SHARDS: usize = 64;

fn shard_of(page: usize) -> usize {
    (page >> SHARD_SHIFT) % SHARDS
}

fn shards_of(first: usize, last: usize) -> u64 {
    if first >= last {
        return 0;
    }
    let (a, b) = (first >> SHARD_SHIFT, (last - 1) >> SHARD_SHIFT);
    if b - a + 1 >= SHARDS {
        return u64::MAX;
    }
    (a..=b).fold(0, |m, piece| m | (1u64 << (piece % SHARDS)))
}

fn shards_of_pages(pages: impl IntoIterator<Item = usize>) -> u64 {
    pages.into_iter().fold(0, |m, page| m | (1u64 << shard_of(page)))
}

fn pieces(first: usize, last: usize) -> Option<Vec<(usize, usize)>> {
    if first >= last {
        return Some(Vec::new());
    }
    let (a, b) = (first >> SHARD_SHIFT, (last - 1) >> SHARD_SHIFT);
    if b - a >= 4 * SHARDS {
        return None;
    }
    Some(
        (a..=b)
            .map(|piece| (first.max(piece << SHARD_SHIFT), last.min((piece + 1) << SHARD_SHIFT)))
            .collect(),
    )
}

struct Shard {
    /// Page number -> the asking that last found it written.
    written: BTreeMap<usize, u64>,
    /// Per-4 KiB part asking numbers ([`KERNEL_PAGE`]) where tracked ([`parts_on`]).
    parts: BTreeMap<usize, [u64; PARTS]>,
}

impl Shard {
    const fn new() -> Shard {
        Shard {
            written: BTreeMap::new(),
            parts: BTreeMap::new(),
        }
    }

    /// Page `page` was found written by asking `now`: the parts in `parts`
    /// (a bit each). Monotonic under concurrent shared writers (`port_journal`):
    /// notes only move upward.
    fn note(&mut self, page: usize, parts: u16, now: u64) -> u64 {
        let before = self.written.get(&page).copied().unwrap_or(0);
        self.written.insert(page, before.max(now));
        if parts == WHOLE || !parts_on() {
            if now >= before {
                self.parts.remove(&page);
            } else if let Some(all) = self.parts.get_mut(&page) {
                all.iter_mut().for_each(|at| *at = (*at).max(now));
            }
            return before;
        }
        let all = self.parts.entry(page).or_insert([before; PARTS]);
        for (k, at) in all.iter_mut().enumerate() {
            if parts >> k & 1 != 0 {
                *at = (*at).max(now);
            }
        }
        before
    }

    /// The parts of `page` written by an asking after `taken`.
    fn parts_since(&self, page: usize, taken: u64) -> u16 {
        match self.parts.get(&page) {
            Some(all) => all
                .iter()
                .enumerate()
                .filter(|(_, at)| **at > taken)
                .fold(0, |m, (k, _)| m | (1 << k)),
            None => WHOLE,
        }
    }
}

struct Notes([RwLock<Shard>; SHARDS]);

impl Notes {
    const fn new() -> Notes {
        Notes([const { RwLock::new(Shard::new()) }; SHARDS])
    }

    fn shard_mut(&mut self, page: usize) -> &mut Shard {
        self.0[shard_of(page)]
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn read(&self, shard: usize) -> std::sync::RwLockReadGuard<'_, Shard> {
        if let Ok(s) = self.0[shard].try_read() {
            return s;
        }
        let began = std::time::Instant::now();
        let s = self.0[shard].read().unwrap_or_else(|e| e.into_inner());
        port7_waited(P7_PART_WAITS, began);
        s
    }

    fn note(&mut self, page: usize, parts: u16, now: u64) -> u64 {
        self.shard_mut(page).note(page, parts, now)
    }

    fn parts_since(&self, page: usize, taken: u64) -> u16 {
        self.read(shard_of(page)).parts_since(page, taken)
    }

    fn range_into(&self, first: usize, last: usize, out: &mut Vec<(usize, u64)>) {
        match pieces(first, last) {
            Some(ps) => {
                for (from, to) in ps {
                    let s = self.read(shard_of(from));
                    out.extend(s.written.range(from..to).map(|(&p, &w)| (p, w)));
                }
            }
            None => {
                let start = out.len();
                for shard in 0..SHARDS {
                    out.extend(
                        self.read(shard)
                            .written
                            .range(first..last)
                            .map(|(&p, &w)| (p, w)),
                    );
                }
                out[start..].sort_unstable();
            }
        }
    }

    #[cfg(test)]
    fn range(&self, first: usize, last: usize) -> Vec<(usize, u64)> {
        let mut out = Vec::new();
        self.range_into(first, last, &mut out);
        out
    }

    #[cfg(test)]
    fn forget_pages(&self, first: usize, last: usize) {
        for page in first..last {
            let mut s = self.0[shard_of(page)].write().unwrap_or_else(|e| e.into_inner());
            s.written.remove(&page);
            s.parts.remove(&page);
        }
    }

    fn hold(&self, shards: u64, write: bool) -> HeldShards<'_> {
        let mut held = HeldShards {
            shards,
            read: Vec::new(),
            write: Vec::new(),
        };
        let mut m = shards;
        while m != 0 {
            let shard = m.trailing_zeros() as usize;
            m &= m - 1;
            let lock = &self.0[shard];
            if write {
                let guard = match lock.try_write() {
                    Ok(g) => g,
                    Err(_) => {
                        let began = std::time::Instant::now();
                        let g = lock.write().unwrap_or_else(|e| e.into_inner());
                        port7_waited(P7_PART_WAITS, began);
                        g
                    }
                };
                held.write.push(guard);
            } else {
                held.read.push(self.read(shard));
            }
        }
        held
    }
}

struct HeldShards<'a> {
    shards: u64,
    read: Vec<std::sync::RwLockReadGuard<'a, Shard>>,
    write: Vec<std::sync::RwLockWriteGuard<'a, Shard>>,
}

impl HeldShards<'_> {
    fn place(&self, page: usize) -> usize {
        let shard = shard_of(page);
        assert!(
            self.shards >> shard & 1 != 0,
            "page {page:#x}: its part is not held"
        );
        (self.shards & ((1u64 << shard) - 1)).count_ones() as usize
    }

    fn shard(&self, page: usize) -> &Shard {
        let at = self.place(page);
        if self.write.is_empty() {
            &self.read[at]
        } else {
            &self.write[at]
        }
    }

    fn note(&mut self, page: usize, parts: u16, now: u64) -> u64 {
        let at = self.place(page);
        self.write[at].note(page, parts, now)
    }

    fn range_into(&self, first: usize, last: usize, out: &mut Vec<(usize, u64)>) {
        match pieces(first, last) {
            Some(ps) => {
                for (from, to) in ps {
                    out.extend(
                        self.shard(from)
                            .written
                            .range(from..to)
                            .map(|(&p, &w)| (p, w)),
                    );
                }
            }
            None => {
                let start = out.len();
                if self.write.is_empty() {
                    for s in &self.read {
                        out.extend(s.written.range(first..last).map(|(&p, &w)| (p, w)));
                    }
                } else {
                    for s in &self.write {
                        out.extend(s.written.range(first..last).map(|(&p, &w)| (p, w)));
                    }
                }
                out[start..].sort_unstable();
            }
        }
    }

    #[cfg(test)]
    fn range(&self, first: usize, last: usize) -> Vec<(usize, u64)> {
        let mut out = Vec::new();
        self.range_into(first, last, &mut out);
        out
    }
}

struct Journal {
    /// Per-page notes partitioned into 64 independently locked shards.
    notes: Notes,
    /// Page ranges asked ahead for a submission's refreshes ([`ask_ahead`])
    /// and the asking that did: `writes` answers for a range inside one
    /// from the journal, without another kernel call.
    ahead: Vec<(usize, usize)>,
    ahead_asked: u64,
    /// The ahead asking stands for a whole submission ([`ask_once`]): no
    /// other ahead asking is made, and `ahead` stays, until
    /// [`ask_once_end`].
    kept: bool,
}

static ASKED: AtomicU64 = AtomicU64::new(0);

fn next_asking() -> u64 {
    ASKED.fetch_add(1, Ordering::Relaxed) + 1
}

/// Port 7 (`VICTORY_PORT_JOURNAL=1`, off by default): sharded page-journal locks.
pub(crate) fn port_journal() -> bool {
    #[cfg(test)]
    if PORT_JOURNAL_IN_TEST.get() {
        return true;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_PORT_JOURNAL").is_ok_and(|v| v.trim() == "1"))
}

#[cfg(test)]
thread_local! {
    pub(crate) static PORT_JOURNAL_IN_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

static PORT7: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];
const P7_ALONE: usize = 0;
const P7_ALONE_WAITS: usize = 1;
const P7_READ_WAITS: usize = 3;
const P7_SKIPPED: usize = 5;
const P7_SHARED_NOTES: usize = 6;
const P7_PART_WAITS: usize = 7;
// slot 9 is P7_PART_WAITS_NS

fn port7_count(what: usize, n: u64) {
    PORT7[what].fetch_add(n, Ordering::Relaxed);
}

fn port7_waited(what: usize, began: std::time::Instant) {
    let ns = began.elapsed().as_nanos() as u64;
    port7_count(what, 1);
    port7_count(what + 1, ns);
}

pub(crate) fn port_journal_line(frames: f64) {
    let s: Vec<f64> = PORT7
        .iter()
        .map(|c| c.swap(0, Ordering::Relaxed) as f64)
        .collect();
    if !port_journal() {
        return;
    }
    let f = frames.max(1.0);
    tracing::info!(
        "renderer port 7 (VICTORY_PORT_JOURNAL=1) per frame: journal waits alone {:.1} ({:.2} ms) of {:.1}, shared {:.1} ({:.2} ms); {:.1} takings alone skipped, {:.1} shared notings, {:.1} shard waits ({:.2} ms)",
        s[P7_ALONE_WAITS] / f,
        s[P7_ALONE_WAITS + 1] / 1e6 / f,
        s[P7_ALONE] / f,
        s[P7_READ_WAITS] / f,
        s[P7_READ_WAITS + 1] / 1e6 / f,
        s[P7_SKIPPED] / f,
        s[P7_SHARED_NOTES] / f,
        s[P7_PART_WAITS] / f,
        s[P7_PART_WAITS + 1] / 1e6 / f,
    );
}

/// Of the pages of a copy that were written after it took them (page number,
/// the asking it took the page at): the parts to take again, a bit for each
/// 4 KiB, in the same order.
pub(crate) fn parts_written(pages: &[(usize, u64)]) -> Vec<u16> {
    if !take_parts() || pages.is_empty() {
        return vec![WHOLE; pages.len()];
    }
    let j = journal();
    pages
        .iter()
        .map(|&(page, taken)| j.notes.parts_since(page, taken))
        .collect()
}

static JOURNAL: RwLock<Journal> = RwLock::new(Journal {
    notes: Notes::new(),
    ahead: Vec::new(),
    ahead_asked: 0,
    kept: false,
});

fn journal() -> std::sync::RwLockReadGuard<'static, Journal> {
    if let Ok(j) = JOURNAL.try_read() {
        return j;
    }
    let began = std::time::Instant::now();
    let j = waited(1, || JOURNAL.read().unwrap_or_else(|e| e.into_inner()));
    port7_waited(P7_READ_WAITS, began);
    j
}

fn journal_mut() -> std::sync::RwLockWriteGuard<'static, Journal> {
    port7_count(P7_ALONE, 1);
    if let Ok(j) = JOURNAL.try_write() {
        return j;
    }
    let began = std::time::Instant::now();
    let j = waited(1, || JOURNAL.write().unwrap_or_else(|e| e.into_inner()));
    port7_waited(P7_ALONE_WAITS, began);
    j
}

thread_local! {
    /// Per-thread scratch buffer for `GetWriteWatch` output so shared askings allocate at most once.
    static FOUND_SCRATCH: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

fn note_shared(pages: &[(usize, u16)]) -> u64 {
    let j = journal();
    let mut held = j
        .notes
        .hold(shards_of_pages(pages.iter().map(|&(p, _)| p)), true);
    let now = next_asking();
    for &(page, parts) in pages {
        held.note(page, parts, now);
    }
    port7_count(P7_SHARED_NOTES, 1);
    now
}

/// Ranges of one submission closer than this are asked about together:
/// walking the pages between them costs less than another kernel call (a
/// call that resets written pages costs 30-70 microseconds whatever the
/// range).
const AHEAD_GAP: usize = (8 << 20) / PAGE;
/// The most one asking covers (its answer needs 8 bytes per 4 KiB page).
const AHEAD_MAX: usize = (1 << 30) / PAGE;

/// Asks the kernel about many ranges `(start, end)` at once, before the
/// [`writes`] of each: ranges close together are one asking, and `writes`
/// then answers from the journal until [`ask_ahead_done`].
pub(crate) fn ask_ahead(ranges: &[(usize, usize)]) {
    let mut pieces: Vec<(usize, usize)> = ranges
        .iter()
        .filter(|r| r.0 < r.1)
        .map(|&(start, end)| (start / PAGE, end.div_ceil(PAGE)))
        .collect();
    if pieces.len() < 2 {
        return;
    }
    pieces.sort_unstable();
    let _all = Asking::hold_all();
    if journal().kept {
        return;
    }
    #[cfg(feature = "diagnostics")]
    let all = pieces.len();
    pieces.retain(|&(first, _)| !known_view(first * PAGE));
    #[cfg(feature = "diagnostics")]
    AHEAD_VIEWS.fetch_add((all - pieces.len()) as u64, Ordering::Relaxed);
    let mut ahead = Vec::new();
    let mut found_pages = Vec::new();
    let mut i = 0;
    while i < pieces.len() {
        let first = pieces[i].0;
        let mut last = pieces[i].1;
        let mut k = i + 1;
        while k < pieces.len()
            && pieces[k].0 <= last + AHEAD_GAP
            && last.max(pieces[k].1) - first <= AHEAD_MAX
        {
            last = last.max(pieces[k].1);
            k += 1;
        }
        ask_run_collect(&pieces[i..k], &mut ahead, &mut found_pages);
        i = k;
    }
    if port_journal() {
        let now = note_shared(&found_pages);
        let mut j = journal_mut();
        if !j.kept {
            j.ahead_asked = now;
            j.ahead = ahead;
        }
    } else {
        let mut j = journal_mut();
        if !j.kept {
            let now = next_asking();
            j.ahead_asked = now;
            j.ahead = ahead;
            for (page, parts) in found_pages {
                j.notes.note(page, parts, now);
            }
        }
    }
}

/// Since the last frame line: the kernel askings that took a millisecond
/// or more, their microseconds, and the longest asking's.
#[cfg(feature = "diagnostics")]
static SLOW: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

#[cfg(feature = "diagnostics")]
fn slow(us: u64) {
    if us >= 1000 {
        SLOW[0].fetch_add(1, Ordering::Relaxed);
        SLOW[1].fetch_add(us, Ordering::Relaxed);
    }
    SLOW[2].fetch_max(us, Ordering::Relaxed);
}

#[cfg(feature = "diagnostics")]
pub(crate) static AHEAD_VIEWS: AtomicU64 = AtomicU64::new(0);

#[cfg(feature = "diagnostics")]
pub(crate) fn slow_asks() -> [u64; 3] {
    [0, 1, 2].map(|i| SLOW[i].swap(0, Ordering::Relaxed))
}

/// The submission's refreshes are done: `writes` asks the kernel again.
pub(crate) fn ask_ahead_done() {
    if port_journal() {
        let j = journal();
        if j.kept || j.ahead.is_empty() {
            port7_count(P7_SKIPPED, 1);
            return;
        }
    }
    let mut j = journal_mut();
    if !j.kept {
        j.ahead.clear();
    }
}

/// Whether a submission asks the kernel once, before its first refresh,
/// about every range its lists refresh (`VICTORY_ASK_ONCE=1`; on by default).
pub(crate) fn once() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_ASK_ONCE").is_none_or(|v| v != "0"))
}

/// With [`once`]: asks about `ranges` (everything a submission's lists
/// refresh) as [`ask_ahead`] does, and lets that asking stand until
/// [`ask_once_end`].
pub(crate) fn ask_once(ranges: &[(usize, usize)]) {
    if !once() {
        return;
    }
    ask_once_end();
    ask_ahead(ranges);
    let _all = Asking::hold_all();
    let mut ahead = journal().ahead.clone();
    let mut extra_pages = Vec::new();
    for &(start, end) in ranges {
        if start >= end {
            continue;
        }
        if known_view(start) {
            #[cfg(feature = "diagnostics")]
            AHEAD_VIEWS.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        let (first, last) = (start / PAGE, end.div_ceil(PAGE));
        if !ahead.iter().any(|&(a, b)| a <= first && last <= b)
            && ask_kernel_collect(first, last, &mut extra_pages)
        {
            ahead.push((first, last));
        }
    }
    if port_journal() {
        let now = if extra_pages.is_empty() && !ahead.is_empty() {
            0
        } else {
            note_shared(&extra_pages)
        };
        let mut j = journal_mut();
        if now != 0 {
            j.ahead_asked = now;
        } else if j.ahead.is_empty() {
            j.ahead_asked = next_asking();
        }
        j.ahead = ahead;
        j.kept = !j.ahead.is_empty();
    } else {
        let mut j = journal_mut();
        let now = if !extra_pages.is_empty() || j.ahead.is_empty() {
            let now = next_asking();
            j.ahead_asked = now;
            now
        } else {
            j.ahead_asked
        };
        for (page, parts) in extra_pages {
            j.notes.note(page, parts, now);
        }
        j.ahead = ahead;
        j.kept = !j.ahead.is_empty();
    }
}

/// The submission's one asking stands no longer: its refreshes are done,
/// or title memory was written in a way the journal was not told.
pub(crate) fn ask_once_end() {
    if port_journal() && !journal().kept {
        port7_count(P7_SKIPPED, 1);
        return;
    }
    let mut j = journal_mut();
    if j.kept {
        j.kept = false;
        j.ahead.clear();
    }
}

/// We wrote title memory `[at, at + len)` while a submission's one asking
/// stands (the title's buffer copies, done at submission): its pages count
/// as written after that asking, so the refreshes that follow copy them.
pub(crate) fn wrote(at: usize, len: usize) {
    if port_journal() && (len == 0 || !journal().kept) {
        port7_count(P7_SKIPPED, 1);
        return;
    }
    let mut j = journal_mut();
    if !j.kept || len == 0 {
        return;
    }
    let now = next_asking();
    j.ahead_asked = now;
    for page in at / PAGE..at.saturating_add(len).div_ceil(PAGE) {
        j.notes.note(page, WHOLE, now);
    }
}

/// We wrote the 64 KiB page numbered `page` of title memory through a
/// view of our own (`crate::inplace::write_own`).
pub(crate) fn wrote_own(page: usize, others: &[usize]) -> (u64, u64) {
    let mut j = journal_mut();
    let j = &mut *j;
    let now = next_asking();
    if j.kept || !j.ahead.is_empty() {
        j.ahead_asked = now;
    }
    let before = j.notes.note(page, WHOLE, now);
    for &other in others {
        if other != page {
            j.notes.note(other, WHOLE, now);
        }
    }
    (before, now)
}

fn ask_run_collect(
    pieces: &[(usize, usize)],
    ahead: &mut Vec<(usize, usize)>,
    pages: &mut Vec<(usize, u16)>,
) {
    if pieces.len() < 2 {
        return;
    }
    let first = pieces[0].0;
    let last = pieces.iter().map(|p| p.1).max().unwrap_or(first);
    if ask_kernel_collect(first, last, pages) {
        ahead.push((first, last));
        return;
    }
    let (a, b) = pieces.split_at(pieces.len() / 2);
    ask_run_collect(a, ahead, pages);
    ask_run_collect(b, ahead, pages);
}

fn ask_kernel_collect(first: usize, last: usize, pages: &mut Vec<(usize, u16)>) -> bool {
    use windows_sys::Win32::System::Memory::GetWriteWatch;
    const WRITE_WATCH_FLAG_RESET: u32 = 1;
    let need = (last - first) * PAGE / KERNEL_PAGE;
    let mut count = need;
    #[cfg(feature = "diagnostics")]
    let started = std::time::Instant::now();
    let failed = FOUND_SCRATCH.with(|cell| {
        let mut buf = cell.borrow_mut();
        if buf.len() < count {
            buf.resize(count, 0);
        }
        let mut granularity = 0;
        // SAFETY: the answer buffer holds `count` entries.
        let status = unsafe {
            GetWriteWatch(
                WRITE_WATCH_FLAG_RESET,
                (first * PAGE) as *const _,
                (last - first) * PAGE,
                buf.as_mut_ptr().cast(),
                &mut count,
                &mut granularity,
            )
        };
        if status != 0 {
            return true;
        }
        fold_found(&buf[..count], |page, mask| pages.push((page, mask)));
        false
    });
    if failed {
        return false;
    }
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::Watches, 1);
        add(C::WatchUs, started.elapsed().as_micros() as u64);
        slow(started.elapsed().as_micros() as u64);
    }
    true
}

/// What [`writes`] would say of `[start, end)` from the journal alone, if
/// the range lies in one asked ahead ([`ask_ahead`], [`ask_once`]).
pub(crate) fn asked(start: usize, end: usize) -> Option<(u64, Vec<(usize, u64)>)> {
    if start >= end {
        return None;
    }
    let (first, last) = (start / PAGE, end.div_ceil(PAGE));
    let j = journal();
    j.ahead.iter().any(|&(a, b)| a <= first && last <= b).then(|| {
        let mut out = Vec::new();
        j.notes.range_into(first, last, &mut out);
        (j.ahead_asked, out)
    })
}

/// The pages of `[start, end)` (whole pages) as last written.
pub(crate) fn writes(start: usize, end: usize, guarded: bool) -> Option<(u64, Vec<(usize, u64)>)> {
    let mut written = Vec::new();
    writes_into(start, end, guarded, &mut written).map(|now| (now, written))
}

/// [`writes`] with the list put into `written` (emptied first) and the
/// asking's number returned.
pub(crate) fn writes_into(
    start: usize,
    end: usize,
    guarded: bool,
    written: &mut Vec<(usize, u64)>,
) -> Option<u64> {
    use windows_sys::Win32::System::Memory::GetWriteWatch;
    const WRITE_WATCH_FLAG_RESET: u32 = 1;
    written.clear();
    if start >= end {
        return Some(0);
    }
    let (first, last) = (start / PAGE, end.div_ceil(PAGE));
    {
        let j = journal();
        if j.ahead.iter().any(|&(a, b)| a <= first && last <= b) {
            j.notes.range_into(first, last, written);
            return Some(j.ahead_asked);
        }
    }
    // Non-overlapping askings run concurrently while overlapping ranges serialize
    // `GetWriteWatch(RESET)` + `Notes` updates without holding `JOURNAL` exclusively.
    let _range = Asking::hold(first, last);
    {
        let j = journal();
        if j.ahead.iter().any(|&(a, b)| a <= first && last <= b) {
            j.notes.range_into(first, last, written);
            return Some(j.ahead_asked);
        }
    }
    #[cfg(feature = "diagnostics")]
    let started = std::time::Instant::now();
    let later = guard_outside();
    let mut found_pages: Vec<(usize, u16)> = Vec::new();
    let mut arming = Arming::empty();
    let (_failed, guarded_pages) = if guarded
        && let Some((pages, armed)) = try_guard_if_known_later(first * PAGE, last * PAGE, later)
    {
        arming = armed;
        #[cfg(feature = "diagnostics")]
        {
            crate::copystat::add(crate::copystat::C::WatchKnownView, 1);
            crate::copystat::add(crate::copystat::C::GuardUs, started.elapsed().as_micros() as u64);
        }
        (true, pages)
    } else {
        let mut count = (last - first) * PAGE / KERNEL_PAGE;
        let failed = FOUND_SCRATCH.with(|cell| {
            let mut buf = cell.borrow_mut();
            if buf.len() < count {
                buf.resize(count, 0);
            }
            let mut granularity = 0;
            // SAFETY: the answer buffer holds `count` entries.
            let status = unsafe {
                GetWriteWatch(
                    WRITE_WATCH_FLAG_RESET,
                    (first * PAGE) as *const _,
                    (last - first) * PAGE,
                    buf.as_mut_ptr().cast(),
                    &mut count,
                    &mut granularity,
                )
            };
            if status == 0 {
                fold_found(&buf[..count], |page, mask| found_pages.push((page, mask)));
                false
            } else {
                true
            }
        });
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::WatchFailed, failed as u64);
        #[cfg(feature = "diagnostics")]
        if failed && guarded {
            failed_asking(first * PAGE, last * PAGE);
        }
        let guarded_pages = if failed {
            if !guarded {
                return None;
            }
            #[cfg(feature = "diagnostics")]
            let guarding = std::time::Instant::now();
            let res = guard_later(first * PAGE, last * PAGE, false, later);
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::GuardUs, guarding.elapsed().as_micros() as u64);
            let (pages, armed) = res?;
            arming = armed;
            pages
        } else {
            Vec::new()
        };
        (failed, guarded_pages)
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::Watches, 1);
        add(C::WatchUs, started.elapsed().as_micros() as u64);
        slow(started.elapsed().as_micros() as u64);
    }
    let now = if found_pages.is_empty() && guarded_pages.is_empty() {
        let j = journal();
        let held = j.notes.hold(shards_of(first, last), false);
        let now = next_asking();
        held.range_into(first, last, written);
        now
    } else if port_journal() {
        let shards = shards_of(first, last)
            | shards_of_pages(
                found_pages
                    .iter()
                    .map(|&(p, _)| p)
                    .chain(guarded_pages.iter().copied()),
            );
        let j = journal();
        let mut held = j.notes.hold(shards, true);
        let now = next_asking();
        for (page, parts) in found_pages {
            held.note(page, parts, now);
        }
        for page in guarded_pages {
            held.note(page, WHOLE, now);
        }
        port7_count(P7_SHARED_NOTES, 1);
        held.range_into(first, last, written);
        now
    } else {
        let mut j = journal_mut();
        let now = next_asking();
        for (page, parts) in found_pages {
            j.notes.note(page, parts, now);
        }
        for page in guarded_pages {
            j.notes.note(page, WHOLE, now);
        }
        j.notes.range_into(first, last, written);
        now
    };
    // Make newly guarded blocks read-only outside BOTH journal and guard locks.
    arming.finish();
    Some(now)
}

/// Diagnostics: one in 2,048 of the askings the kernel's write watch
/// refused for memory the guards did not know (some 200 a frame in the
/// first rooms, each followed by a question to Windows about the memory):
/// what the memory is and what the guards hold of its first block.
#[cfg(feature = "diagnostics")]
fn failed_asking(start: usize, end: usize) {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 2048 != 0 {
        return;
    }
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { VirtualQuery(start as *const _, &mut info, size_of_val(&info)) };
    let (protected, clean, absent, viewed, aliased) = {
        let g = guards();
        let b = start / BLOCK;
        (g.protected.contains(b), g.clean.contains(b), g.absent.contains(b), g.viewed.contains(b), g.aliased.contains(b))
    };
    tracing::info!(
        "a failed write-watch asking (one in 2048): {start:#x}+{:#x}; Windows says (answered {n}): base {:#x} region {:#x} state {:#x} type {:#x} protect {:#x} allocation protect {:#x}; \
         the guards of its first block: protected {protected} clean {clean} absent {absent} viewed {viewed} aliased {aliased}; is a view: {}",
        end - start,
        info.BaseAddress as usize,
        info.RegionSize,
        info.State,
        info.Type,
        info.Protect,
        info.AllocationProtect,
        is_view(start, end)
    );
}

impl Tracked {
    /// Takes changed pages of `[from, to)`, cut to the tracked range. A
    /// partial page stays changed so a later take can read its other bytes.
    pub(crate) fn take(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let (from, to) = (from.max(self.start), to.min(self.end));
        if from >= to {
            return Vec::new();
        }
        let Some((_, pages)) = writes(from, to, true) else {
            return Vec::new();
        };
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        let mut new: Vec<(usize, u64)> = Vec::new();
        for (page, write) in pages {
            let last = seen.get(&page).copied();
            if last.is_some_and(|last| last >= write) || (page * PAGE).max(from) >= ((page + 1) * PAGE).min(to) {
                continue;
            }
            // Keep partial pages dirty: the caller has not taken the rest.
            if (page * PAGE).max(self.start) >= from
                && ((page + 1) * PAGE).min(self.end) <= to
            {
                seen.insert(page, write);
            }
            new.push((page, last.unwrap_or(0)));
        }
        drop(seen);
        let parts = parts_written(&new);
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for (&(page, last), &parts) in new.iter().zip(&parts) {
            let mut parts = if last == 0 { WHOLE } else { parts };
            while parts != 0 {
                let first = parts.trailing_zeros() as usize;
                let past = first + (!(parts >> first)).trailing_zeros() as usize;
                parts &= if past >= PARTS { 0 } else { u16::MAX << past };
                let (start, end) = ((page * PAGE + first * KERNEL_PAGE).max(from), (page * PAGE + past.min(PARTS) * KERNEL_PAGE).min(to));
                if start >= end {
                    continue;
                }
                match ranges.last_mut() {
                    Some((_, last)) if *last == start => *last = end,
                    _ => ranges.push((start, end)),
                }
            }
        }
        ranges
    }
}

/// Guarded blocks of view memory.
const BLOCK: usize = PAGE;

/// Whether the view-asking debug overrides (`VICTORY_VIEW_ASK=1` or
/// `VICTORY_GUARD_ASK=1`) force probing the kernel even for known views.
fn force_view_ask() -> bool {
    static ASK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASK.get_or_init(|| {
        ["VICTORY_VIEW_ASK", "VICTORY_GUARD_ASK"]
            .iter()
            .any(|n| std::env::var_os(n).is_some_and(|v| v == "1"))
    })
}

/// Whether the block holding `start` is view memory the guards already
/// hold (read-only by our hand, or noted absent): asking the kernel's write
/// watch about it can only fail. `VICTORY_VIEW_ASK=1` (or
/// `VICTORY_GUARD_ASK=1`) asks the kernel anyway, as before.
fn known_view(start: usize) -> bool {
    if force_view_ask() {
        return false;
    }
    let g = guards();
    g.is_known_view_block(start / BLOCK)
}

/// Disjoint coalesced half-open block intervals `[start, end)`, stored as
/// `start -> end` with invariant `start < end` and `prev.end < next.start`.
/// Keeps membership, range-cover, skip-ahead, and range-removal operations
/// `O(log K)` in the number of contiguous runs rather than `O(blocks)`.
struct BlockSet(BTreeMap<usize, usize>);

impl BlockSet {
    const fn new() -> Self {
        Self(BTreeMap::new())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn contains(&self, block: usize) -> bool {
        self.0.range(..=block).next_back().is_some_and(|(_, &end)| block < end)
    }

    /// True if every block in `[from, to)` is contained in a single coalesced run.
    fn covers(&self, from: usize, to: usize) -> bool {
        from < to && self.0.range(..=from).next_back().is_some_and(|(_, &end)| end >= to)
    }

    /// If `block` is present, returns the exclusive end of its contiguous run.
    fn run_end_at(&self, block: usize) -> Option<usize> {
        self.0
            .range(..=block)
            .next_back()
            .and_then(|(_, &end)| (block < end).then_some(end))
    }

    /// Start of the first interval strictly after `block` (or at `>= block` if
    /// `block` is not inside an interval).
    fn next_start_from(&self, block: usize) -> Option<usize> {
        self.0.range(block..).next().map(|(&start, _)| start)
    }

    /// Total number of blocks in `[from, to)` present in this set.
    fn count_in(&self, from: usize, to: usize) -> usize {
        if from >= to {
            return 0;
        }
        let mut total = 0usize;
        if let Some((_, &end)) = self.0.range(..from).next_back()
            && end > from
        {
            total += end.min(to) - from;
        }
        for (&start, &end) in self.0.range(from..to) {
            total += end.min(to) - start;
        }
        total
    }

    #[cfg(test)]
    fn insert(&mut self, block: usize) {
        if let Some(next) = block.checked_add(1) {
            self.insert_range(block, next);
        }
    }

    fn insert_range(&mut self, mut from: usize, mut to: usize) {
        if from >= to {
            return;
        }
        if let Some((&prev_start, &prev_end)) = self.0.range(..=from).next_back()
            && prev_end >= from
        {
            if prev_end >= to {
                return;
            }
            from = prev_start;
            to = to.max(prev_end);
        }
        while let Some((&s, &e)) = self.0.range(from..=to).next() {
            self.0.remove(&s);
            if e > to {
                to = e;
            }
        }
        self.0.insert(from, to);
    }

    fn insert_sorted_blocks(&mut self, blocks: &[usize]) {
        let mut i = 0;
        while i < blocks.len() {
            let start = blocks[i];
            let mut end = start.saturating_add(1);
            i += 1;
            while i < blocks.len() && blocks[i] <= end {
                if blocks[i] == end {
                    end = end.saturating_add(1);
                }
                i += 1;
            }
            self.insert_range(start, end);
        }
    }

    /// Removes a single `block`; returns true if it was present.
    fn remove(&mut self, block: usize) -> bool {
        let Some((&s, &e)) = self.0.range(..=block).next_back() else {
            return false;
        };
        if block >= e {
            return false;
        }
        let next = block + 1;
        if s == block {
            self.0.remove(&s);
            if next < e {
                self.0.insert(next, e);
            }
        } else {
            self.0.insert(s, block);
            if next < e {
                self.0.insert(next, e);
            }
        }
        true
    }

    fn remove_range(&mut self, from: usize, to: usize) {
        if from >= to {
            return;
        }
        if let Some((&s, &e)) = self.0.range(..from).next_back()
            && e > from
        {
            self.0.insert(s, from);
            if e > to {
                self.0.insert(to, e);
                return;
            }
        }
        while let Some((&s, &e)) = self.0.range(from..to).next() {
            self.0.remove(&s);
            if e > to {
                self.0.insert(to, e);
                break;
            }
        }
    }

    /// Removes all blocks in `[from, to)` and returns the removed sub-intervals
    /// in ascending order.
    fn take_range(&mut self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let mut taken = Vec::new();
        if from >= to {
            return taken;
        }
        if let Some((&s, &e)) = self.0.range(..from).next_back()
            && e > from
        {
            self.0.insert(s, from);
            let cut_end = e.min(to);
            taken.push((from, cut_end));
            if e > to {
                self.0.insert(to, e);
                return taken;
            }
        }
        while let Some((&s, &e)) = self.0.range(from..to).next() {
            self.0.remove(&s);
            let cut_end = e.min(to);
            taken.push((s, cut_end));
            if e > to {
                self.0.insert(to, e);
                break;
            }
        }
        taken
    }

    /// Slices in this set belonging to 64-block word `turn (mod every)`.
    fn word_slices(&self, every: usize, turn: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (&start, &end) in &self.0 {
            let first_word = start / 64;
            let last_word = (end - 1) / 64;
            let rem = first_word % every;
            let mut w = first_word + if rem <= turn { turn - rem } else { every - rem + turn };
            while w <= last_word {
                let s = (w * 64).max(start);
                let e = ((w + 1) * 64).min(end);
                if s < e {
                    out.push((s, e));
                }
                w += every;
            }
        }
        out
    }
}

/// A set of blocks, a bit each, 64 to a word, the words by their number.
/// Kept for `due_bits` and bitset parity tests.
#[cfg_attr(not(test), allow(dead_code))]
struct Blocks(BTreeMap<usize, u64>);

#[cfg_attr(not(test), allow(dead_code))]
impl Blocks {
    const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// The bits of `range`'s blocks in word `word`.
    fn mask(word: usize, range: &std::ops::Range<usize>) -> u64 {
        let low = word * 64;
        let (from, to) = (range.start.max(low), range.end.min(low + 64));
        if from >= to {
            return 0;
        }
        (u64::MAX >> (64 - (to - from))) << (from - low)
    }

    fn insert(&mut self, block: usize) {
        *self.0.entry(block / 64).or_insert(0) |= 1 << (block % 64);
    }

    fn remove(&mut self, block: usize) {
        if let Some(bits) = self.0.get_mut(&(block / 64)) {
            *bits &= !(1 << (block % 64));
            if *bits == 0 {
                self.0.remove(&(block / 64));
            }
        }
    }

    fn extend(&mut self, range: std::ops::Range<usize>) {
        if range.is_empty() {
            return;
        }
        for word in range.start / 64..=(range.end - 1) / 64 {
            *self.0.entry(word).or_insert(0) |= Self::mask(word, &range);
        }
    }

    /// Whether every block of `range` is in the set.
    fn holds(&self, range: std::ops::Range<usize>) -> bool {
        if range.is_empty() {
            return true;
        }
        let (first, last) = (range.start / 64, (range.end - 1) / 64);
        let mut words = self.0.range(first..=last);
        (first..=last).all(|word| {
            let mask = Self::mask(word, &range);
            words.next().is_some_and(|(&at, &bits)| at == word && bits & mask == mask)
        })
    }

    /// The set's blocks in `range`, in order.
    fn range(&self, range: std::ops::Range<usize>) -> impl Iterator<Item = usize> + '_ {
        let first = range.start / 64;
        let last = (range.end.max(range.start + 1) - 1) / 64;
        self.0.range(first..=last).flat_map(move |(&word, &bits)| {
            let mut left = bits & Self::mask(word, &range);
            std::iter::from_fn(move || {
                (left != 0).then(|| {
                    let bit = left.trailing_zeros() as usize;
                    left &= left - 1;
                    word * 64 + bit
                })
            })
        })
    }
}

struct Guards {
    /// Blocks we made read-only.
    protected: BlockSet,
    /// Of those, the ones not written since a copy took them (and with
    /// [`holes_level`] 2, uncommitted holes until due/changed).
    clean: BlockSet,
    /// Blocks already copied as zeros. While they remain wholly uncommitted,
    /// the copy can skip hundreds of MB of failing kernel reads per world frame.
    absent: BlockSet,
    /// Subset of `absent` confirmed to lie in `MEM_RESERVE_PLACEHOLDER`
    /// reservations, where pages can only appear through runtime remaps
    /// ([`title_memory_remapped`]).
    placeholder_absent: BlockSet,
    /// Blocks whose physical page was guarded together with its other views
    /// (those views' blocks are in it too): a write to one opens them all.
    /// A write range can be huge (`fread`), so only these are looked up.
    aliased: BlockSet,
    /// With [`view_known`]: blocks made read-only at least once since the
    /// runtime last mapped or unmapped them. They are view memory whether
    /// their guard stands now or a write has opened it.
    viewed: BlockSet,
    /// With [`holes_level`] 1 and 2: runs of uncommitted blocks as Windows
    /// described them in frame `holes_frame`, first block to end.
    holes: BTreeMap<usize, usize>,
    holes_frame: u64,
    /// With [`holes_level`] 2: the frame whose share of the holes was last
    /// made due ([`holes_due`]).
    due_frame: u64,
    /// With [`views_recheck`]: the frame whose share of the clean guarded
    /// blocks was last made due ([`views_due`]).
    views_frame: u64,
    /// Blocks noted read-only and clean whose `VirtualProtect(..., PAGE_READONLY)`
    /// an asking is completing outside the lock (`VICTORY_GUARD_OUTSIDE`).
    arming: BlockSet,
    /// Blocks in `arming` that an opening or remap touched meanwhile: restored
    /// to writable after `Arming::arm` finishes.
    disturbed: BlockSet,
}

impl Guards {
    fn is_known_view_block(&self, block: usize) -> bool {
        self.protected.contains(block)
            || self.absent.contains(block)
            || (view_known() && self.viewed.contains(block))
    }
}

/// Whether a block once guarded stays known as view memory while its
/// guard is open (`VICTORY_VIEW_KNOWN=1`; off by default).
///
/// A range whose first block the title wrote since the last check has
/// that block neither read-only nor noted absent, so nothing says it is a
/// view: the kernel's write watch is asked and fails, and then Windows is
/// asked what the memory is (`is_view`), a walk of the page tables to the
/// end of the pages that share the first one's state. In runs 222 and 225
/// that was 338-450 failed askings a frame and 6.5-7.8 ms a frame of the
/// submitting thread in `VirtualQuery`. With the switch the block is
/// remembered from the time it was first made read-only until the runtime
/// maps or unmaps it ([`title_memory_remapped`]).
///
/// `VICTORY_VIEW_KNOWN=alt`: twenty seconds with, twenty without, in turn,
/// each change said in the log, for measuring it in one scene. (Blocks
/// noted in one phase are forgotten at a remapping in either.)
fn view_known() -> bool {
    /// 0 off, 1 on, 2 in turn.
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    match *MODE.get_or_init(|| match std::env::var("VICTORY_VIEW_KNOWN").as_deref() {
        Ok("1") => 1,
        Ok("alt") => 2,
        _ => 0,
    }) {
        0 => false,
        1 => true,
        _ => {
            static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let on = (EPOCH.get_or_init(std::time::Instant::now).elapsed().as_secs() / 20) % 2 == 1;
            static LAST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
            if LAST.swap(u8::from(on), std::sync::atomic::Ordering::Relaxed) != u8::from(on) {
                tracing::info!(
                    "view memory stays known while its guard is open from now (VICTORY_VIEW_KNOWN=alt): {}",
                    if on { "ON" } else { "off, as usual" }
                );
            }
            on
        }
    }
}

static GUARDS: Mutex<Guards> = Mutex::new(Guards {
    protected: BlockSet::new(),
    clean: BlockSet::new(),
    absent: BlockSet::new(),
    placeholder_absent: BlockSet::new(),
    aliased: BlockSet::new(),
    viewed: BlockSet::new(),
    holes: BTreeMap::new(),
    holes_frame: 0,
    due_frame: 0,
    views_frame: 0,
    arming: BlockSet::new(),
    disturbed: BlockSet::new(),
});

/// Since the start: contention counts `[count, us]` for `GUARDS` (`0`) and `JOURNAL` (`1`).
pub(crate) static WAITS: [[AtomicU64; 2]; 2] =
    [const { [const { AtomicU64::new(0) }; 2] }; 2];

thread_local! {
    static WAITED: [std::cell::Cell<u64>; 2] =
        const { [std::cell::Cell::new(0), std::cell::Cell::new(0)] };
}

#[cfg(test)]
pub(crate) fn waited_here() -> [u64; 2] {
    WAITED.with(|w| [w[0].get(), w[1].get()])
}

fn waited<T>(which: usize, lock_fn: impl FnOnce() -> T) -> T {
    let started = std::time::Instant::now();
    let held = lock_fn();
    let us = started.elapsed().as_micros() as u64;
    WAITS[which][0].fetch_add(1, Ordering::Relaxed);
    WAITS[which][1].fetch_add(us, Ordering::Relaxed);
    WAITED.with(|w| w[which].set(w[which].get() + us));
    held
}

fn guards() -> std::sync::MutexGuard<'static, Guards> {
    match GUARDS.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            waited(0, || GUARDS.lock().unwrap_or_else(|e| e.into_inner()))
        }
    }
}

/// Tests: [`guard_outside`] override (`0` env, `1` off, `2` on).
#[cfg(test)]
pub(crate) static GUARD_OUTSIDE_TEST: AtomicU8 = AtomicU8::new(0);

static ARMED: Condvar = Condvar::new();

/// Since the start: askings that locked guards, guard hold us, protection syscalls, protect us.
pub(crate) static GUARD_WORK: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

struct HeldGuardLock(std::time::Instant);

impl Drop for HeldGuardLock {
    fn drop(&mut self) {
        GUARD_WORK[0].fetch_add(1, Ordering::Relaxed);
        GUARD_WORK[1].fetch_add(self.0.elapsed().as_micros() as u64, Ordering::Relaxed);
    }
}

/// Blocks whose `VirtualProtect(PAGE_READONLY)` runs after `GUARDS` & `JOURNAL` drop (`#1315`).
#[must_use]
struct Arming(Vec<(usize, usize)>);

impl Arming {
    fn empty() -> Self {
        Self(Vec::new())
    }

    fn finish(mut self) {
        Self::arm(std::mem::take(&mut self.0));
    }

    fn arm(runs: Vec<(usize, usize)>) {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_READONLY,
            PAGE_READWRITE,
        };
        if runs.is_empty() {
            return;
        }
        let set = |from: usize, to: usize| {
            let started = std::time::Instant::now();
            let ok = os_virtual_protect(from, to, PAGE_READONLY);
            GUARD_WORK[2].fetch_add(1, Ordering::Relaxed);
            GUARD_WORK[3].fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
            ok
        };
        let mut absent_spans: Vec<(usize, usize)> = Vec::new();
        let mut failed_blocks: Vec<usize> = Vec::new();
        for &(from, to) in &runs {
            if set(from, to) {
                continue;
            }
            if to <= from + 1 {
                failed_blocks.push(from);
                continue;
            }
            let mut at = from;
            while at < to {
                let Some(addr) = at.checked_mul(BLOCK) else {
                    break;
                };
                // SAFETY: plain stack buffer.
                let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
                let n = os_virtual_query(addr, &mut info);
                if n == 0 {
                    at += 1;
                    continue;
                }
                let region_end =
                    ((info.BaseAddress as usize).saturating_add(info.RegionSize) / BLOCK).min(to);
                if matches!(info.State, MEM_RESERVE | MEM_FREE) {
                    if region_end > at {
                        absent_spans.push((at, region_end));
                        at = region_end;
                    } else {
                        at += 1;
                    }
                    continue;
                }
                let sub_to = region_end.max(at + 1);
                if info.State == MEM_COMMIT && set(at, sub_to) {
                    at = sub_to;
                    continue;
                }
                for block in at..sub_to {
                    if !set(block, block + 1) {
                        failed_blocks.push(block);
                    }
                }
                at = sub_to;
            }
        }
        let mut g = guards();
        for (af, at) in absent_spans {
            for block in af..at {
                g.protected.remove(block);
                g.clean.remove(block);
                if !g.disturbed.contains(block) {
                    note_absent_span(&mut g, block, block + 1);
                }
            }
        }
        for block in failed_blocks {
            g.protected.remove(block);
            g.clean.remove(block);
            if !g.disturbed.contains(block) {
                let _ = handle_protect_failure(&mut g, block, block + 1);
            }
        }
        for &(from, to) in &runs {
            g.arming.remove_range(from, to);
            for (df, dt) in g.disturbed.take_range(from, to) {
                os_virtual_protect(df, dt, PAGE_READWRITE);
            }
        }
        drop(g);
        ARMED.notify_all();
    }
}

impl Drop for Arming {
    fn drop(&mut self) {
        Self::arm(std::mem::take(&mut self.0));
    }
}

/// Whether `VirtualProtect(..., PAGE_READONLY)` runs outside `GUARDS` & `JOURNAL`
/// (`VICTORY_GUARD_OUTSIDE=1`, off by default).
pub(crate) fn guard_outside() -> bool {
    #[cfg(test)]
    match GUARD_OUTSIDE_TEST.load(Ordering::Relaxed) {
        1 => return false,
        2 => return true,
        _ => {}
    }
    static MODE: OnceLock<u8> = OnceLock::new();
    match *MODE.get_or_init(|| match std::env::var("VICTORY_GUARD_OUTSIDE").as_deref() {
        Ok("1") => 1,
        Ok("alt") => 2,
        _ => 0,
    }) {
        0 => false,
        1 => true,
        _ => {
            static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
            let on = (EPOCH
                .get_or_init(std::time::Instant::now)
                .elapsed()
                .as_secs()
                / 20)
                % 2
                == 1;
            static LAST: AtomicU8 = AtomicU8::new(2);
            if LAST.swap(u8::from(on), Ordering::Relaxed) != u8::from(on) {
                tracing::info!(
                    "guard re-arming outside locks (VICTORY_GUARD_OUTSIDE=alt): {}",
                    if on { "ON" } else { "off" }
                );
            }
            on
        }
    }
}

pub(crate) fn guard_outside_line(frames: f64) {
    let gw = GUARD_WORK.each_ref().map(|c| c.swap(0, Ordering::Relaxed) as f64);
    let w0 = WAITS[0].each_ref().map(|c| c.swap(0, Ordering::Relaxed) as f64);
    let w1 = WAITS[1].each_ref().map(|c| c.swap(0, Ordering::Relaxed) as f64);
    if !guard_outside() {
        return;
    }
    let f = frames.max(1.0);
    tracing::info!(
        "guard outside (VICTORY_GUARD_OUTSIDE=1) per frame: {:.1} guard walks (lock held {:.2} ms), {:.1} re-guard calls ({:.2} ms); waits: guards {:.1} ({:.2} ms), journal {:.1} ({:.2} ms)",
        gw[0] / f,
        gw[1] / 1e3 / f,
        gw[2] / f,
        gw[3] / 1e3 / f,
        w0[0] / f,
        w0[1] / 1e3 / f,
        w1[0] / f,
        w1[1] / 1e3 / f,
    );
}

/// Whether the block `page` is read-only by our hand and unwritten since a
/// copy took it (diagnostics of `VICTORY_BACK_OWN_CHECK`).
pub(crate) fn clean(page: usize) -> bool {
    guards().clean.contains(page)
}

/// Single-lock fast path for [`writes_into`].
fn try_guard_if_known_later(start: usize, end: usize, later: bool) -> Option<(Vec<usize>, Arming)> {
    if force_view_ask() {
        return None;
    }
    let (first, last) = (start / BLOCK, end.div_ceil(BLOCK));
    let mut g = guards();
    if !g.is_known_view_block(first) {
        return None;
    }
    if !INSTALLED.load(Ordering::Acquire) {
        drop(g);
        install();
        g = guards();
        if !g.is_known_view_block(first) {
            return None;
        }
    }
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::GuardAsks, 1);
        add(C::GuardKnown, 1);
    }
    Some(guard_locked_later(g, first, last, later))
}

#[cfg(test)]
fn try_guard_if_known(start: usize, end: usize) -> Option<Vec<usize>> {
    try_guard_if_known_later(start, end, guard_outside()).map(|(pages, arming)| {
        arming.finish();
        pages
    })
}

/// For view memory: the pages of `[start, end)`'s blocks written since
/// they were last guarded (all of a block's pages), guarding them again
/// before the caller copies them.
#[cfg(test)]
fn guard(start: usize, end: usize, known: bool) -> Option<Vec<usize>> {
    guard_later(start, end, known, guard_outside()).map(|(pages, arming)| {
        arming.finish();
        pages
    })
}

fn guard_later(start: usize, end: usize, known: bool, later: bool) -> Option<(Vec<usize>, Arming)> {
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::GuardAsks, 1);
        add(C::GuardKnown, u64::from(known));
    }
    let ask_every = force_view_ask();
    let (first, last) = (start / BLOCK, end.div_ceil(BLOCK));
    let g = if !ask_every {
        if !known {
            let mut g = guards();
            let mut now_known = g.is_known_view_block(first);
            if now_known && !INSTALLED.load(Ordering::Acquire) {
                drop(g);
                install();
                g = guards();
                now_known = g.is_known_view_block(first);
            }
            if now_known {
                g
            } else {
                drop(g);
                if !is_view(start, end) {
                    return None;
                }
                install();
                guards()
            }
        } else {
            install();
            guards()
        }
    } else {
        if !is_view(start, end) {
            return None;
        }
        install();
        guards()
    };
    Some(guard_locked_later(g, first, last, later))
}

/// Core locked guard walk for blocks `[first, last)`.
fn guard_locked_later(
    mut g: std::sync::MutexGuard<'static, Guards>,
    first: usize,
    last: usize,
    later: bool,
) -> (Vec<usize>, Arming) {
    while g.arming.next_start_from(first).is_some_and(|s| s < last) {
        g = ARMED.wait(g).unwrap_or_else(|e| e.into_inner());
    }
    let _held = HeldGuardLock(std::time::Instant::now());
    let g = &mut *g;
    apply_changed(g);
    holes_due(g);
    views_due(g);
    if first >= last || g.clean.covers(first, last) {
        // Nothing written, mapped or new since the range was last taken.
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::GuardClean, 1);
        return (Vec::new(), Arming::empty());
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(crate::copystat::C::GuardBlocks, (last - first) as u64);

    let level = holes_level();
    let skip_placeholders = level == 0;
    let mut arming = Arming::empty();
    let mut written = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    let mut flush_run = |g: &mut Guards, rf: usize, rt: usize| {
        if later
            && (!view_guard()
                || crate::inplace::aliases_in_range(rf.saturating_mul(BLOCK), rt.saturating_mul(BLOCK)).0 == 0)
        {
            note_protected(g, rf, rt, true);
            g.arming.insert_range(rf, rt);
            arming.0.push((rf, rt));
        } else {
            protect(g, rf, rt);
        }
    };
    let mut uncommitted_until = first;
    let mut cursor = first;

    while cursor < last {
        // 1. Skip an entire contiguous clean interval in one step.
        if let Some(clean_end) = g.clean.run_end_at(cursor) {
            if let Some((rf, rt)) = run.take() {
                flush_run(g, rf, rt);
            }
            cursor = clean_end.min(last);
            continue;
        }

        // 2. Skip an entire contiguous absent/uncommitted interval where valid.
        if let Some(absent_end) = g.absent.run_end_at(cursor) {
            let seg_end = absent_end.min(last);
            if skip_placeholders
                && let Some(ph_end) = g.placeholder_absent.run_end_at(cursor)
            {
                let skip_to = ph_end.min(seg_end);
                if let Some((rf, rt)) = run.take() {
                    flush_run(g, rf, rt);
                }
                cursor = skip_to;
                continue;
            }
            if cursor >= uncommitted_until {
                uncommitted_until = hole_end(g, cursor);
            }
            if cursor < uncommitted_until {
                let skip_to = uncommitted_until.min(seg_end);
                if level == 2 {
                    // A hole still: it holds until it is due again, or told
                    // mapped or committed.
                    g.clean.insert_range(cursor, skip_to);
                }
                if let Some((rf, rt)) = run.take() {
                    flush_run(g, rf, rt);
                }
                cursor = skip_to;
                continue;
            }
            // Ordinary commits need no runtime mapping notification.
            g.absent.remove(cursor);
            g.placeholder_absent.remove(cursor);
            if level == 2 {
                untold(cursor);
            }
        }

        // 3. Dirty/unguarded span starting at `cursor` up to the next clean or absent boundary.
        let mut dirty_end = last;
        if let Some(s) = g.clean.next_start_from(cursor) {
            dirty_end = dirty_end.min(s);
        }
        if let Some(s) = g.absent.next_start_from(cursor) {
            dirty_end = dirty_end.min(s);
        }
        const { assert!(BLOCK == PAGE) };
        written.extend(cursor..dirty_end);

        let mut d = cursor;
        while d < dirty_end {
            if let Some(prot_end) = g.protected.run_end_at(d) {
                // Already read-only (e.g. guarded through an alias view): mark
                // clean without re-calling VirtualProtect.
                let clean_to = prot_end.min(dirty_end);
                if let Some((rf, rt)) = run.take() {
                    flush_run(g, rf, rt);
                }
                g.clean.insert_range(d, clean_to);
                d = clean_to;
            } else {
                let unprot_to = g
                    .protected
                    .next_start_from(d)
                    .map_or(dirty_end, |s| s.min(dirty_end));
                match &mut run {
                    Some((_, r_to)) if *r_to == d => *r_to = unprot_to,
                    Some((r_from, r_to)) => {
                        let (rf, rt) = (*r_from, *r_to);
                        run = Some((d, unprot_to));
                        flush_run(g, rf, rt);
                    }
                    None => run = Some((d, unprot_to)),
                }
                d = unprot_to;
            }
        }
        cursor = dirty_end;
    }

    if let Some((rf, rt)) = run.take() {
        flush_run(g, rf, rt);
    }
    (written, arming)
}

/// Whether `[start, end)` is view memory. The title's views lie in
/// placeholders, mapped and unmapped block by block as it streams, so a
/// range can begin in a block that is not mapped right now: the first
/// pages of the range that are there decide. A range with nothing there
/// counts as a view (its blocks are noted absent, and looked at again when
/// the runtime maps them).
///
/// Looking at the first address only took such a range for "not a view":
/// its copy was marked not watched for good and copied whole at every
/// refresh, around its unmapped pages (run 54: 300 such ranges, 570 MB
/// copied a frame for them, 255 copies a frame reading around holes).
/// `VICTORY_GUARD_HOLES=0` looks at the first address only, as before.
fn is_view(start: usize, end: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery,
    };
    static HOLES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let holes = *HOLES.get_or_init(|| std::env::var_os("VICTORY_GUARD_HOLES").is_none_or(|v| v != "0"));
    let mut at = start;
    loop {
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::GuardQueries, 1);
        if n == 0 {
            return false;
        }
        if info.Type == MEM_MAPPED {
            return true;
        }
        // Committed memory that is no view (the title's heaps, ours), or
        // the answer as it was before.
        if info.State == MEM_COMMIT || !holes {
            return false;
        }
        // A hole (a placeholder, or free): on to what follows it.
        let next = (info.BaseAddress as usize).saturating_add(info.RegionSize);
        if next <= at || next >= end {
            return true;
        }
        at = next;
    }
}

#[cfg(test)]
thread_local! {
    static OS_VIRTUAL_PROTECT_CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static OS_VIRTUAL_QUERY_CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Changes page protection for contiguous blocks `[from, to)` in one syscall.
fn os_virtual_protect(from: usize, to: usize, protect_flags: u32) -> bool {
    use windows_sys::Win32::System::Memory::VirtualProtect;
    if from >= to {
        return true;
    }
    let Some(addr) = from.checked_mul(BLOCK) else {
        return false;
    };
    let Some(len) = (to - from).checked_mul(BLOCK) else {
        return false;
    };
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(crate::copystat::C::GuardProtects, 1);
    #[cfg(test)]
    OS_VIRTUAL_PROTECT_CALLS.with(|c| c.set(c.get() + 1));
    let mut old = 0;
    // SAFETY: title view memory; only its page protection changes.
    unsafe { VirtualProtect(addr as *const _, len, protect_flags, &mut old) != 0 }
}

/// Queries OS virtual memory metadata for `addr`.
fn os_virtual_query(
    addr: usize,
    info: &mut windows_sys::Win32::System::Memory::MEMORY_BASIC_INFORMATION,
) -> usize {
    use windows_sys::Win32::System::Memory::VirtualQuery;
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(crate::copystat::C::GuardQueries, 1);
    #[cfg(test)]
    OS_VIRTUAL_QUERY_CALLS.with(|c| c.set(c.get() + 1));
    // SAFETY: a valid out pointer of the right size.
    unsafe { VirtualQuery(addr as *const _, info, size_of_val(info)) }
}

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    /// The kernel's question about a process's memory, `(process, address,
    /// class of the answer, answer out, its room, bytes answered out)`: an
    /// NTSTATUS, negative when it cannot answer. It changes nothing.
    fn NtQueryVirtualMemory(
        process: *mut std::ffi::c_void,
        at: *const std::ffi::c_void,
        class: u32,
        out: *mut std::ffi::c_void,
        len: usize,
        returned: *mut usize,
    ) -> i32;
}

/// Queries `NtQueryVirtualMemory(MemoryRegionInformationEx)` at `block`.
/// Returns `(is_placeholder, region_end_block)` where `region_end_block` is
/// at least `block + 1` so callers can advance past an entire OS region
/// (placeholder or ordinary reservation) in one syscall.
fn placeholder_region_info(block: usize) -> (bool, usize) {
    #[repr(C)]
    #[derive(Default)]
    #[allow(dead_code)]
    struct Region {
        allocation_base: usize,
        allocation_protect: u32,
        region_type: u32,
        region_size: usize,
        commit_size: usize,
        partition_id: usize,
        node_preference: usize,
    }
    const MEMORY_REGION_INFORMATION_EX: u32 = 7;
    const PLACEHOLDER_RESERVATION: u32 = 1 << 8;
    let Some(addr) = block.checked_mul(BLOCK) else {
        return (false, block.saturating_add(1));
    };
    let mut region = Region::default();
    // SAFETY: the answer's room and its size; the kernel checks the address.
    let status = unsafe {
        NtQueryVirtualMemory(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            addr as *const _,
            MEMORY_REGION_INFORMATION_EX,
            (&raw mut region).cast(),
            size_of::<Region>(),
            std::ptr::null_mut(),
        )
    };
    if status >= 0 {
        let end = region.allocation_base.saturating_add(region.region_size) / BLOCK;
        let is_ph = region.region_type & PLACEHOLDER_RESERVATION != 0 && end > block;
        (is_ph, end.max(block.saturating_add(1)))
    } else {
        (false, block.saturating_add(1))
    }
}

/// Makes blocks `[from, to)` read-only and notes them guarded and clean;
/// splits along OS VM regions if they span views or uncommitted holes,
/// noting uncommitted spans absent without per-block syscalls. The same
/// physical pages at every other view of them are coalesced into contiguous
/// runs and made read-only too.
/// `VICTORY_VIEW_GUARD=0` leaves the other views as they are, as before.
fn protect(g: &mut Guards, from: usize, to: usize) {
    protect_here(g, from, to);
    if !view_guard() {
        return;
    }
    let (sources, all_aliased, peers) =
        crate::inplace::aliases_in_range(from.saturating_mul(BLOCK), to.saturating_mul(BLOCK));
    if sources == 0 {
        return;
    }
    #[cfg(feature = "diagnostics")]
    ALIASES[0].fetch_add(sources, std::sync::atomic::Ordering::Relaxed);
    g.aliased.insert_sorted_blocks(&all_aliased);
    let mut i = 0;
    while i < peers.len() {
        let b = peers[i];
        if g.protected.contains(b) {
            i += 1;
            continue;
        }
        let run_start = b;
        let mut run_end = b + 1;
        i += 1;
        while i < peers.len() && peers[i] == run_end && !g.protected.contains(peers[i]) {
            run_end += 1;
            i += 1;
        }
        protect_alias_run(g, run_start, run_end);
    }
}

/// Views of one page past which its views are not guarded together.
pub(crate) const MANY_VIEWS: usize = 64;

/// Whether all the views of a guarded page are guarded together
/// (`VICTORY_VIEW_GUARD`).
fn view_guard() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_VIEW_GUARD").is_none_or(|v| v != "0"))
}

/// Diagnostics: blocks guarded together with their other views, blocks
/// opened because another view of theirs was written, and blocks opened
/// because a view of theirs was mapped; since the start.
#[cfg(feature = "diagnostics")]
pub(crate) static ALIASES: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// Records `[from, to)` as guarded in `g` (and `clean` when `mark_clean`),
/// clearing any absent/placeholder state so `protected ∩ absent == ∅`
/// holds by construction.
fn note_protected(g: &mut Guards, from: usize, to: usize, mark_clean: bool) {
    if !g.absent.is_empty() {
        g.absent.remove_range(from, to);
    }
    if !g.placeholder_absent.is_empty() {
        g.placeholder_absent.remove_range(from, to);
    }
    g.protected.insert_range(from, to);
    if mark_clean {
        g.clean.insert_range(from, to);
    }
    if view_known() {
        g.viewed.insert_range(from, to);
    }
}

/// Makes contiguous alias blocks `[from, to)` read-only in a single coalesced
/// `VirtualProtect` (splitting along OS VM regions if they span multiple views).
/// Does NOT mark them clean: copies at the alias view have not refreshed yet.
fn protect_alias_run(g: &mut Guards, from: usize, to: usize) {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READONLY,
    };
    if os_virtual_protect(from, to, PAGE_READONLY) {
        note_protected(g, from, to, false);
        return;
    }
    if to <= from + 1 {
        return;
    }
    let mut at = from;
    while at < to {
        let Some(addr) = at.checked_mul(BLOCK) else {
            break;
        };
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let n = os_virtual_query(addr, &mut info);
        if n == 0 {
            at += 1;
            continue;
        }
        let region_end = (info.BaseAddress as usize).saturating_add(info.RegionSize) / BLOCK;
        if info.State != MEM_COMMIT {
            at = region_end.min(to).max(at + 1);
            continue;
        }
        let sub_to = region_end.min(to).max(at + 1);
        if os_virtual_protect(at, sub_to, PAGE_READONLY) {
            note_protected(g, at, sub_to, false);
        } else if sub_to > at + 1 {
            for block in at..sub_to {
                if os_virtual_protect(block, block + 1, PAGE_READONLY) {
                    note_protected(g, block, block + 1, false);
                }
            }
        }
        at = sub_to;
    }
}

/// Records an uncommitted span `[from, to)` as absent (and placeholder-absent
/// for every sub-region where `NtQueryVirtualMemory` confirms a placeholder
/// reservation, advancing by region size). With [`holes_level`] 2, also marks
/// it clean until due/changed.
fn note_absent_span(g: &mut Guards, from: usize, to: usize) {
    if from >= to {
        return;
    }
    g.absent.insert_range(from, to);
    if holes_level() == 2 {
        // Nothing to copy there until it is told mapped or committed:
        // the asking's first look takes the range as clean.
        g.clean.insert_range(from, to);
    }
    let mut b = from;
    while b < to {
        let (is_ph, region_end) = placeholder_region_info(b);
        let next = region_end.min(to).max(b + 1);
        if is_ph {
            g.placeholder_absent.insert_range(b, next);
        }
        b = next;
    }
}

/// Handles a single block that failed `VirtualProtect(..., PAGE_READONLY)`.
/// Returns the exclusive end block handled (at least `block + 1`) so callers
/// advance past any whole uncommitted span recorded in `g.absent`.
fn handle_protect_failure(g: &mut Guards, block: usize, limit: usize) -> usize {
    #[cfg(feature = "diagnostics")]
    let error = std::io::Error::last_os_error();
    let end = uncommitted_end(block).min(limit);
    if block < end {
        note_absent_span(g, block, end);
        end
    } else {
        // Diagnostics: a committed block that will not be made
        // read-only is reported written at every asking and never
        // known to the guards (one in 1,024 said).
        #[cfg(feature = "diagnostics")]
        {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(1024) {
                tracing::info!(
                    "a block of title memory could not be made read-only (one in 1024): {:#x}: {error}",
                    block.saturating_mul(BLOCK)
                );
            }
        }
        block + 1
    }
}

/// [`protect`] for one range, without the other views of its pages.
/// Tries a single coalesced `VirtualProtect` first; on failure (VAD boundary
/// or uncommitted hole inside `[from, to)`), walks by OS VM regions so each
/// committed view is protected in one syscall and each uncommitted span is
/// skipped without failing `VirtualProtect` calls.
fn protect_here(g: &mut Guards, from: usize, to: usize) {
    use windows_sys::Win32::System::Memory::{
        MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_READONLY,
    };
    if os_virtual_protect(from, to, PAGE_READONLY) {
        note_protected(g, from, to, true);
        return;
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(crate::copystat::C::GuardProtectFails, 1);
    if to <= from + 1 {
        let _ = handle_protect_failure(g, from, to);
        return;
    }
    let mut at = from;
    while at < to {
        let Some(addr) = at.checked_mul(BLOCK) else {
            break;
        };
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let n = os_virtual_query(addr, &mut info);
        if n == 0 {
            at += 1;
            continue;
        }
        let region_end = ((info.BaseAddress as usize).saturating_add(info.RegionSize) / BLOCK).min(to);
        if matches!(info.State, MEM_RESERVE | MEM_FREE) {
            if region_end > at {
                note_absent_span(g, at, region_end);
                at = region_end;
            } else {
                // Partially committed block (starts reserved, later 4 KiB page committed):
                // cannot be guarded and is not wholly absent.
                at += 1;
            }
            continue;
        }
        let sub_to = region_end.max(at + 1);
        if os_virtual_protect(at, sub_to, PAGE_READONLY) {
            note_protected(g, at, sub_to, true);
            at = sub_to;
        } else if sub_to > at + 1 {
            let mut block = at;
            while block < sub_to {
                if os_virtual_protect(block, block + 1, PAGE_READONLY) {
                    note_protected(g, block, block + 1, true);
                    block += 1;
                } else {
                    block = handle_protect_failure(g, block, sub_to).max(block + 1);
                }
            }
            at = sub_to;
        } else {
            at = handle_protect_failure(g, at, to).max(at + 1);
        }
    }
}

/// The end (exclusive) of the whole uncommitted blocks starting at `block`.
fn uncommitted_end(block: usize) -> usize {
    use windows_sys::Win32::System::Memory::{
        MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION,
    };
    let Some(addr) = block.checked_mul(BLOCK) else {
        return block;
    };
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let n = os_virtual_query(addr, &mut info);
    if n != 0 && matches!(info.State, MEM_RESERVE | MEM_FREE) {
        (info.BaseAddress as usize).saturating_add(info.RegionSize) / BLOCK
    } else {
        block
    }
}

/// Restores `PAGE_READWRITE` for contiguous blocks `[from, to)` in a single
/// coalesced `VirtualProtect`, splitting along OS VM regions if the run spans
/// multiple views and skipping uncommitted gaps without per-block failures.
fn unprotect_run_os(from: usize, to: usize) {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READWRITE,
    };
    if os_virtual_protect(from, to, PAGE_READWRITE) || to <= from + 1 {
        return;
    }
    let mut at = from;
    while at < to {
        let Some(addr) = at.checked_mul(BLOCK) else {
            break;
        };
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let n = os_virtual_query(addr, &mut info);
        if n == 0 {
            at += 1;
            continue;
        }
        let region_end = (info.BaseAddress as usize).saturating_add(info.RegionSize) / BLOCK;
        let sub_to = region_end.min(to).max(at + 1);
        if info.State != MEM_COMMIT {
            at = sub_to;
            continue;
        }
        if !os_virtual_protect(at, sub_to, PAGE_READWRITE) && sub_to > at + 1 {
            for block in at..sub_to {
                os_virtual_protect(block, block + 1, PAGE_READWRITE);
            }
        }
        at = sub_to;
    }
}

/// How long what Windows said of a run of uncommitted blocks holds
/// (`VICTORY_GUARD_HOLES_FRAME`): 0 (unset) every asking questions Windows
/// again; 1 for the rest of the frame; 2 until the runtime tells of a
/// mapping or a commit there.
///
/// The title's streamed buffers lie over placeholders with holes, and a
/// submission's askings walk them: 10,264 questions a frame in the world,
/// 7.5 ms of the submitting thread (run int-i-1), nearly all with the
/// answer of the asking before; with the title's small buffers on the card
/// they were the largest single cost of that thread (8.1 ms a frame of
/// `NtQueryVirtualMemory`, run int-m-kb).
///
/// shortcut (1): a block the title commits by an ordinary commit (no word
/// from the runtime) after the frame's first question about it is copied
/// as zeros until the next frame begins.
///
/// shortcut (2): a hole found holds, with no question and no walk of its
/// blocks (they count as clean), until the runtime tells of a mapping
/// ([`title_memory_remapped`]) or of a commit ([`title_pages_changed`]: the
/// title's `VirtualAlloc` and `XMemVirtualAlloc`, and our own allocations
/// for it), or until it is due a look again ([`holes_due`]). Memory
/// committed in a way the runtime does not tell of is copied as zeros
/// until then, and is logged when the look finds it. In the world: 443
/// questions a frame, none of the holes looked at again found committed
/// (run st-q-kv2), against 12,210 questions a frame (run st-o-kv).
fn holes_level() -> u8 {
    static LEVEL: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| {
        std::env::var("VICTORY_GUARD_HOLES_FRAME").ok().and_then(|v| v.trim().parse().ok()).filter(|&v| v <= 2).unwrap_or(0)
    })
}

/// Ranges told by [`title_pages_changed`] and not applied yet: the next
/// asking takes them, so the title's threads never wait for the guards.
static CHANGED: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
static CHANGED_ANY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the runtime should tell of ordinary commits and frees
/// ([`holes_level`] 2).
pub fn title_pages_told() -> bool {
    holes_level() == 2
}

/// The title's memory `[at, at + len)` was committed, decommitted or
/// released by an ordinary call (no mapping changed): with
/// [`holes_level`] 2, the blocks noted absent there are looked at again.
/// Nothing to do otherwise.
pub fn title_pages_changed(at: usize, len: usize) {
    if !title_pages_told() || len == 0 {
        return;
    }
    CHANGED.lock().unwrap_or_else(|e| e.into_inner()).push((at, len));
    CHANGED_ANY.store(true, std::sync::atomic::Ordering::Release);
}

/// Applies what [`title_pages_changed`] was told since the last asking.
fn apply_changed(g: &mut Guards) {
    if !CHANGED_ANY.swap(false, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let changed = std::mem::take(&mut *CHANGED.lock().unwrap_or_else(|e| e.into_inner()));
    for (at, len) in changed {
        let (first, last) = (at / BLOCK, at.saturating_add(len).div_ceil(BLOCK));
        g.absent.remove_range(first, last);
        g.placeholder_absent.remove_range(first, last);
        g.clean.remove_range(first, last);
    }
}

/// With [`holes_level`] 2: every how many frames a hole is looked at again
/// (`VICTORY_GUARD_HOLES_RECHECK`, 16 unset; 0 never).
fn holes_recheck() -> usize {
    static EVERY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        std::env::var("VICTORY_GUARD_HOLES_RECHECK").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(16)
    })
}

/// With [`holes_level`] 2, once a frame: a share of the holes (their words
/// of blocks by number, one share in [`holes_recheck`] each frame) is no
/// longer clean, so the askings of this frame and later question Windows
/// about them again, each once.
fn holes_due(g: &mut Guards) {
    if holes_level() != 2 {
        return;
    }
    let every = holes_recheck();
    let frame = crate::queue::presented();
    if every == 0 || g.due_frame == frame {
        return;
    }
    g.due_frame = frame;
    let turn = frame as usize % every;
    for (from, to) in g.absent.word_slices(every, turn) {
        g.clean.remove_range(from, to);
    }
}

/// Every how many frames a guarded block is looked at again though no
/// write to it was seen (`VICTORY_VIEW_RECHECK`, in frames; unset or 0:
/// never).
///
/// A write through another view of a block's pages does not fault at the
/// guarded one. [`view_guard`] has every view guarded so that it does,
/// which cost 30 ms a frame in the world (run st-u-vg: 96-102 ms a frame
/// where st-u-wc without it made 68-73). Without it the copy at the
/// guarded view keeps its bytes for good. This bounds for how long: each
/// block is reported written once in so many frames, and its copies read
/// it again (with `VICTORY_REFRESH_COMPARE=1` they take only what
/// differs; without it they take the block whole).
fn views_recheck() -> usize {
    static EVERY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| std::env::var("VICTORY_VIEW_RECHECK").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// Diagnostics: clean blocks made due by [`views_due`] since the last
/// frame-rate line.
#[cfg(feature = "diagnostics")]
pub(crate) static DUE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// With [`views_recheck`], once a frame: a share of the clean guarded
/// blocks (excluding holes) is no longer clean, so the next asking about
/// them reports them written. They stay read-only: `guard` notes them
/// clean again with no call to Windows.
fn views_due(g: &mut Guards) {
    let every = views_recheck();
    let frame = crate::queue::presented();
    if every == 0 || g.views_frame == frame {
        return;
    }
    g.views_frame = frame;
    let slices = g.clean.word_slices(every, frame as usize % every);
    for (from, to) in slices {
        let mut at = from;
        while at < to {
            if let Some(abs_end) = g.absent.run_end_at(at) {
                at = abs_end.min(to);
                continue;
            }
            let seg_to = g.absent.next_start_from(at).map_or(to, |s| s.min(to));
            #[cfg(feature = "diagnostics")]
            DUE.fetch_add((seg_to - at) as u64, std::sync::atomic::Ordering::Relaxed);
            g.clean.remove_range(at, seg_to);
            at = seg_to;
        }
    }
}

/// The share of `clean` that [`views_due`] makes due at `turn` of `every`:
/// the words of blocks whose number is `turn` modulo `every`, with their
/// clean bits, without the holes (`absent`: those are [`holes_due`]'s,
/// and making one due questions Windows).
#[cfg(test)]
fn due_bits(clean: &Blocks, absent: &Blocks, every: usize, turn: usize) -> Vec<(usize, u64)> {
    clean
        .0
        .iter()
        .filter(|&(&word, _)| word % every == turn)
        .map(|(&word, &bits)| (word, bits & !absent.0.get(&word).copied().unwrap_or(0)))
        .filter(|&(_, bits)| bits != 0)
        .collect()
}

/// A hole that was due a look is committed or mapped, and the runtime had
/// not told ([`holes_level`] 2): counted, the first ones named with what
/// Windows says of them (which way of committing the runtime misses).
fn untold(block: usize) {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    static SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seen = SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if seen > 48 && !seen.is_power_of_two() {
        return;
    }
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    unsafe { VirtualQuery((block * BLOCK) as *const _, &mut info, size_of_val(&info)) };
    tracing::warn!(
        address = format_args!("{:#x}", block * BLOCK),
        state = format_args!("{:#x}", info.State),
        kind = format_args!("{:#x}", info.Type),
        protect = format_args!("{:#x}", info.Protect),
        allocation = format_args!("{:p}", info.AllocationBase),
        region = info.RegionSize,
        seen,
        "a hole was committed or mapped with no word from the runtime"
    );
}

/// [`uncommitted_end`] of an absent `block`, from this frame's answers
/// with [`holes_level`] 1 and 2.
fn hole_end(g: &mut Guards, block: usize) -> usize {
    if holes_level() == 0 {
        return uncommitted_end(block);
    }
    let frame = crate::queue::presented();
    if g.holes_frame != frame {
        g.holes.clear();
        g.holes_frame = frame;
    }
    if let Some((_, &end)) = g.holes.range(..=block).next_back()
        && block < end
    {
        return end;
    }
    let end = uncommitted_end(block);
    if end > block {
        g.holes.insert(block, end);
    }
    end
}

/// Gives write access back to the guarded blocks of `[start, end)` and
/// notes them written; true if any was guarded. The same physical pages at
/// every other view of them are opened too: the write that faulted (or is
/// ours, `crate::host::copy_mapped`) goes through one view, and every
/// guard over the pages must copy them again.
fn open(g: &mut Guards, start: usize, end: usize) -> bool {
    if start >= end {
        return false;
    }
    let (first, last) = (start / BLOCK, end.div_ceil(BLOCK));
    // Zero-allocation fast path for the common VEH single-block unaliased fault.
    if last == first + 1 && !g.aliased.contains(first) {
        let was_arming = g.arming.contains(first);
        if was_arming {
            g.disturbed.insert_range(first, last);
        }
        if !g.protected.remove(first) && !was_arming {
            return false;
        }
        g.clean.remove(first);
        os_virtual_protect(first, last, windows_sys::Win32::System::Memory::PAGE_READWRITE);
        return true;
    }
    let arming_runs = if g.arming.is_empty() {
        Vec::new()
    } else {
        let mut runs = Vec::new();
        let mut at = first;
        while let Some(s) = g.arming.next_start_from(at) {
            if s >= last {
                break;
            }
            let e = g.arming.run_end_at(s).unwrap_or(s + 1).min(last);
            g.disturbed.insert_range(s, e);
            runs.push((s, e));
            at = e;
        }
        runs
    };
    let aliased_runs = if g.aliased.is_empty() {
        Vec::new()
    } else {
        g.aliased.take_range(first, last)
    };
    let peer_blocks = if aliased_runs.is_empty() {
        Vec::new()
    } else {
        crate::inplace::aliases_for_blocks(&aliased_runs)
    };
    let primary_runs = g.protected.take_range(first, last);
    if !primary_runs.is_empty() {
        g.clean.remove_range(first, last);
    }
    let mut alias_to_unprotect = Vec::new();
    for &ab in &peer_blocks {
        g.aliased.remove(ab);
        if g.protected.remove(ab) {
            g.clean.remove(ab);
            alias_to_unprotect.push(ab);
            #[cfg(feature = "diagnostics")]
            ALIASES[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    for &(rf, rt) in &primary_runs {
        unprotect_run_os(rf, rt);
    }
    for &(rf, rt) in &arming_runs {
        unprotect_run_os(rf, rt);
    }
    let mut i = 0;
    while i < alias_to_unprotect.len() {
        let run_start = alias_to_unprotect[i];
        let mut run_end = run_start + 1;
        i += 1;
        while i < alias_to_unprotect.len() && alias_to_unprotect[i] == run_end {
            run_end += 1;
            i += 1;
        }
        unprotect_run_os(run_start, run_end);
    }
    !primary_runs.is_empty() || !arming_runs.is_empty()
}

/// [`open`] for one range, without the other views of its pages.
fn open_here(g: &mut Guards, start: usize, end: usize) -> bool {
    if start >= end {
        return false;
    }
    let (first, last) = (start / BLOCK, end.div_ceil(BLOCK));
    let mut arming_runs = Vec::new();
    if !g.arming.is_empty() {
        let mut at = first;
        while let Some(s) = g.arming.next_start_from(at) {
            if s >= last {
                break;
            }
            let e = g.arming.run_end_at(s).unwrap_or(s + 1).min(last);
            g.disturbed.insert_range(s, e);
            arming_runs.push((s, e));
            at = e;
        }
    }
    let runs = g.protected.take_range(first, last);
    if runs.is_empty() && arming_runs.is_empty() {
        return false;
    }
    g.clean.remove_range(first, last);
    for &(rf, rt) in &runs {
        unprotect_run_os(rf, rt);
    }
    for &(rf, rt) in &arming_runs {
        unprotect_run_os(rf, rt);
    }
    true
}

/// Before our own write into title memory `[at, at + len)` through the
/// kernel (which does not fault into our handler): opens its guarded blocks.
/// The runtime calls it (as `kernel_will_write`) before the title's kernel
/// reads into its own memory.
pub fn writing(at: usize, len: usize) {
    // The length is the title's (`fread`'s size times count, saturated).
    open(&mut guards(), at, at.saturating_add(len));
    // A placed texture there changes with no descriptor written.
    crate::descriptor::host::remapped(at, len);
}

/// What `VICTORY_PAGE_WRITES` asks to be done with a write the guards do
/// not see once its bytes are there ([`title_memory_written`]), as bits:
/// 1, the guarded blocks under it are opened and count as written (host
/// copies of buffers and textures read through tables take them again);
/// 2, the placed textures picked by index that lie under it are due again;
/// 4, both also for reads to plain addresses when they have finished.
/// Unset or `guards`: bit 1 alone. `0`: nothing, counted only (the default
/// until run 199). `1`: bits 1 and 2. `slots`: bit 2 alone. `all`:
/// everything.
/// (Bit 1 by default: in every run 10,000 to 50,000 guarded blocks of host
/// copies lay under such writes and kept the bytes from before; runs 197
/// and 198 opened them, 9,766 and 10,796 blocks, with nothing worse for
/// it. Bit 2 makes texture slots due and is the one that flooded the
/// queue in an earlier form: still asked for by name.)
pub(crate) fn page_writes() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_PAGE_WRITES").as_deref().map(str::trim) {
        Ok("0") => 0,
        Ok("1") => 3,
        Ok("slots") => 2,
        Ok("all") => 7,
        _ => 1,
    })
}

/// Since the start: writes into physical pages through the runtime's own
/// views that landed at addresses the title has mapped (one for each run
/// of addresses); their bytes; guarded blocks that lay under them (host
/// copies that would otherwise keep the bytes from before); reads to
/// plain addresses that finished.
pub(crate) static WRITTEN: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// The bytes of a write the guards do not see are there: title memory
/// `[at, at + len)`. `pages`: DirectStorage wrote them into physical pages
/// through a view of the runtime's own, and this is an address where the
/// title has those pages mapped (no title address faulted, nothing was
/// mapped or unmapped; the shortcut this file's header names). Otherwise a
/// read to a plain address has finished, of which [`writing`] was told
/// before it began.
///
/// Upstream's c75fdba does the same for its trackers (its `Writing` marks
/// the pages once more when dropped; page destinations are reported at
/// each address showing them). Here it is counted always and acted on as
/// [`page_writes`] says. Called without the runtime's page-table lock;
/// takes the guards' lock, then, alone, the lock of the ranges kept for
/// the texture pass.
pub fn title_memory_written(at: usize, len: usize, pages: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if len == 0 {
        return;
    }
    let mode = page_writes();
    let end = at.saturating_add(len);
    if pages {
        WRITTEN[0].fetch_add(1, Relaxed);
        WRITTEN[1].fetch_add(len as u64, Relaxed);
    } else {
        WRITTEN[3].fetch_add(1, Relaxed);
        if mode & 4 == 0 {
            return;
        }
    }
    {
        let mut g = guards();
        let guarded = g.protected.count_in(at / BLOCK, end.div_ceil(BLOCK)) as u64;
        if pages {
            WRITTEN[2].fetch_add(guarded, Relaxed);
        }
        if mode & 1 != 0 && guarded != 0 {
            open(&mut g, at, end);
        }
    }
    // A placed texture there changed with no descriptor written.
    crate::descriptor::host::page_written(at, len);
}

/// The runtime mapped a view of the physical bytes `[offset, offset + len)`
/// of `section` (`crate::inplace::title_memory_view`): the view is
/// writable, so the same bytes guarded at another view must be checked
/// again — and are, the pages noted written, which also has the next check
/// guard the new view (`protect`).
pub(crate) fn views_mapped(section: usize, offset: u64, len: usize) {
    if !view_guard() {
        return;
    }
    let ranges = crate::inplace::views_of_section(section, offset, len);
    if ranges.is_empty() {
        return;
    }
    let mut g = guards();
    for &(at, n) in &ranges {
        if open_here(&mut g, at, at.saturating_add(n)) {
            #[cfg(feature = "diagnostics")]
            ALIASES[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Held shared by a read of title memory in place, and alone by the runtime
/// while it changes what title memory shows.
///
/// The runtime does not change a mapping in one step. To unmap one page of
/// a view it unmaps the whole view and maps what stays again
/// (`xmem.rs` `unmap`), and a view it maps is a reservation until the next
/// call commits it (`map`, then `commit`). For that moment pages the title
/// never gave up are "reserved, never committed", and a thread reading
/// them in place takes an access violation: run 71 in `Layout::detile`,
/// run 74 in the hash before it, both under `Staging::refresh_now`, which
/// had asked whether the texture was all mapped and been told yes. Asking
/// cannot help; not changing the mapping while such a read is under way
/// does.
static MAPPING: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// How often the runtime began or ended a change of what title memory
/// shows: odd while one is under way.
static CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Returns when the change of a mapping that is under way, if one is, is
/// over (or has been going on for 2 ms): pages it took away for its moment
/// are back. Another may have begun.
pub(crate) fn change_over() {
    let now = CHANGES.load(std::sync::atomic::Ordering::SeqCst);
    if now.is_multiple_of(2) {
        return;
    }
    let started = std::time::Instant::now();
    while CHANGES.load(std::sync::atomic::Ordering::SeqCst) == now && started.elapsed().as_millis() < 2 {
        for _ in 0..50 {
            std::hint::spin_loop();
        }
    }
}

/// What the runtime holds while it changes what title memory shows
/// ([`title_memory_remapping`]).
pub struct Remapping(#[allow(dead_code)] std::sync::RwLockWriteGuard<'static, ()>, std::time::Instant);

impl Drop for Remapping {
    fn drop(&mut self) {
        // From asking for the lock until it is let go (the frame log).
        crate::framelog::add(crate::framelog::T::RemapUs, self.1.elapsed().as_micros() as u64);
        CHANGES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The runtime is about to map, unmap or move physical pages of title
/// memory: until what it returns is dropped, no read of title memory in
/// place is under way and none begins ([`title_memory_reading`]). Taken
/// around the whole change, the unmapping and the mapping again.
pub fn title_memory_remapping() -> Remapping {
    let asked = std::time::Instant::now();
    let held = MAPPING.write().unwrap_or_else(|e| e.into_inner());
    CHANGES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    crate::framelog::add(crate::framelog::T::Remaps, 1);
    crate::framelog::add(crate::framelog::T::RemapWaitUs, asked.elapsed().as_micros() as u64);
    Remapping(held, asked)
}

/// What a read of title memory in place holds ([`title_memory_reading`]).
pub struct Reading(#[allow(dead_code)] std::sync::RwLockReadGuard<'static, ()>);

/// For reading title memory in place: until what it returns is dropped,
/// the runtime changes no mapping, so memory found mapped stays mapped.
/// Not to be taken twice by one thread, nor held across anything that
/// maps title memory.
pub fn title_memory_reading() -> Reading {
    Reading(MAPPING.read().unwrap_or_else(|e| e.into_inner()))
}

/// [`title_memory_reading`] if it can be had at once: `None` while the
/// runtime changes a mapping (or waits to), for a caller that has another
/// way to read and would rather not wait.
pub fn title_memory_reading_now() -> Option<Reading> {
    match MAPPING.try_read() {
        Ok(guard) => Some(Reading(guard)),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(Reading(e.into_inner())),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// The runtime mapped or unmapped title memory `[at, at + len)`: what it
/// shows is new and read-write, so it is no longer guarded (nor known
/// unmapped).
pub fn title_memory_remapped(at: usize, len: usize) {
    crate::texback::remapped(at, len);
    // A placed texture there arrives, goes or changes with no descriptor
    // written.
    crate::descriptor::host::remapped(at, len);
    // The views the runtime told us of there are no longer what it shows.
    crate::inplace::views_gone(at, len);
    // And nothing stays in place over it.
    crate::inplace::title_memory_freeing(at, len);
    if len == 0 {
        return;
    }
    let mut g = guards();
    g.holes.clear();
    let (first, last) = (at / BLOCK, at.saturating_add(len).div_ceil(BLOCK));
    g.absent.remove_range(first, last);
    g.placeholder_absent.remove_range(first, last);
    if !g.arming.is_empty() {
        let mut at = first;
        while let Some(s) = g.arming.next_start_from(at) {
            if s >= last {
                break;
            }
            let e = g.arming.run_end_at(s).unwrap_or(s + 1).min(last);
            g.disturbed.insert_range(s, e);
            at = e;
        }
    }
    if !g.protected.take_range(first, last).is_empty() || holes_level() == 2 {
        g.clean.remove_range(first, last);
    }
    g.aliased.remove_range(first, last);
    if view_known() {
        // The runtime calls this for two things only (`xmem`: `map` and
        // `unmap`): a range it has just mapped a section's pages into,
        // and a view it is about to make a placeholder again. Either way
        // what stands there is view memory or a hole in it, which is what
        // `is_view` would answer for a range that begins there; and the
        // write watch's asking can only fail there. The title remaps some
        // 83 times a frame, and each time the blocks were forgotten, so
        // that the next asking about each range went to the kernel twice
        // (run 235: 266 to 565 failed askings a frame with the blocks
        // remembered from their guards alone, no fewer than without).
        g.viewed.insert_range(first, last);
        return;
    }
    // What the range shows is new: no longer known to be a view.
    g.viewed.remove_range(first, last);
}

/// Fast-path flag indicating [`install`] has registered the VEH write handler.
static INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Registers the handler that takes writes to guarded blocks, once, ahead
/// of the crash reporter's.
fn install() {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
        EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn on_write(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched.
        let r = unsafe { &*(*info).ExceptionRecord };
        const WRITE: usize = 1;
        if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS
            || r.NumberParameters < 2
            || r.ExceptionInformation[0] != WRITE
        {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let at = r.ExceptionInformation[1];
        // Held across both checks: another thread may have opened the block
        // since this one faulted, and a copy may have guarded it again since
        // (then it is ours again, not read-only for some other reason).
        let mut g = guards();
        if open(&mut g, at, at + 1) {
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::GuardFaults, 1);
            crate::framelog::add(crate::framelog::T::GuardFaults, 1);
            return EXCEPTION_CONTINUE_EXECUTION;
        }
        if writable(at) {
            EXCEPTION_CONTINUE_EXECUTION
        } else {
            EXCEPTION_CONTINUE_SEARCH
        }
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the handler only touches our guard state and protections.
    ONCE.call_once(|| {
        unsafe {
            AddVectoredExceptionHandler(1, Some(on_write));
        }
        INSTALLED.store(true, std::sync::atomic::Ordering::Release);
    });
}

/// Whether `at` is committed read-write memory now.
fn writable(at: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery,
    };
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
    n != 0 && info.State == MEM_COMMIT && info.Protect == PAGE_READWRITE
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
    };
    const MEM_WRITE_WATCH: u32 = 0x20_0000;

    /// Serializes tests that toggle global asking/guard modes.
    pub(crate) fn light_turn() -> std::sync::MutexGuard<'static, ()> {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TURN.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The guards asked as [`writes_into`] asks them: with what
    /// [`known_view`] says of the range's first block.
    fn guard(start: usize, end: usize) -> Option<Vec<usize>> {
        try_guard_if_known(start, end).or_else(|| super::guard(start, end, known_view(start)))
    }

    #[test]
    fn written_pages_are_reported_to_every_asker() {
        // SAFETY: a fresh write-watched allocation, freed at the end.
        let p = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                4 * PAGE,
                MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH,
                PAGE_READWRITE,
            )
        } as usize;
        assert_ne!(p, 0);
        let (start, end) = (p, p + 4 * PAGE);
        super::forget_test_pages(start, 4 * PAGE);
        let (_, before) = writes(start, end, false).expect("watched");
        assert!(before.is_empty());
        // SAFETY: committed pages of ours.
        unsafe { ((p + PAGE + 8) as *mut u8).write(1) };
        let (now, after) = writes(start, end, false).expect("watched");
        assert_eq!(after, [(p / PAGE + 1, now)]);
        // Another asker after the kernel's bit was cleared still sees it.
        let (later, again) = writes(p + PAGE, p + 2 * PAGE, false).expect("watched");
        assert!(later > now);
        assert_eq!(again, [(p / PAGE + 1, now)]);
        let mut plain = vec![0u8; PAGE];
        assert!(
            writes(
                plain.as_mut_ptr() as usize,
                plain.as_ptr() as usize + PAGE,
                true
            )
            .is_none()
        );
        // SAFETY: our allocation.
        unsafe { VirtualFree(p as *mut _, 0, MEM_RELEASE) };
        super::forget_test_pages(start, 4 * PAGE);
    }

    /// A kernel read into a guarded view block fails; opened first, it
    /// lands and the block counts as written.
    #[test]
    fn kernel_reads_into_guarded_blocks_after_opening() {
        use std::io::{Read, Seek, Write};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, UnmapViewOfFile,
        };
        // SAFETY: a pagefile section of two blocks, mapped read-write.
        let view = unsafe {
            let section = CreateFileMappingW(
                -1isize as _,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                (2 * BLOCK) as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, 2 * BLOCK).Value as usize
        };
        assert_ne!(view, 0);
        assert!(guard(view, view + 2 * BLOCK).is_some()); // now read-only
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"from the disk").unwrap();
        // `ReadFile` inside: the kernel writes the view.
        let read = |file: &mut std::fs::File| {
            file.rewind().unwrap();
            // SAFETY: 13 bytes of our view, nothing else refers to them.
            let into = unsafe { std::slice::from_raw_parts_mut((view + 100) as *mut u8, 13) };
            file.read(into).is_ok_and(|n| n == 13)
        };
        assert!(
            !read(&mut file),
            "the kernel does not fault into our handler"
        );
        writing(view + 100, 13);
        assert!(read(&mut file));
        // SAFETY: the bytes just read.
        let landed = unsafe { std::slice::from_raw_parts((view + 100) as *const u8, 13) };
        assert_eq!(landed, b"from the disk");
        assert_eq!(
            guard(view, view + 2 * BLOCK),
            Some((view / PAGE..view / PAGE + 1).collect())
        );
        // SAFETY: our view.
        unsafe {
            UnmapViewOfFile(
                windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: view as *mut _,
                },
            )
        };
        title_memory_remapped(view, 2 * BLOCK);
    }

    #[test]
    fn writes_in_partly_committed_view_blocks_are_reported() {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            SEC_RESERVE, UnmapViewOfFile,
        };

        const SIZE: usize = 3 * BLOCK;
        struct View(MEMORY_MAPPED_VIEW_ADDRESS);
        impl Drop for View {
            fn drop(&mut self) {
                title_memory_remapped(self.0.Value as usize, SIZE);
                // SAFETY: our view is still mapped.
                unsafe { UnmapViewOfFile(self.0) };
            }
        }
        // SAFETY: a new reserved pagefile section. The view holds its own
        // reference after we close the handle, including on assertion failure.
        let view = unsafe {
            let section = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE | SEC_RESERVE,
                0,
                SIZE as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            let view = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, SIZE);
            CloseHandle(section);
            assert!(!view.Value.is_null());
            View(view)
        };
        let start = view.0.Value as usize;
        let commit = |at: usize, len| {
            // SAFETY: these pages belong to our reserved view.
            let committed = unsafe { VirtualAlloc(at as _, len, MEM_COMMIT, PAGE_READWRITE) };
            assert_eq!(committed as usize, at);
        };
        let early = start + BLOCK + 3 * KERNEL_PAGE;
        let late = start + 2 * BLOCK + 3 * KERNEL_PAGE;
        commit(start, BLOCK);
        commit(early, KERNEL_PAGE);
        let refresh = || guard(start, start + SIZE).unwrap();
        assert_eq!(refresh(), [start / PAGE, early / PAGE, late / PAGE]);
        // The last block is still entirely reserved.
        assert!(!refresh().contains(&(late / PAGE)));

        commit(late, KERNEL_PAGE); // Ordinary commit, without a runtime mapping notification.
        for at in [early, late] {
            assert!(writable(at));
            // SAFETY: each address is inside its committed read-write page.
            unsafe { (at as *mut u8).write_volatile(1) };
        }
        assert_eq!(refresh(), [early / PAGE, late / PAGE]);
    }

    /// A range of view memory whose first block is not mapped is a view
    /// all the same: its blocks are reported once, then the ones written
    /// or mapped since.
    #[test]
    fn a_range_that_begins_in_an_unmapped_block_is_guarded() {
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, MEM_PRESERVE_PLACEHOLDER, MEM_REPLACE_PLACEHOLDER,
            MEM_RESERVE_PLACEHOLDER, MapViewOfFile3, PAGE_NOACCESS, UnmapViewOfFile2,
            VirtualAlloc2,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: a fresh placeholder of three blocks and a pagefile
        // section of three; the middle block is mapped first.
        let (p, section) = unsafe {
            let p = VirtualAlloc2(
                GetCurrentProcess(),
                std::ptr::null(),
                3 * BLOCK,
                MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
                PAGE_NOACCESS,
                std::ptr::null_mut(),
                0,
            ) as usize;
            assert_ne!(p, 0);
            let section = CreateFileMappingW(
                -1isize as _,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                (3 * BLOCK) as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            (p, section)
        };
        let map = |block: usize| {
            // SAFETY: splits the placeholder at the block and maps the
            // section's block there.
            let view = unsafe {
                VirtualFree(
                    (p + block * BLOCK) as *mut _,
                    BLOCK,
                    MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
                );
                MapViewOfFile3(
                    section,
                    GetCurrentProcess(),
                    (p + block * BLOCK) as *const _,
                    (block * BLOCK) as u64,
                    BLOCK,
                    MEM_REPLACE_PLACEHOLDER,
                    PAGE_READWRITE,
                    std::ptr::null_mut(),
                    0,
                )
            };
            assert_eq!(view.Value as usize, p + block * BLOCK);
            view
        };
        let pages = |block: usize| (p + block * BLOCK) / PAGE..(p + (block + 1) * BLOCK) / PAGE;
        let all: Vec<usize> = (0..3).flat_map(pages).collect();
        // Nothing mapped at all: a view with every block absent.
        assert!(is_view(p, p + 3 * BLOCK));
        let middle = map(1);
        title_memory_remapped(p + BLOCK, BLOCK);
        // The range begins in the placeholder, its middle block is a view.
        assert!(is_view(p, p + 3 * BLOCK));
        assert_eq!(guard(p, p + 3 * BLOCK), Some(all));
        assert_eq!(guard(p, p + 3 * BLOCK), Some(Vec::new()), "nothing written since");
        // SAFETY: inside the mapped middle block.
        unsafe { ((p + BLOCK + 8) as *mut u8).write_volatile(1) };
        assert_eq!(guard(p, p + 3 * BLOCK), Some(pages(1).collect()));
        let first = map(0);
        title_memory_remapped(p, BLOCK);
        assert_eq!(guard(p, p + 3 * BLOCK), Some(pages(0).collect()));
        assert_eq!(guard(p, p + 3 * BLOCK), Some(Vec::new()));
        // Memory of ours that is no view stays none.
        let mut local = [0u8; 16];
        let at = local.as_mut_ptr() as usize;
        assert!(!is_view(at, at + local.len()));
        // SAFETY: our views and placeholder.
        unsafe {
            UnmapViewOfFile2(GetCurrentProcess(), first, MEM_PRESERVE_PLACEHOLDER);
            UnmapViewOfFile2(GetCurrentProcess(), middle, MEM_PRESERVE_PLACEHOLDER);
            for block in 0..3 {
                VirtualFree((p + block * BLOCK) as *mut _, 0, MEM_RELEASE);
            }
            windows_sys::Win32::Foundation::CloseHandle(section);
        }
        title_memory_remapped(p, 3 * BLOCK);
    }

    /// Blocks of a placeholder between views are reported once, then not
    /// again (they cannot be guarded) until the runtime maps them.
    #[test]
    fn unmapped_blocks_are_reported_once_until_mapped() {
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, MEM_PRESERVE_PLACEHOLDER, MEM_REPLACE_PLACEHOLDER,
            MEM_RESERVE_PLACEHOLDER, MapViewOfFile3, PAGE_NOACCESS, UnmapViewOfFile2,
            VirtualAlloc2,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: a fresh placeholder of three blocks and a pagefile
        // section of two; block 0 shows the section's first block, as the
        // runtime maps physical pages.
        let (p, section) = unsafe {
            let p = VirtualAlloc2(
                GetCurrentProcess(),
                std::ptr::null(),
                3 * BLOCK,
                MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
                PAGE_NOACCESS,
                std::ptr::null_mut(),
                0,
            ) as usize;
            assert_ne!(p, 0);
            let section = CreateFileMappingW(
                -1isize as _,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                (2 * BLOCK) as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            (p, section)
        };
        let map = |block: usize| {
            // SAFETY: splits the placeholder at the block and maps the
            // section's block there.
            let view = unsafe {
                VirtualFree(
                    (p + block * BLOCK) as *mut _,
                    BLOCK,
                    MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
                );
                MapViewOfFile3(
                    section,
                    GetCurrentProcess(),
                    (p + block * BLOCK) as *const _,
                    (block * BLOCK) as u64,
                    BLOCK,
                    MEM_REPLACE_PLACEHOLDER,
                    PAGE_READWRITE,
                    std::ptr::null_mut(),
                    0,
                )
            };
            assert_eq!(view.Value as usize, p + block * BLOCK);
            view
        };
        let first = map(0);
        let pages = |block: usize| (p + block * BLOCK) / PAGE..(p + (block + 1) * BLOCK) / PAGE;
        let all: Vec<usize> = (0..3).flat_map(pages).collect();
        assert_eq!(guard(p, p + 3 * BLOCK), Some(all));
        assert_eq!(
            guard(p, p + 3 * BLOCK),
            Some(Vec::new()),
            "nothing written since"
        );
        let second = map(1);
        title_memory_remapped(p + BLOCK, BLOCK);
        assert_eq!(guard(p, p + 3 * BLOCK), Some(pages(1).collect()));
        assert_eq!(guard(p, p + 3 * BLOCK), Some(Vec::new()));
        // SAFETY: our views and placeholder.
        unsafe {
            UnmapViewOfFile2(GetCurrentProcess(), first, MEM_PRESERVE_PLACEHOLDER);
            UnmapViewOfFile2(GetCurrentProcess(), second, MEM_PRESERVE_PLACEHOLDER);
            for block in 0..3 {
                VirtualFree((p + block * BLOCK) as *mut _, 0, MEM_RELEASE);
            }
            windows_sys::Win32::Foundation::CloseHandle(section);
        }
        title_memory_remapped(p, 3 * BLOCK);
    }

    /// A pagefile section mapped twice: two views of the same physical
    /// pages, the second left for the test; the section handle, the two
    /// addresses.
    fn two_views(bytes: usize) -> (usize, usize, usize) {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile,
        };
        // SAFETY: a fresh pagefile section, mapped twice; the views keep
        // the section alive and the handle is closed by the caller.
        unsafe {
            let section = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                bytes as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            let one = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, bytes).Value as usize;
            let two = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, bytes).Value as usize;
            assert_ne!(one, 0);
            assert_ne!(two, 0);
            crate::inplace::title_memory_view(one, bytes, section as usize, 0);
            crate::inplace::title_memory_view(two, bytes, section as usize, 0);
            (section as usize, one, two)
        }
    }

    /// The section of [`two_views`] is closed and its views unmapped; the
    /// guard is told they are gone first.
    fn drop_views(section: usize, views: &[usize], bytes: usize) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
        for &view in views {
            title_memory_remapped(view, bytes);
            // SAFETY: a view of the section mapped by `two_views`.
            unsafe {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: view as *mut _,
                })
            };
        }
        // SAFETY: the section's last reference.
        unsafe { CloseHandle(section as *mut std::ffi::c_void) };
    }

    /// The title wrote the pages of a guarded texture through another view
    /// of them: the fault at that view is the guard's to see, and the
    /// guarded view's next check reports the pages written.
    #[test]
    fn a_write_through_another_view_is_reported_at_the_guarded_one() {
        const SIZE: usize = 2 * BLOCK;
        let (section, guarded, other) = two_views(SIZE);
        let pages = |block: usize| (guarded + block * BLOCK) / PAGE;
        // The first check takes it in (and every view of its pages).
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(0), pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()), "nothing written yet");
        // Writing through the other view faults into the handler, which
        // opens that view and the guarded one: the next check sees it.
        // SAFETY: the second view, read-write once the handler has opened it.
        unsafe { ((other + BLOCK + 8) as *mut u8).write(1) };
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()));
        drop_views(section, &[guarded, other], SIZE);
    }

    /// A view of guarded pages is mapped anew: it is writable, so the
    /// guarded view checks its pages again (and guards the new view).
    #[test]
    fn a_view_mapped_beside_a_guarded_one_makes_it_check_again() {
        const SIZE: usize = 2 * BLOCK;
        let (section, guarded, other) = two_views(SIZE);
        let pages = |block: usize| (guarded + block * BLOCK) / PAGE;
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(0), pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()), "nothing written yet");
        title_memory_remapped(other, SIZE);
        crate::inplace::title_memory_view(other, SIZE, section, 0);
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(0), pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()));
        drop_views(section, &[guarded, other], SIZE);
    }

    /// A turn's share of the clean blocks is the words of its number, with
    /// the holes left out: making a hole due would question Windows.
    #[test]
    fn a_turn_takes_its_words_of_clean_blocks_without_the_holes() {
        let (mut clean, mut absent) = (Blocks::new(), Blocks::new());
        // Words 0, 1 and 3 hold clean blocks; block 65 (word 1) is a hole.
        for block in [0, 5, 64, 65, 70, 192] {
            clean.insert(block);
        }
        absent.insert(65);
        assert_eq!(due_bits(&clean, &absent, 2, 0), vec![(0, 1 | 1 << 5)]);
        assert_eq!(due_bits(&clean, &absent, 2, 1), vec![(1, 1 | 1 << 6), (3, 1)]);
        // A word of holes alone has no share.
        absent.insert(64);
        absent.insert(70);
        assert_eq!(due_bits(&clean, &absent, 2, 1), vec![(3, 1)]);
        // Every turn of a round together takes each clean block once.
        let taken: u32 = (0..7).flat_map(|turn| due_bits(&clean, &Blocks::new(), 7, turn)).map(|(_, bits)| bits.count_ones()).sum();
        assert_eq!(taken, 6);
    }

    /// A write of the runtime's own, told at one view of the pages
    /// (`writing`): the other views' next checks report the pages written.
    #[test]
    fn a_write_told_at_one_view_is_reported_at_the_others() {
        const SIZE: usize = 2 * BLOCK;
        let (section, guarded, other) = two_views(SIZE);
        let pages = |block: usize| (guarded + block * BLOCK) / PAGE;
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(0), pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()), "nothing written yet");
        writing(other + BLOCK, BLOCK);
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(1)]));
        assert_eq!(guard(guarded, guarded + SIZE), Some(Vec::new()));
        // Half a page and the next: both blocks, not just the first's.
        writing(other + BLOCK / 2, BLOCK);
        assert_eq!(guard(guarded, guarded + SIZE), Some(vec![pages(0), pages(1)]));
        drop_views(section, &[guarded, other], SIZE);
    }

    /// Both views of the pages are checked, each for a copy of its own
    /// (the title shows one physical page at several addresses, and each
    /// address has its host copy): a write through either is reported at
    /// both, whichever is checked first. Guarding the pages for the first
    /// view's check must not note the second view clean, or its copy would
    /// keep the bytes from before the write.
    #[test]
    fn a_write_is_reported_at_every_checked_view() {
        const SIZE: usize = 2 * BLOCK;
        let (section, one, two) = two_views(SIZE);
        let pages = |view: usize, block: usize| (view + block * BLOCK) / PAGE;
        assert_eq!(guard(one, one + SIZE), Some(vec![pages(one, 0), pages(one, 1)]));
        assert_eq!(guard(two, two + SIZE), Some(vec![pages(two, 0), pages(two, 1)]), "the second view's first check");
        assert_eq!(guard(one, one + SIZE), Some(Vec::new()), "nothing written yet");
        assert_eq!(guard(two, two + SIZE), Some(Vec::new()), "nothing written yet");
        // SAFETY: the second view, read-write once the handler has opened it.
        unsafe { ((two + BLOCK + 8) as *mut u8).write(1) };
        assert_eq!(guard(one, one + SIZE), Some(vec![pages(one, 1)]));
        assert_eq!(guard(two, two + SIZE), Some(vec![pages(two, 1)]), "written through this view, checked second");
        // SAFETY: the first view, as above.
        unsafe { ((one + 8) as *mut u8).write(1) };
        assert_eq!(guard(two, two + SIZE), Some(vec![pages(two, 0)]));
        assert_eq!(guard(one, one + SIZE), Some(vec![pages(one, 0)]), "written through this view, checked second");
        assert_eq!(guard(one, one + SIZE), Some(Vec::new()));
        assert_eq!(guard(two, two + SIZE), Some(Vec::new()));
        drop_views(section, &[one, two], SIZE);
    }

    /// A page shown in more than `MANY_VIEWS` views is guarded at each by
    /// itself: the others stay writable, and nothing looks through them all.
    #[test]
    fn a_page_of_many_views_is_guarded_one_view_at_a_time() {
        let (section, one, two) = two_views(BLOCK);
        let filler = one + (1 << 45);
        for n in 0..MANY_VIEWS {
            crate::inplace::title_memory_view(filler + n * BLOCK, BLOCK, section, 0);
        }
        assert_eq!(guard(one, one + BLOCK), Some(vec![one / PAGE]));
        assert!(writable(two), "another view of it is left alone");
        // SAFETY: the guarded view, opened by the handler.
        unsafe { ((one + 8) as *mut u8).write(1) };
        assert_eq!(guard(one, one + BLOCK), Some(vec![one / PAGE]));
        title_memory_remapped(filler, MANY_VIEWS * BLOCK);
        drop_views(section, &[one, two], BLOCK);
    }

    /// A write or mapping that runs past the end of the address space (a
    /// title's `fread` with a huge count) covers up to the end; the sum used
    /// to overflow. Up there no test has guarded blocks.
    #[test]
    fn ranges_past_the_address_space_end_do_not_overflow() {
        let top = usize::MAX - 16;
        writing(top, PAGE);
        title_memory_remapped(top, usize::MAX);
    }

    /// Serializes tests that assert exact process-wide syscall counter deltas.
    fn syscall_turn() -> std::sync::MutexGuard<'static, ()> {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TURN.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn syscall_counts() -> (u64, u64) {
        (
            OS_VIRTUAL_PROTECT_CALLS.with(|c| c.get()),
            OS_VIRTUAL_QUERY_CALLS.with(|c| c.get()),
        )
    }

    #[test]
    fn block_set_interval_invariants() {
        let mut s = BlockSet::new();
        assert!(s.is_empty());
        s.insert_range(10, 20);
        s.insert_range(30, 40);
        assert!(s.covers(10, 20) && !s.covers(10, 21) && !s.covers(20, 30));
        assert_eq!(s.run_end_at(15), Some(20));
        assert_eq!(s.run_end_at(20), None);
        assert_eq!(s.next_start_from(20), Some(30));
        assert_eq!(s.count_in(15, 35), 10);
        s.insert_range(20, 30);
        assert!(s.covers(10, 40));
        assert_eq!(s.0.len(), 1);
        let taken = s.take_range(15, 25);
        assert_eq!(taken, vec![(15, 25)]);
        assert_eq!(s.0.len(), 2);
        assert!(s.covers(10, 15) && s.covers(25, 40));
        s.insert(20);
        assert!(s.contains(20) && s.remove(20) && !s.remove(20));
        s.insert_sorted_blocks(&[15, 16, 17, 100, 101, 102]);
        assert!(s.covers(10, 18) && s.covers(100, 103));
    }

    struct SparsePlaceholder {
        base: usize,
        blocks: usize,
        section: *mut std::ffi::c_void,
        mapped: Vec<(usize, usize, windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS)>,
    }

    impl SparsePlaceholder {
        fn new(blocks: usize) -> Self {
            use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
            use windows_sys::Win32::System::Memory::{
                CreateFileMappingW, MEM_RESERVE_PLACEHOLDER, PAGE_NOACCESS, VirtualAlloc2,
            };
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            // SAFETY: fresh placeholder reservation + pagefile section, freed in Drop.
            let (base, section) = unsafe {
                let base = VirtualAlloc2(
                    GetCurrentProcess(),
                    std::ptr::null(),
                    blocks * BLOCK,
                    MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
                    PAGE_NOACCESS,
                    std::ptr::null_mut(),
                    0,
                ) as usize;
                assert_ne!(base, 0);
                let section = CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    0,
                    (blocks * BLOCK) as u32,
                    std::ptr::null(),
                );
                assert!(!section.is_null());
                (base, section)
            };
            Self {
                base,
                blocks,
                section,
                mapped: Vec::new(),
            }
        }

        fn split_holes_per_block(&mut self, from: usize, to: usize) {
            use windows_sys::Win32::System::Memory::MEM_PRESERVE_PLACEHOLDER;
            for b in from..to {
                // SAFETY: splits placeholder inside our reservation.
                unsafe {
                    VirtualFree(
                        (self.base + b * BLOCK) as *mut _,
                        BLOCK,
                        MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
                    );
                }
            }
        }

        fn map_run(&mut self, from: usize, to: usize) {
            use windows_sys::Win32::System::Memory::{
                MEM_PRESERVE_PLACEHOLDER, MEM_REPLACE_PLACEHOLDER, MapViewOfFile3,
            };
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            let len = (to - from) * BLOCK;
            let addr = self.base + from * BLOCK;
            // SAFETY: splits placeholder for `[from, to)` and replaces with a view.
            let view = unsafe {
                VirtualFree(addr as *mut _, len, MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER);
                MapViewOfFile3(
                    self.section,
                    GetCurrentProcess(),
                    addr as *const _,
                    (from * BLOCK) as u64,
                    len,
                    MEM_REPLACE_PLACEHOLDER,
                    PAGE_READWRITE,
                    std::ptr::null_mut(),
                    0,
                )
            };
            assert_eq!(view.Value as usize, addr);
            self.mapped.push((from, to, view));
        }
    }

    impl Drop for SparsePlaceholder {
        fn drop(&mut self) {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Memory::{MEM_PRESERVE_PLACEHOLDER, UnmapViewOfFile2};
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            title_memory_remapped(self.base, self.blocks * BLOCK);
            // SAFETY: unmaps every view and releases all placeholder slices we own.
            unsafe {
                for &(_, _, view) in &self.mapped {
                    UnmapViewOfFile2(GetCurrentProcess(), view, MEM_PRESERVE_PLACEHOLDER);
                }
                for b in 0..self.blocks {
                    VirtualFree((self.base + b * BLOCK) as *mut _, 0, MEM_RELEASE);
                }
                CloseHandle(self.section);
            }
        }
    }

    #[test]
    fn sparse_placeholder_gaps_are_skipped_without_probing_or_protecting() {
        let _turn = syscall_turn();
        const TOTAL: usize = 64;
        let mut sp = SparsePlaceholder::new(TOTAL);
        sp.map_run(0, 8);
        sp.split_holes_per_block(8, 24);
        sp.map_run(24, 32);
        sp.split_holes_per_block(32, 56);
        sp.map_run(56, 64);
        let (start, end) = (sp.base, sp.base + TOTAL * BLOCK);
        let base_page = start / PAGE;

        let (vp0, _) = syscall_counts();
        let first = guard(start, end).expect("view");
        let (vp1, _) = syscall_counts();
        assert_eq!(first.len(), TOTAL);
        assert!(vp1 - vp0 <= 4, "expected <=4 VirtualProtect calls, got {}", vp1 - vp0);

        let (vp2, vq2) = syscall_counts();
        for _ in 0..16 {
            assert_eq!(guard(start, end), Some(Vec::new()));
        }
        let (vp3, vq3) = syscall_counts();
        assert_eq!(vp3 - vp2, 0);
        assert_eq!(vq3 - vq2, 0);

        // SAFETY: block 25 is mapped in `sp`.
        unsafe { ((start + 25 * BLOCK + 16) as *mut u8).write_volatile(0x5A) };
        let (vp4, vq4) = syscall_counts();
        assert_eq!(guard(start, end), Some(vec![base_page + 25]));
        let (vp5, vq5) = syscall_counts();
        assert_eq!(vp5 - vp4, 1);
        assert_eq!(vq5 - vq4, 0);

        sp.map_run(12, 13);
        title_memory_remapped(start + 12 * BLOCK, BLOCK);
        let (vp6, vq6) = syscall_counts();
        assert_eq!(guard(start, end), Some(vec![base_page + 12]));
        let (vp7, vq7) = syscall_counts();
        assert_eq!(vp7 - vp6, 1);
        assert_eq!(vq7 - vq6, 0);
        assert_eq!(guard(start, end), Some(Vec::new()));
    }

    #[test]
    fn contiguous_runs_coalesce_guard_and_unguard_syscalls() {
        let _turn = syscall_turn();
        const N: usize = 32;
        let mut sp = SparsePlaceholder::new(N);
        sp.map_run(0, N);
        let (start, end) = (sp.base, sp.base + N * BLOCK);
        let base_page = start / PAGE;

        let (vp0, _) = syscall_counts();
        assert_eq!(guard(start, end).expect("view").len(), N);
        let (vp1, _) = syscall_counts();
        assert_eq!(vp1 - vp0, 1);

        let (vp2, _) = syscall_counts();
        writing(start + 8 * BLOCK, 16 * BLOCK);
        let (vp3, _) = syscall_counts();
        assert_eq!(vp3 - vp2, 1);

        let (vp4, vq4) = syscall_counts();
        let dirty = guard(start, end).expect("view");
        let (vp5, vq5) = syscall_counts();
        let expected: Vec<usize> = (base_page + 8..base_page + 24).collect();
        assert_eq!(dirty, expected);
        assert_eq!(vp5 - vp4, 1);
        assert_eq!(vq5 - vq4, 0);
    }

    #[test]
    fn aliased_views_coalesce_protect_open_and_o_dirty_rearm() {
        let _turn = syscall_turn();
        const N: usize = 32;
        const SIZE: usize = N * BLOCK;
        let (section, one, two) = two_views(SIZE);

        let (vp0, _) = syscall_counts();
        assert_eq!(guard(one, one + SIZE).expect("view").len(), N);
        let (vp1, _) = syscall_counts();
        assert_eq!(vp1 - vp0, 2);

        let (vp2, _) = syscall_counts();
        assert_eq!(guard(two, two + SIZE).expect("view").len(), N);
        let (vp3, _) = syscall_counts();
        assert_eq!(vp3 - vp2, 0);

        let (vp4, _) = syscall_counts();
        writing(one, SIZE);
        let (vp5, _) = syscall_counts();
        assert_eq!(vp5 - vp4, 2);

        assert_eq!(guard(one, one + SIZE).expect("view").len(), N);
        assert_eq!(guard(two, two + SIZE).expect("view").len(), N);
        // SAFETY: block 10 of `two` is mapped.
        unsafe { ((two + 10 * BLOCK + 4) as *mut u8).write_volatile(0xAB) };
        let (vp6, _) = syscall_counts();
        assert_eq!(guard(one, one + SIZE), Some(vec![one / PAGE + 10]));
        let (vp7, _) = syscall_counts();
        assert_eq!(vp7 - vp6, 2);
        assert_eq!(guard(two, two + SIZE), Some(vec![two / PAGE + 10]));
        assert_eq!(guard(one, one + SIZE), Some(Vec::new()));
        assert_eq!(guard(two, two + SIZE), Some(Vec::new()));

        drop_views(section, &[one, two], SIZE);
    }

    #[test]
    fn unprotect_run_os_skips_uncommitted_gap_without_per_block_failures() {
        let _turn = syscall_turn();
        const N: usize = 20;
        let mut sp = SparsePlaceholder::new(N);
        sp.map_run(0, 8);
        sp.split_holes_per_block(8, 12);
        sp.map_run(12, 20);
        let (start, end) = (sp.base, sp.base + N * BLOCK);
        let base_block = start / BLOCK;

        assert_eq!(guard(start, end).expect("view").len(), N);
        assert!(!writable(start) && !writable(start + 12 * BLOCK));

        let (vp0, _) = syscall_counts();
        unprotect_run_os(base_block, base_block + N);
        let (vp1, _) = syscall_counts();
        assert!(vp1 - vp0 <= 3, "expected <=3 VirtualProtect calls, got {}", vp1 - vp0);
        assert!(writable(start) && writable(start + 7 * BLOCK));
        assert!(writable(start + 12 * BLOCK) && writable(start + 19 * BLOCK));
        title_memory_remapped(start, N * BLOCK);
    }
}

#[cfg(test)]
mod mapping_tests {
    use super::{title_memory_reading, title_memory_remapping};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    /// A change of mapping waits for a read in place that is under way, and
    /// a read in place waits for a change of mapping.
    #[test]
    fn reads_in_place_and_remappings_wait_for_each_other() {
        // A reader holds; the change does not begin until it lets go.
        let changed = Arc::new(AtomicBool::new(false));
        let reading = title_memory_reading();
        let (began, wait) = mpsc::channel();
        let change = {
            let changed = changed.clone();
            std::thread::spawn(move || {
                began.send(()).unwrap();
                let _changing = title_memory_remapping();
                changed.store(true, Ordering::SeqCst);
            })
        };
        wait.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!changed.load(Ordering::SeqCst), "the mapping changed under a read in place");
        drop(reading);
        change.join().unwrap();
        assert!(changed.load(Ordering::SeqCst));
        // A change holds; the read does not begin until it is done.
        let read = Arc::new(AtomicBool::new(false));
        let changing = title_memory_remapping();
        let (began, wait) = mpsc::channel();
        let reader = {
            let read = read.clone();
            std::thread::spawn(move || {
                began.send(()).unwrap();
                let _reading = title_memory_reading();
                read.store(true, Ordering::SeqCst);
            })
        };
        wait.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!read.load(Ordering::SeqCst), "a read in place began during a change of mapping");
        drop(changing);
        reader.join().unwrap();
        assert!(read.load(Ordering::SeqCst));
    }
}

#[cfg(test)]
mod blocks_tests {
    use super::Blocks;
    use std::collections::BTreeSet;

    /// The bit set answers as a tree of blocks does, across word ends:
    /// membership of whole ranges, and the blocks of a range in order.
    #[test]
    fn blocks_answer_as_a_tree_of_blocks() {
        let mut bits = Blocks::new();
        let mut tree = BTreeSet::new();
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |most: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % most
        };
        for step in 0..4000 {
            let (at, len) = (1000 + next(400), next(140));
            match step % 4 {
                0 => {
                    bits.extend(at..at + len);
                    tree.extend(at..at + len);
                }
                1 => {
                    bits.insert(at);
                    tree.insert(at);
                }
                _ => {
                    bits.remove(at);
                    tree.remove(&at);
                }
            }
            let (from, n) = (990 + next(420), next(200));
            let range = from..from + n;
            assert_eq!(
                bits.holds(range.clone()),
                tree.range(range.clone()).count() == n,
                "all of {range:?} at step {step}"
            );
            assert_eq!(
                bits.range(range.clone()).collect::<Vec<_>>(),
                tree.range(range.clone()).copied().collect::<Vec<_>>(),
                "the blocks of {range:?} at step {step}"
            );
        }
    }
}

#[cfg(test)]
mod port7_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    use windows_sys::Win32::System::Memory::*;

    fn rng(seed: &mut u64, n: usize) -> usize {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) as usize % n.max(1)
    }

    #[test]
    fn parts_pieces_and_ranges_agree() {
        const P: usize = 1 << SHARD_SHIFT;
        assert_eq!(shards_of(0, 0), 0);
        assert_eq!(shards_of(0, 1), 1);
        assert_eq!(shards_of(P - 1, P + 1), 0b11);
        assert_eq!(shards_of(63 * P, 65 * P), (1 << 63) | 1);
        assert_eq!(shards_of(5, 5 + SHARDS * P), u64::MAX);
        assert_eq!(pieces(P - 2, 2 * P + 3), Some(vec![(P - 2, P), (P, 2 * P), (2 * P, 2 * P + 3)]));
        assert_eq!(pieces(0, 1 << 40), None);
        let notes = Notes::new();
        let mut want: BTreeMap<usize, u64> = BTreeMap::new();
        let mut seed = 7;
        for n in 1..4000u64 {
            let page = rng(&mut seed, 70 * P);
            let mut held = notes.hold(shards_of_pages([page]), true);
            held.note(page, WHOLE, n);
            want.insert(page, n);
        }
        for _ in 0..500 {
            let first = rng(&mut seed, 70 * P);
            let last = first + rng(&mut seed, 3 * P);
            let expected: Vec<(usize, u64)> = want.range(first..last).map(|(&p, &w)| (p, w)).collect();
            assert_eq!(notes.range(first, last), expected);
            assert_eq!(notes.hold(shards_of(first, last), false).range(first, last), expected);
        }
        assert_eq!(notes.range(0, usize::MAX / 2), want.iter().map(|(&p, &w)| (p, w)).collect::<Vec<_>>());
        assert_eq!(notes.hold(u64::MAX, false).range(0, usize::MAX / 2).len(), want.len());
    }

    #[test]
    fn notes_only_go_up() {
        let mut s = Shard::new();
        assert_eq!(s.note(3, WHOLE, 9), 0);
        assert_eq!(s.note(3, 0b11, 5), 9);
        assert_eq!(s.written[&3], 9);
        assert_eq!(s.parts_since(3, 8), WHOLE);
        assert_eq!(s.note(3, 0b100, 12), 9);
        assert_eq!(s.parts_since(3, 9), 0b100);
        assert_eq!(s.note(3, WHOLE, 10), 12);
        assert_eq!(s.parts_since(3, 10), 0b100);
        assert_eq!(s.parts_since(3, 9), WHOLE);
        assert_eq!(s.written[&3], 12);
    }

    #[test]
    fn a_fresh_number_sees_every_lower_note_and_nobody_deadlocks() {
        const P: usize = 1 << SHARD_SHIFT;
        const THREADS: usize = 8;
        const ROUNDS: usize = 3000;
        static NOTES: Notes = Notes::new();
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            type Read = (usize, usize, u64, Vec<(usize, u64)>);
            let logs: Vec<(Vec<(usize, u64)>, Vec<Read>)> = std::thread::scope(|s| {
                let all: Vec<_> = (0..THREADS)
                    .map(|t| {
                        s.spawn(move || {
                            let mut seed = t as u64 * 104_729 + 3;
                            let (mut noted, mut read) = (Vec::new(), Vec::new());
                            for _ in 0..ROUNDS {
                                let first = rng(&mut seed, 200 * P);
                                if rng(&mut seed, 2) == 0 {
                                    let mut pages: Vec<usize> =
                                        (0..1 + rng(&mut seed, 6)).map(|_| first + rng(&mut seed, 3 * P)).collect();
                                    if rng(&mut seed, 4) == 0 {
                                        pages.push(rng(&mut seed, 200 * P));
                                    }
                                    let mut held = NOTES.hold(shards_of_pages(pages.iter().copied()), true);
                                    let now = NUMBER.fetch_add(1, Relaxed) + 1;
                                    for &p in &pages {
                                        held.note(p, WHOLE, now);
                                        noted.push((p, now));
                                    }
                                } else {
                                    let last = first + 1 + rng(&mut seed, 3 * P);
                                    let held = NOTES.hold(shards_of(first, last), false);
                                    let now = NUMBER.fetch_add(1, Relaxed) + 1;
                                    read.push((first, last, now, held.range(first, last)));
                                }
                            }
                            (noted, read)
                        })
                    })
                    .collect();
                all.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let mut by_page: std::collections::HashMap<usize, Vec<u64>> = Default::default();
            for (noted, _) in &logs {
                for &(p, n) in noted {
                    by_page.entry(p).or_default().push(n);
                }
            }
            by_page.values_mut().for_each(|v| v.sort_unstable());
            let mut checked = 0;
            for (_, read) in &logs {
                for (first, last, now, seen) in read {
                    let seen: std::collections::HashMap<usize, u64> = seen.iter().copied().collect();
                    for (&p, ns) in by_page.iter().filter(|(p, _)| (*first..*last).contains(*p)) {
                        let below = ns.partition_point(|n| n < now);
                        if below > 0 {
                            let wanted = ns[below - 1];
                            let got = seen.get(&p).copied().unwrap_or(0);
                            assert!(got >= wanted, "page {p}: read {got} with number {now}, note {wanted} missed");
                            checked += 1;
                        }
                    }
                }
            }
            assert!(checked > 1000, "only {checked} checks");
            done.send(()).unwrap();
        });
        wait.recv_timeout(std::time::Duration::from_secs(60)).expect("the parts' holders deadlocked");
    }

    #[test]
    fn no_write_is_lost_with_port_7() {
        let _turn = tests::light_turn();
        askers_and_a_submission(1);
        askers_and_a_submission(2);
    }

    fn askers_and_a_submission(port: u8) {
        const MEM_WRITE_WATCH: u32 = 0x20_0000;
        const PAGES: usize = 48;
        const HALF: usize = PAGES / 2;
        const THREADS: usize = 6;
        // SAFETY: fresh write-watched allocation freed below.
        let at = unsafe {
            VirtualAlloc(std::ptr::null(), PAGES * PAGE, MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH, PAGE_READWRITE)
        } as usize;
        assert!(at != 0 && at.is_multiple_of(PAGE));
        let shared_before = PORT7[P7_SHARED_NOTES].load(Relaxed);
        let skipped_before = PORT7[P7_SKIPPED].load(Relaxed);
        std::thread::scope(|s| {
            for t in 0..THREADS {
                s.spawn(move || {
                    PORT_JOURNAL_IN_TEST.set(port == 1 || t % 2 == 0);
                    let mut last = [0u64; HALF];
                    let mut seed = t as u64 * 7919 + 1;
                    for _ in 0..2500 {
                        let page = rng(&mut seed, HALF);
                        let from = page - rng(&mut seed, page.min(8) + 1);
                        let to = page + 1 + rng(&mut seed, (HALF - page).min(8));
                        // SAFETY: committed memory of ours.
                        unsafe { ((at + page * PAGE + t * 8) as *mut u64).write_volatile(1) };
                        let (now, written) = writes(at + from * PAGE, at + to * PAGE, false).expect("write-watched");
                        let number = written.iter().find(|w| w.0 == at / PAGE + page).map_or(0, |w| w.1);
                        assert!(number > last[page], "page {page}: {number} is not after {}", last[page]);
                        for l in &mut last[from..to] {
                            *l = now;
                        }
                        if rng(&mut seed, 16) == 0 {
                            wrote(at + page * PAGE, 8);
                            ask_ahead_done();
                        }
                    }
                });
            }
            for t in 0..2 {
                s.spawn(move || {
                    PORT_JOURNAL_IN_TEST.set(port == 1 || t == 0);
                    let mut seed = t as u64 * 31 + 5;
                    for _ in 0..3000 {
                        let page = HALF + rng(&mut seed, HALF);
                        let to = (page + 1 + rng(&mut seed, 4)).min(PAGES);
                        let _ = writes(at + page * PAGE, at + to * PAGE, false);
                    }
                });
            }
            s.spawn(move || {
                let mut last = [0u64; HALF];
                let mut seed = 99;
                for round in 0..400 {
                    PORT_JOURNAL_IN_TEST.set(port == 1 || round % 2 == 0);
                    let before: Vec<usize> = (0..3).map(|_| rng(&mut seed, HALF)).collect();
                    for &p in &before {
                        // SAFETY: committed memory of ours.
                        unsafe { ((at + (HALF + p) * PAGE) as *mut u64).write_volatile(round) };
                    }
                    let ranges: Vec<(usize, usize)> =
                        (0..4).map(|k| (at + (HALF + k * 6) * PAGE, at + (HALF + k * 6 + 6) * PAGE)).collect();
                    ask_once(&ranges);
                    let told = rng(&mut seed, HALF);
                    // SAFETY: committed memory of ours.
                    unsafe { ((at + (HALF + told) * PAGE + 64) as *mut u64).write_volatile(round) };
                    wrote(at + (HALF + told) * PAGE + 64, 8);
                    let mut read: Vec<usize> = before.iter().copied().chain([told]).collect();
                    read.sort_unstable();
                    read.dedup();
                    for p in read {
                        let (now, written) =
                            writes(at + (HALF + p) * PAGE, at + (HALF + p + 1) * PAGE, false).expect("write-watched");
                        let number = written.iter().find(|w| w.0 == at / PAGE + HALF + p).map_or(0, |w| w.1);
                        assert!(number > last[p], "round {round}, page {p}: {number} is not after {}", last[p]);
                        last[p] = now;
                    }
                    ask_ahead_done();
                    ask_once_end();
                }
            });
        });
        assert!(PORT7[P7_SHARED_NOTES].load(Relaxed) > shared_before);
        assert!(PORT7[P7_SKIPPED].load(Relaxed) > skipped_before);
        // SAFETY: reservation freed.
        unsafe { VirtualFree(at as *mut _, 0, MEM_RELEASE) };
        super::forget_test_pages(at, PAGES * PAGE);
    }
}

#[cfg(test)]
pub(crate) fn forget_test_pages(at: usize, len: usize) {
    if len == 0 {
        return;
    }
    let (first, last) = (at / PAGE, at.saturating_add(len).div_ceil(PAGE));
    journal().notes.forget_pages(first, last);
}
