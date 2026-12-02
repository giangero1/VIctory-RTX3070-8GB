//! Zero-overhead gameplay stall detector (`VICTORY_STALL_MS`, default `0` off; e.g. `140`).
//!
//! Tracks the time since the last `IDXGISwapChain::Present` while active frames
//! are drawing (`draws >= 200`). When a single frame stalls beyond the threshold,
//! snapshots all process threads' cycle deltas, instruction pointers, and stack
//! return addresses (using `ReadProcessMemory` under a microsecond suspend, then
//! resolving symbols only after resuming) so exact freeze causes appear in logs.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

static TITLE_BASE: AtomicU64 = AtomicU64::new(0);
static TITLE_SIZE: AtomicU64 = AtomicU64::new(0);
static PRESENT_SEQ: AtomicU64 = AtomicU64::new(0);
static PRESENT_TID: AtomicU32 = AtomicU32::new(0);
static LAST_DRAWN: AtomicU64 = AtomicU64::new(0);
static LAST_PRESENT_US: AtomicU64 = AtomicU64::new(0);
static GAMEPLAY_ACTIVE_US: AtomicU64 = AtomicU64::new(0);
static WATCH_STARTED: AtomicBool = AtomicBool::new(false);

fn start_clock() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn now_us() -> u64 {
    start_clock().elapsed().as_micros() as u64
}

fn threshold_ms() -> u64 {
    static MS: OnceLock<u64> = OnceLock::new();
    *MS.get_or_init(|| {
        std::env::var("VICTORY_STALL_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0)
    })
}

pub fn set_title_range(base: usize, size: usize) {
    TITLE_BASE.store(base as u64, Ordering::Relaxed);
    TITLE_SIZE.store(size as u64, Ordering::Relaxed);
}

/// Called once per title `Present`. Only spawns the watchdog once gameplay
/// draws (`>= 200` draws between presents) are seen.
pub(crate) fn on_present(drawn: u64) {
    if threshold_ms() == 0 {
        return;
    }
    let now = now_us();
    LAST_PRESENT_US.store(now, Ordering::Relaxed);
    PRESENT_SEQ.fetch_add(1, Ordering::Relaxed);
    // SAFETY: returns calling OS thread ID.
    PRESENT_TID.store(
        unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() },
        Ordering::Relaxed,
    );
    let prev = LAST_DRAWN.swap(drawn, Ordering::Relaxed);
    if drawn.saturating_sub(prev) >= 200 {
        GAMEPLAY_ACTIVE_US.store(now, Ordering::Relaxed);
        if !WATCH_STARTED.load(Ordering::Relaxed)
            && WATCH_STARTED
                .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            let _ = std::thread::Builder::new()
                .name("victory-stall-watch".into())
                .spawn(watch);
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: *mut c_void, cycles: *mut u64) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationThread(
        thread: *mut c_void,
        class: i32,
        out: *mut c_void,
        len: u32,
        returned: *mut u32,
    ) -> i32;
}

struct Symbols {
    from_address: unsafe extern "system" fn(*mut c_void, u64, *mut u64, *mut u8) -> i32,
    process: *mut c_void,
}

impl Symbols {
    fn load() -> Option<Self> {
        use windows_sys::Win32::System::LibraryLoader::{
            GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExA,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        type Options = unsafe extern "system" fn(u32) -> u32;
        type Initialize = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
        // SAFETY: system library and documented dbghelp entry points.
        unsafe {
            let module = LoadLibraryExA(
                c"dbghelp.dll".as_ptr().cast(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if module.is_null() {
                return None;
            }
            let options: Options =
                std::mem::transmute(GetProcAddress(module, c"SymSetOptions".as_ptr().cast())?);
            let initialize: Initialize =
                std::mem::transmute(GetProcAddress(module, c"SymInitializeW".as_ptr().cast())?);
            let from_address = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(*mut c_void, u64, *mut u64, *mut u8) -> i32,
            >(GetProcAddress(module, c"SymFromAddr".as_ptr().cast())?);
            let process = GetCurrentProcess();
            options(0x2 | 0x4 | 0x200);
            let beside = std::env::current_exe()
                .ok()
                .and_then(|p| Some(p.parent()?.to_path_buf()))
                .unwrap_or_default();
            let beside: Vec<u16> =
                std::os::windows::ffi::OsStrExt::encode_wide(beside.as_os_str())
                    .chain([0])
                    .collect();
            initialize(process, beside.as_ptr(), 1);
            Some(Self {
                from_address,
                process,
            })
        }
    }

    fn sym(&self, addr: usize) -> Option<(String, u64)> {
        const NAME: usize = 84;
        const ROOM: usize = 256;
        let mut info = [0u64; (NAME + ROOM) / 8 + 1];
        let at = info.as_mut_ptr().cast::<u8>();
        let mut off = 0u64;
        // SAFETY: `SYMBOL_INFO` header + buffer.
        unsafe {
            at.cast::<u32>().write(88);
            at.add(80).cast::<u32>().write(ROOM as u32);
            if (self.from_address)(self.process, addr as u64, &mut off, at) == 0 {
                return None;
            }
            let name = std::ffi::CStr::from_ptr(at.add(NAME).cast())
                .to_string_lossy()
                .into_owned();
            Some((name, off))
        }
    }
}

fn format_addr(addr: usize, symbols: Option<&Symbols>, cache: &mut HashMap<usize, String>) -> String {
    if let Some(cached) = cache.get(&addr) {
        return cached.clone();
    }
    let title_base = TITLE_BASE.load(Ordering::Relaxed) as usize;
    let title_size = TITLE_SIZE.load(Ordering::Relaxed) as usize;
    let formatted = if title_base != 0 && addr >= title_base && addr < title_base.saturating_add(title_size) {
        format!("title+{:#x}", addr - title_base)
    } else {
        use windows_sys::Win32::System::LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW,
        };
        let mut module = std::ptr::null_mut();
        let mut path = [0u16; 260];
        // SAFETY: plain module address lookup.
        let (file, off, ours) = unsafe {
            let flags =
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if GetModuleHandleExW(flags, addr as *const u16, &mut module) == 0 {
                ("?".to_string(), addr, false)
            } else {
                let len = GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize;
                let path = String::from_utf16_lossy(&path[..len]);
                let file = path.rsplit('\\').next().unwrap_or("?").to_string();
                let ours = module == GetModuleHandleW(std::ptr::null());
                (file, addr - module as usize, ours)
            }
        };
        if let Some((name, disp)) = symbols.filter(|_| ours || file.eq_ignore_ascii_case("ntdll.dll") || file.eq_ignore_ascii_case("KERNEL32.DLL") || file.eq_ignore_ascii_case("KERNELBASE.dll")).and_then(|s| s.sym(addr)) {
            let short = name
                .replace("victory_gpu::", "gpu::")
                .replace("victory_hle::modules::", "hle::");
            if ours {
                format!("{short}+{disp:#x}")
            } else {
                format!("{}!{short}+{disp:#x}", file.strip_suffix(".dll").unwrap_or(&file))
            }
        } else {
            format!("{}+{off:#x}", file.strip_suffix(".dll").unwrap_or(&file))
        }
    };
    cache.insert(addr, formatted.clone());
    formatted
}

fn is_code_ptr(addr: usize) -> bool {
    if !(0x1_0000..=0x7fff_ffff_ffff).contains(&addr) {
        return false;
    }
    let title_base = TITLE_BASE.load(Ordering::Relaxed) as usize;
    let title_size = TITLE_SIZE.load(Ordering::Relaxed) as usize;
    if title_base != 0 && addr >= title_base && addr < title_base.saturating_add(title_size) {
        return true;
    }
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleHandleExW,
    };
    let mut module = std::ptr::null_mut();
    // SAFETY: safe address query with unchanged refcount.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            addr as *const u16,
            &mut module,
        ) != 0
    }
}

struct ThreadSnap {
    tid: u32,
    name: String,
    start: usize,
    cycles_0: u64,
    cycles_1: u64,
    rip: usize,
    stack: [usize; 8],
    has_title: bool,
}

fn capture_stall(gap_ms: u64, seq: u64, symbols: Option<&Symbols>) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext, ReadProcessMemory,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetThreadDescription,
        OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION,
        THREAD_SUSPEND_RESUME,
    };
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);

    static DUMPS: AtomicU32 = AtomicU32::new(0);
    if DUMPS.fetch_add(1, Ordering::Relaxed) >= 24 {
        return;
    }

    let me = unsafe { GetCurrentThreadId() };
    let own = unsafe { GetCurrentProcessId() };
    let proc_handle = unsafe { GetCurrentProcess() };
    let mut threads: Vec<(u32, *mut c_void, u64, String, usize)> = Vec::new();

    // SAFETY: Toolhelp thread snapshot of our own process.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(snap, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == own && entry.th32ThreadID != me {
                let h = OpenThread(
                    THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                    0,
                    entry.th32ThreadID,
                );
                if !h.is_null() {
                    let mut c0 = 0u64;
                    QueryThreadCycleTime(h, &mut c0);
                    let mut start = 0usize;
                    NtQueryInformationThread(h, 9, (&raw mut start).cast(), 8, std::ptr::null_mut());
                    let mut name_ptr = std::ptr::null_mut();
                    let mut name = String::new();
                    if GetThreadDescription(h, &mut name_ptr) >= 0 && !name_ptr.is_null() {
                        let len = (0..).take_while(|&i| *name_ptr.add(i) != 0).count();
                        name = String::from_utf16_lossy(std::slice::from_raw_parts(name_ptr, len));
                        LocalFree(name_ptr.cast());
                    }
                    threads.push((entry.th32ThreadID, h, c0, name, start));
                }
            }
            more = Thread32Next(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }

    std::thread::sleep(Duration::from_millis(15));

    let title_base = TITLE_BASE.load(Ordering::Relaxed) as usize;
    let title_size = TITLE_SIZE.load(Ordering::Relaxed) as usize;
    let mut snaps: Vec<ThreadSnap> = Vec::with_capacity(threads.len());

    for (tid, h, c0, name, start) in threads {
        let mut c1 = 0u64;
        let mut raw_stack = [0usize; 64];
        let mut rip = 0usize;
        // SAFETY: suspend briefly to read control context + stack via ReadProcessMemory,
        // with zero heap allocation or symbol lock while suspended.
        unsafe {
            QueryThreadCycleTime(h, &mut c1);
            let mut ctx = Aligned(std::mem::zeroed());
            ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64;
            if SuspendThread(h) != u32::MAX {
                if GetThreadContext(h, &mut ctx.0) != 0 {
                    rip = ctx.0.Rip as usize;
                    let sp = (ctx.0.Rsp as usize) & !7;
                    let mut got = 0usize;
                    let _ = ReadProcessMemory(
                        proc_handle,
                        sp as *const _,
                        raw_stack.as_mut_ptr().cast(),
                        size_of_val(&raw_stack),
                        &mut got,
                    );
                }
                ResumeThread(h);
            }
            CloseHandle(h);
        }
        let mut stack = [0usize; 8];
        let mut out_i = 0;
        let mut has_title = title_base != 0
            && ((rip >= title_base && rip < title_base + title_size)
                || (start >= title_base && start < title_base + title_size));
        for &w in &raw_stack {
            if is_code_ptr(w) {
                if title_base != 0 && w >= title_base && w < title_base + title_size {
                    has_title = true;
                }
                if out_i < stack.len() {
                    stack[out_i] = w;
                    out_i += 1;
                }
            }
        }
        snaps.push(ThreadSnap {
            tid,
            name,
            start,
            cycles_0: c0,
            cycles_1: c1,
            rip,
            stack,
            has_title,
        });
    }

    let present_tid = PRESENT_TID.load(Ordering::Relaxed);
    // Prioritize spinning threads, present/title-main, title threads, and key Victory/HLE threads.
    snaps.sort_by_key(|s| {
        let dc = s.cycles_1.saturating_sub(s.cycles_0);
        let pinned = s.tid == present_tid || s.name == "title-main";
        let key_name = !s.name.is_empty();
        (
            std::cmp::Reverse(pinned),
            std::cmp::Reverse(dc > 500_000),
            std::cmp::Reverse(s.has_title),
            std::cmp::Reverse(key_name),
            std::cmp::Reverse(dc),
        )
    });

    let mut cache = HashMap::new();
    let mut summary = String::new();
    for s in snaps.into_iter().take(12) {
        let dc_k = s.cycles_1.saturating_sub(s.cycles_0) / 1000;
        let rip_s = format_addr(s.rip, symbols, &mut cache);
        let start_s = format_addr(s.start, symbols, &mut cache);
        let stk: Vec<String> = s
            .stack
            .iter()
            .copied()
            .filter(|&a| a != 0)
            .take(5)
            .map(|a| format_addr(a, symbols, &mut cache))
            .collect();
        use std::fmt::Write as _;
        let _ = write!(
            summary,
            "\n  tid={} name={:?} start={} dkcycles={} rip={} stack=[{}]",
            s.tid,
            s.name,
            start_s,
            dc_k,
            rip_s,
            stk.join(" | ")
        );
    }
    tracing::warn!(
        gap_ms,
        seq,
        present_tid,
        "STALL DETECTED during gameplay (>={} ms without Present):{}",
        threshold_ms(),
        summary
    );
}

fn watch() {
    let thresh_us = threshold_ms().saturating_mul(1000);
    let mut last_dumped_seq = 0u64;
    let mut last_dump_at = Instant::now() - Duration::from_secs(10);
    let mut symbols: Option<Option<Symbols>> = None;
    loop {
        std::thread::sleep(Duration::from_millis(30));
        let now = now_us();
        let active_us = GAMEPLAY_ACTIVE_US.load(Ordering::Relaxed);
        // Only watch while in or within 5 s of active gameplay draws.
        if active_us == 0 || now.saturating_sub(active_us) > 5_000_000 {
            continue;
        }
        let last_p = LAST_PRESENT_US.load(Ordering::Relaxed);
        let seq = PRESENT_SEQ.load(Ordering::Relaxed);
        let gap_us = now.saturating_sub(last_p);
        if gap_us >= thresh_us
            && seq != last_dumped_seq
            && last_dump_at.elapsed() >= Duration::from_millis(900)
        {
            last_dumped_seq = seq;
            last_dump_at = Instant::now();
            let syms = symbols.get_or_insert_with(Symbols::load).as_ref();
            capture_stall(gap_us / 1000, seq, syms);
        }
    }
}
