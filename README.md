# VIctory-RTX3070-8GB

An experimental, community-tuned fork of [VIctory](https://github.com/Marvisak/VIctory) (built on `GPL-3.0-or-later` community NVIDIA 8 GB work) tuned to stay inside an **8 GB NVIDIA RTX GPU (RTX 3070 8 GB, Wave32)** VRAM budget with warm-cache stability and readable indoor/outdoor lighting. **This is an early work in progress — broken shaders, texture issues, skipped ray tracing, and low framerates still apply.**

> [!IMPORTANT]
> **Legal & Asset Notice (No Game Files Included)**
> - **This repository contains no game files, executables, `.rpf` archives, saves, encryption keys, pre-warmed shader/pipeline caches, binaries, or screenshots.**
> - You must supply **your own legally obtained dump** of the title (`Xbox Series v1.0.2.1`) stored outside this repository.
> - This is an independent compatibility research project and is **not affiliated with, endorsed by, or supported by Rockstar Games, Take-Two Interactive, Microsoft, or NVIDIA**.
> - Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).

---

## Verified Benchmark System & Results

Tested locally with **Zero Cache Breaks** on:
- **CPU:** AMD Ryzen 7 5800X3D (built with `RUSTFLAGS="-C target-cpu=znver3"`)
- **RAM:** 32 GB DDR4
- **GPU:** NVIDIA GeForce RTX 3070 8 GB (Wave32)
- **OS:** Windows 10 (build 19045) with Microsoft DirectX 12 Agility SDK `1.614.1` (`D3D12\D3D12Core.dll` next to `victory.exe`)
- **Profile:** Series S (`--console series-s`, 1080p)

| Scene / Metric | Measured Result (`Play-SeriesS.cmd`) |
| --- | --- |
| **Prison Cell (Indoors)** | **`10.8–11.9 FPS`** settled (`11.3 FPS` / `88.7 ms/frame` @ `5,173 draws/frame`) |
| **Prison Hallway (Traversal)** | Up to **`14.2 FPS`** (`70.6 ms/frame` @ `3,432 draws/frame`) |
| **Shader & Pipeline Cache** | Warm steady state: `hits=3352 misses=0` (no mid-frame compile hitches) |
| **VRAM Footprint (8 GB Card)** | **`5,853 MiB` settled avg** / **`7,073 MiB` peak** (clean headroom inside 8 GB) |
| **Visuals & Streaming (WIP)** | Improved 8 GB memory stability, but **broken/untranslated shaders, late texture pop-in/low-mip surfaces, and skipped RT lighting remain** |

---

## Screenshots

| Prison Cell (`11.3 FPS`) | Prison Hallway (`14.2 FPS`) |
| :---: | :---: |
| ![Prison Cell 11.3 FPS](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-11fps.jpg) | ![Prison Hallway 14.2 FPS](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hallway-14fps.jpg) |

| Diner Intro (`NINE MONTHS AGO`) | Diner Interior | Sunlit Prison Cell (`10.8 FPS`) |
| :---: | :---: | :---: |
| ![Diner Intro NINE MONTHS AGO](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/diner-intro.png) | ![Diner Interior](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/diner-interior.png) | ![Sunlit Prison Cell 10.8 FPS](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-sunlit-10fps.png) |

---

## Known Issues & Work in Progress

- **Broken & Untranslated Shaders:** Several console shaders still fail to translate cleanly or show rendering bugs (for example Wave32/Wave64 lowering edge cases, 64-bit image atomics, and merged geometry stages). Missing geometry, broken shaders, and visual glitches still happen.
- **Texture Pop-In, Low Mips & Texture Glitches:** Even with `VICTORY_LEVELS_ON_DEMAND=0`, late texture/mip pop-in, fuzzy/low-resolution surfaces, and occasional texture glitches still occur during streaming. `VICTORY_TEXTURE_DROP_MIPS=1` also intentionally drops top mip levels so scenes fit inside an 8 GB VRAM budget.
- **Skipped Ray Tracing & Approximated Lighting:** Heavy/broken RT pipelines are skipped via `scripts/rt_off_hashes.txt` (`VICTORY_SKIP_PIPELINES`). Real ray-traced bounce lighting and RT shadows are **not active**; shaded rooms use a tuned ambient fill (`VICTORY_AMBIENT`, `VICTORY_AMBIENT_AIR`, `VICTORY_AMBIENT_SKY`) as a workaround.
- **Experimental Framerate & Coverage:** Measured at **`~10.8–14.2 FPS`** in the opening prologue rooms (`Series S 1080p` profile). Beyond the menu, diner intro, and prison prologue, later areas remain largely untested and may crash or exhaust 8 GB VRAM.

---

## What Makes This Fork Run Better on 8 GB Cards

Built cleanly over the Milestone 12 RTX 3070 8 GB baseline (`2924edf9`) with five conservative stability & hygiene improvements that **keep existing warm shader/pipeline caches 100% compatible**:

1. **Tight 8 GB VRAM Windowing:** Bounds dynamic card windows (`VICTORY_CARD_WINDOWS_MB=256`), reserves room for render targets (`VICTORY_CARD_ROOM_FOR_TARGETS_MB=512`), drops top texture mips (`VICTORY_TEXTURE_DROP_MIPS=1`) to trade peak sharpness for 8 GB fit, and skips redundant idle texture teardown (`let_go_idle`).
2. **Wave32 RTX 3070 Shader Alignment:** Locks shader compilation & runtime execution to `VICTORY_HOST_WAVE=32` (`VICTORY_HOST_MAX_WAVE=32`), preventing Wave64 register pressure spikes and avoiding broken re-translates.
3. **Long-Session Descriptor Hygiene:** Zeroes placed-view padding words and caps ownerless view accumulation at `1,048,576` (`VICTORY_OWNERLESS_VIEWS`) to curb memory/handle growth over longer runs.
4. **Smoother Frame Pacing Under Streaming:** Sets DirectStorage decompression workers below normal priority (`VICTORY_DSTORAGE_PRIORITY=-1`) so background streaming steals fewer cycles from the frame submission thread.
5. **Readable Fallback Lighting:** Uses gentle sky/air ambient fill (`VICTORY_AMBIENT=0.8`) with a violet/magenta probe spike filter in `ambient.rs` and skips known problematic RT pipelines (`scripts/rt_off_hashes.txt`) so shaded rooms remain visible despite missing RT GI.

---

## Requirements

- **OS:** Windows 10 x64 or Windows 11 x64
- **GPU:** NVIDIA GeForce RTX 3070 8 GB (or other 8 GB DX12 SM 6.6 + Mesh Shader GPU)
- **RAM:** 32 GB recommended (ensure an adequate Windows pagefile; see Task Manager **Committed** memory if Windows error `1455` appears)
- **Toolchain:** Rust (`rust-toolchain.toml`) + Visual Studio Build Tools (MSVC x64)
- **Windows 10 Important Requirement (`D3D12\D3D12Core.dll`):** Windows 10's inbox Direct3D 12 runtime stops at **Shader Model 6.5**, whereas translated shaders require **Shader Model 6.6**. Before running on Windows 10, place **Microsoft Direct3D 12 Agility SDK `1.614.1`** (`D3D12\D3D12Core.dll` and `D3D12\d3d12SDKLayers.dll` from NuGet `Microsoft.Direct3D.D3D12`) in a `D3D12\` folder next to `victory.exe`. *(Windows 11 already includes SM 6.6+ natively.)*

---

## Quick Start (Build & Play)

1. **Clone & install git asset-policy hooks:**
   ```powershell
   git clone https://github.com/giangero1/VIctory-RTX3070-8GB.git
   cd VIctory-RTX3070-8GB
   cargo xtask install-hooks
   ```

2. **Configure local paths (`victory.toml` — ignored by git):**
   ```powershell
   copy victory.example.toml victory.toml
   ```
   Edit `victory.toml` so `game_dir`, `cache_dir`, and `data_dir` point to your folders outside the repo:
   ```toml
   [paths]
   game_dir = 'D:\Games\YourTitleDump'
   cache_dir = 'D:\Games\YourTitleDump\.victory-cache'
   data_dir = 'D:\Games\YourTitleDump\.victory-data'
   ```

3. **Build the release binary:**
   ```powershell
   # Optional on Ryzen 5000 / Zen 3 CPUs (such as 5800X3D):
   $env:RUSTFLAGS = "-C target-cpu=znver3"
   cargo build --release --bin victory
   ```
   *(If using Windows 10, remember to copy `D3D12\D3D12Core.dll` into `target\release\D3D12\` — or wherever `victory.exe` lives.)*

4. **Pre-warm shaders (recommended before first launch):**
   ```powershell
   .\Warm-Shaders.cmd
   ```

5. **Launch the game:**
   - **Recommended for RTX 3070 8 GB:** Double-click or run **`.\Play-SeriesS.cmd`** (Series S 1080p profile — verified `10.8–14.2 FPS` cleanly under 8 GB VRAM).
   - **Optional Series X test profile:** Run **`.\Play-SeriesX.cmd`** (higher internal resolution targets; tighter 8 GB VRAM headroom).

### Launcher Options (`scripts/play-rtx3070-8gb.ps1`)

Both `Play-SeriesS.cmd` and `Play-SeriesX.cmd` forward any flags directly to `scripts\play-rtx3070-8gb.ps1`:

- `-Mouse` — Enable keyboard + mouse stand-in camera/gamepad (`VICTORY_MOUSE=1`)
- `-Borderless` / `-WindowPercent 88` — Borderless window mode
- `-Resolution 1920x1080` — Cap resolution ladder (`VICTORY_RESOLUTION`)
- `-AutoMenu` — Auto-press `A` through startup menus (`VICTORY_BENCH_AUTO_A=1`)
- `-NoAmbient` — Disable fallback ambient fill
- `-ComparePieces` — Opt into `1 MiB` chunked shadow compares (`VICTORY_COMPARE_PIECES=1`)
- `-DryRun` — Print resolved paths and launch command without starting the game

---

## How to Pre-Warm Shaders & Pipelines

VIctory uses a **two-stage cache** stored under `cache_dir` (from `victory.toml`):

### Stage 1 — Offline CPU Shader Translation (`Warm-Shaders.cmd`)
Before launching the game, run **`.\Warm-Shaders.cmd`** (or `.\scripts\warm-rtx3070.ps1 -Jobs 8`).

This sets:
- `VICTORY_HOST_WAVE=32`
- `VICTORY_HOST_MAX_WAVE=32`

and executes:
```powershell
victory.exe translate --warm all --jobs 8 "<your-game-dir>"
```

**Why Wave32 matters:** `victory-shader`'s `translation_fingerprint()` hashes `host_max_wave()`, `VICTORY_SHADER_SOURCE_HASH`, `VICTORY_VIEW_LIMIT`, `VICTORY_SHADER_SWITCHES`, and build mode (`release` vs `diag`). Running `Warm-Shaders.cmd` guarantees the pre-translated DXIL binaries stored in `<cache_dir>\shaders\` match `Play-SeriesS.cmd` / `Play-SeriesX.cmd` 1-to-1.

> **Tip:** To cap warm-up time for a quick partial warm, pass `-Seconds 180` (`VICTORY_WARM_SECONDS=180`).

### Stage 2 — Automatic GPU Pipeline Warming (`<cache_dir>\pipelines\`)
Direct3D 12 Pipeline State Objects (PSOs) depend on your live NVIDIA driver and cannot be compiled offline without a D3D12 device.
- On your **first boot** into the menu, opening cutscene, and early rooms, VIctory compiles the required D3D12 PSOs on background workers and saves them to `<cache_dir>\pipelines\host-pipelines.bin`.
- Expect lower FPS (`~1–5 FPS` bursts) while new areas compile pipelines for the very first time; wait a couple of minutes for gameplay to settle (`misses=0`).
- From your **second run onward**, both `<cache_dir>\shaders\` and `<cache_dir>\pipelines\` are warm and load automatically!

> **Keep your cache intact:** Do not switch between `release` and `diag`, change `VICTORY_HOST_WAVE`, or enable debug shader switches if you want to keep hitting your existing warm cache without recompiling.

---

## Tuned Environment Defaults (`scripts/play-rtx3070-8gb.ps1`)

| Variable | Value | Purpose on RTX 3070 8 GB |
| --- | --- | --- |
| `VICTORY_HOST_WAVE` / `VICTORY_HOST_MAX_WAVE` | `32` | Target NVIDIA Wave32 without shader cache mismatch |
| `VICTORY_CARD_WINDOWS_MB` | `256` | Prevents 8 GB VRAM over-commit in card mirror windows |
| `VICTORY_CARD_ROOM_FOR_TARGETS_MB` | `512` | Reserves headroom for frame render targets |
| `VICTORY_TEXTURE_DROP_MIPS` | `1` | Drops top texture mip levels to stay inside 8 GB VRAM (reduces peak sharpness) |
| `VICTORY_LEVELS_ON_DEMAND` | `0` | Disables strict on-demand mip streaming (late texture pop-in can still happen under bandwidth/VRAM load) |
| `VICTORY_OWNERLESS_VIEWS` | `1048576` | Caps ownerless descriptor growth over long sessions |
| `VICTORY_DSTORAGE_PRIORITY` | `-1` | Keeps DirectStorage workers below normal priority |
| `VICTORY_AMBIENT` / `VICTORY_AMBIENT_AIR` / `VICTORY_AMBIENT_SKY` | `0.8` / `1` / `0.36,0.05,0.4` | Balanced ambient fill when RT GI pipelines are skipped |
| `VICTORY_SKIP_PIPELINES` | `scripts/rt_off_hashes.txt` | Skips non-essential RT pipelines for RTX 3070 playability |

---

## Controls (Keyboard Stand-In When No XInput Pad Connected)

| Keys | Xbox Pad Input |
| --- | --- |
| `W A S D` / `I J K L` | Left / Right stick (or pass `-Mouse` for mouse camera) |
| Arrow keys | D-pad |
| `Enter`, `Backspace`, `X`, `Y` | `A`, `B`, `X`, `Y` |
| `Q` / `E`, `Z` / `C` | Bumpers (`LB`/`RB`), Triggers (`LT`/`RT`) |
| `F` / `H` | Left / Right stick click (`LS`/`RS`) |
| `Esc`, `Tab` | Menu, View |

---

## Credits & Upstream Attribution

This project stands on the shoulders of the open-source `VIctory` community (`GPL-3.0-or-later`):

- **[Marvisak/VIctory](https://github.com/Marvisak/VIctory)** — Core Xbox Series loader, runtime HLE services, D3D12 backend, and shader recompiler.
- **[soldsawn/victory-nvidia-8gb](https://github.com/soldsawn/victory-nvidia-8gb)** — 8 GB NVIDIA Wave32 tuning, texture mip drop, overlay foundations, and `rt_off_hashes.txt` skips.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)** — NVIDIA Wave32 CBV clamp, paired Wave64 compute lowering, memory/heap worker optimizations, and frame pacing work.
- **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** — Placed view hygiene, ambient violet/magenta probe filter, and Windows 10 Agility SDK documentation/insights.
- **[skornuta/victory-memory-stack](https://github.com/skornuta/victory-memory-stack)** — Memory-stack worker priority and chunked shadow-compare (`VICTORY_COMPARE_PIECES`) fixes.
- **Additional contributors & community forks:** `myokex` (`victory-amd`), `Joshua Odom`, `Spexivus`, `joroyt`, `tightfall`, `avatarmanz`, `belobug`, `kamiloj9`, `god489`, `dexnom`, `zm0kiemedia` (`Neptune_VI`).

---

## License

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE).
