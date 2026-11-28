# VIctory-RTX3070-8GB (`v2`)

An experimental, community-tuned compatibility layer for **8 GB NVIDIA RTX GPUs (RTX 3070 8 GB, Wave32)** — built on **`trustno1-coder/VIctory-NVIDIA` (`foxhound` + `skornuta` memory stack + `VIctory-MnK-patches`)** with **RTX 3070 8 GB anti-paging VRAM limits** that eliminate 400–590 ms Windows VRAM spikes while doubling native prologue FPS over `v1`.

> *(Looking for the older, conservative Milestone 12 codebase? It is preserved at tag [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable).)*

> [!IMPORTANT]
> **Legal & Asset Notice (No Game Files Included)**
> - **This repository contains no game files, executables, `.rpf` archives, saves, encryption keys, pre-warmed shader/pipeline caches, binaries, or screenshots.**
> - You must supply **your own legally obtained dump** of the title (`Xbox Series v1.0.2.1`) stored outside this repository.
> - This is an independent compatibility research project and is **not affiliated with, endorsed by, or supported by Rockstar Games, Take-Two Interactive, Microsoft, or NVIDIA**.
> - Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).

---

## Screenshots (`v2` on RTX 3070 8 GB, FrameGen OFF)

| Prison Cell (`22.8 FPS` / `43.9 ms`) | Sunlit Cell Gate (`26.5 FPS` / `37.2 ms`) | Open Water Boat (`21.6 FPS` / `46.3 ms`) |
| :---: | :---: | :---: |
| ![Prison Cell 22.8 FPS](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v2-22fps.jpg) | ![Prison Gate 26.5 FPS](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-gate-v2-26fps.jpg) | ![Open Water Boat 21.6 FPS](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v2-21fps.jpg) |

---

## Verified Benchmark System & Results (`v1` vs `v2`)

Tested on Windows 10 across a 34-minute run after warming shaders:
- **CPU:** AMD Ryzen 7 5800X3D
- **RAM:** 32 GB DDR4
- **GPU:** NVIDIA GeForce RTX 3070 8 GB (Wave32)
- **OS:** Windows 10 (build 19045) with Microsoft D3D12 Agility SDK (`D3D12\D3D12Core.dll`, SM `6.8`)
- **Settings (`Play-SeriesS-3070.cmd`):** Series S profile + `DLSS Quality` (`720p -> 1080p`), FrameGen **OFF**, `VICTORY_POOL_SMALL=1`, `VICTORY_TEXTURE_ROOM_PERCENT=75`, `VICTORY_SLOT_EVICT_PERCENT=75`, `VICTORY_CARD_ROOM_FOR_TARGETS_MB=1024`, `VICTORY_CARD_WINDOWS_MB=256`, `VICTORY_HOST_WAVE=32`

| Scene / Metric | Old `v1` (`v1-m12-stable`) | New `v2` (`trustno1` + 8 GB Anti-Dip) |
| --- | --- | --- |
| **Prison Cell (`5,899 draws`)** | `11.3 FPS` (`88.7 ms/f`) | **`22.8 FPS` (`43.9 ms/f`)** |
| **Prison Hallway / Gate (`3,147 draws`)** | `14.2 FPS` (`70.6 ms/f`) | **`26.5 FPS` (`37.2 ms/f`)** |
| **Settled Frame Time (Tail)** | `83.8–92.8 ms` (`10.8–11.9 FPS`) | **`47.9–56.3 ms` median (`18.3–21.7 FPS`)** |
| **VRAM Paging Spikes on 8 GB** | *No thin-list fast path* | **`0` frames over `100 ms`** in settled tail (`60.7–84.6 ms` max; down from `400–590 ms` spikes before `75%` VRAM caps) |

---

## Known Issues & Work in Progress

- **`VICTORY_THIN=1` Trade-off:** Fast multi-threaded list recording uses `VICTORY_THIN=1`, which carries the upstream warning **`THIN LISTS (HEADS MAY BE MISSING)`** in `F1` — occasional missing/popping objects or cutscenes hitches can still occur.
- **Broken & Untranslated Shaders:** Upstream notes `~225` untranslatable shader containers (including `22` Wave64-only compute programs with no Wave32 lowering). Occasional broken shaders, missing geometry, or texture/lighting glitches remain.
- **Skipped Ray Tracing & Heavy Passes:** Real RT bounce lighting is off (`VICTORY_BVH_BUILDER=0`; heat-haze and decal defrag are skipped in `VICTORY_LEAVE_OUT`), using `VICTORY_AMBIENT` / `VICTORY_AMBIENT_SPECULAR` fallback approximations.
- **Series S `540p` Mode Requires DLSS:** `F1 -> SERIES S PICTURE` supports `1080p (DLAA)`, `720p (Quality)`, `626p (Balanced)`, and `540p (Performance)` when DLSS is on. Without DLSS, `540p` crashes the game's FidelityFX path (`0xc0000094`).
- **Experimental Scope:** Primarily verified through menus, opening intro, and prison prologue; later open-world sections are still WIP.

---

## Why the RTX 3070 8 GB Overrides Matter (`scripts/rtx3070-8gb.ps1`)

Upstream `play-foxhound.ps1` was tuned around 12 GB+ cards (RTX 4070 / RTX 5070 / RTX 5080). Left uncapped on an 8 GB Win10 card, VRAM climbs past `7,150 MB` while Windows' DXGI local budget shrinks to `~5,500–5,950 MB`, triggering heavy WDDM paging (`400–590 ms` stalls and `1.6 s` allocation waits).

Our launchers fix this **without breaking shader/pipeline caches** by overriding six runtime flags:

| Override | Value | Effect on RTX 3070 8 GB |
| --- | --- | --- |
| `VICTORY_POOL_SMALL` | `1` | Packs small textures into 4 KiB-aligned blocks instead of wasting 64 KiB slabs (`play-foxhound.ps1` forced `0`) |
| `VICTORY_TEXTURE_ROOM_PERCENT` | `75` | Caps index-picked texture pool allocations around ~75% (`~5.4 GB`) before hitting DXGI budget limits |
| `VICTORY_SLOT_EVICT_PERCENT` | `75` | Evicts idle host texture copies above 75% down to 65% instead of waiting until 85% |
| `VICTORY_CARD_ROOM_FOR_TARGETS_MB` | `1024` | Reserves 1 GB headroom for render targets and swapchain buffers |
| `VICTORY_CARD_WINDOWS_MB` | `256` | Caps card mirror windows so 8 GB cards don't over-commit |
| `VICTORY_HOST_WAVE` | `32` | Keeps shaders aligned with NVIDIA Wave32 |

---

## Requirements

- **OS:** Windows 10 x64 or Windows 11 x64
- **GPU:** NVIDIA GeForce RTX 3070 8 GB (or other 8 GB RTX Ampere/Turing card)
- **RAM:** 32 GB recommended (SSD + adequate Windows pagefile)
- **Toolchain (if building from source):** Rust (`rust-toolchain.toml`) + Visual Studio Build Tools (MSVC C++ x64)
- **Windows 10 Important Requirement (`D3D12\D3D12Core.dll`):** Windows 10 stops at SM 6.5; translated shaders need SM 6.6+. Run `target\release\victory.exe get-d3d12` (or `scripts\get-d3d12.ps1`) to place Microsoft's D3D12 Agility SDK into `D3D12\` beside `victory.exe`.

---

## Quick Start

1. **Clone & configure local paths (`victory.toml` — ignored by git):**
   ```powershell
   git clone https://github.com/giangero1/VIctory-RTX3070-8GB.git
   cd VIctory-RTX3070-8GB
   copy victory.example.toml victory.toml
   ```
   Set `game_dir`, `cache_dir`, and `data_dir` in `victory.toml` outside the repository.

2. **Build `victory.exe` (or drop a matching release `victory.exe` into `target\release\`):**
   ```powershell
   # Recommended on AMD Ryzen 5000 / 5800X3D (Zen 3):
   $env:RUSTFLAGS = "-C target-cpu=znver3"
   cargo build --release --locked -p victory
   ```

3. **Fetch external runtime SDKs (first time only, never committed to git):**
   - **Windows 10 only:** `.\target\release\victory.exe get-d3d12`
   - **NVIDIA DLSS (`~70 MB` from NVIDIA GitHub):** Run **`.\Get-NVIDIA-DLSS.cmd`**
   - **AMD FSR 3.1 FrameGen (`~30 MB` from AMD GitHub, optional for RTX 30-series):** Run **`.\Get-AMD-FSR.cmd`**

4. **Pre-warm shaders & pipelines (strongly recommended before first launch):**
   ```cmd
   Warm-Shaders-3070.cmd
   ```
   *(First cold boot without warming shows heavy stuttering or missing/black scenes while ~25,760 shaders compile. Progress saves incrementally if stopped early.)*

5. **Launch with an RTX 3070 8 GB profile:**
   - **`Play-SeriesS-3070.cmd`** *(Recommended)* — Series S + DLSS Quality (`720p -> 1080p`), FrameGen OFF (best native pacing & zero Streamline FG overhead).
   - **`Play-SeriesS-3070-FSR3-FG.cmd`** — Series S + DLSS Quality + built-in **AMD FSR 3.1 `2x` Frame Generation** (native FrameGen option for RTX 20/30 cards).
   - **`Play-SeriesS-3070-MFG.cmd`** — Series S + DLSS Quality + optional **MFG Unlocker** mod (`2x` DLSS FrameGen for RTX 20/30 cards; `Backspace` opens its mod menu).
   - **`Play-SeriesX-3070.cmd`** — Series X (`1080to1440` + DLSS Quality, heavier on 8 GB VRAM).

---

## Controls & In-Game Menus

- **`F1`** — Live settings menu (`CONSOLE`, `SERIES S PICTURE` `1080p`/`720p`/`626p`/`540p`, `DLSS`, `FRAME GENERATION`, `PRELOAD SHADERS`, and **`MOUSE AND KEYBOARD`** + **`KEY BINDINGS`**). Opening `F1` automatically frees the mouse cursor.
- **`F3`** — On-screen performance stats HUD (FPS, frame time, draws, GPU/CPU prep, VRAM).

---

## Credits & Upstream Attribution (`GPL-3.0-or-later`)

- **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** — `v2` base, `F1`/`F3` menus, DLSS Streamline integration, AMD FSR 3.1 fallback, `MFG Unlocker` support, `VICTORY_POOL_SMALL`, memory-stack defaults, and launcher fetchers.
- **[readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound)** — Multi-threaded `VICTORY_THIN=1` recording, `PORT_CONSTANTS`, `PORT_DESCRIPTORS`, and card compares.
- **[Marvisak/VIctory](https://github.com/Marvisak/VIctory)** — Core Xbox Series loader, HLE services, D3D12 backend, and shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)** — NVIDIA Wave32 lowering, `sampler_order`, and GPU/VRAM optimizations.
- **[skornuta/victory-memory-stack](https://github.com/skornuta/victory-memory-stack)** — `VICTORY_SLOT_EVICT`, `VICTORY_ALLOCATOR_TRIM`, and `VICTORY_BUDGET_PACK`.
- **[soldsawn/victory-nvidia-8gb](https://github.com/soldsawn/victory-nvidia-8gb)** — `v1` 8 GB Wave32 baseline & `VICTORY_CARD_WINDOWS_MB=256`.
- **[ItsMK1/VIctory-MnK-patches](https://github.com/ItsMK1/VIctory-MnK-patches)** — Native Mouse & Keyboard bindings.
- **Additional contributors:** `myokex`, `avatarmanz`, `Joshua Odom`, `Spexivus`, `joroyt`, `tightfall`, `kamiloj9`, `belobug`, `god489`, `dexnom`, `zm0kiemedia`.

## License

Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**. See [LICENSE](LICENSE).
