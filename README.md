# VIctory-RTX3070-8GB (`v3.2`)

An experimental, community-tuned compatibility layer for **8 GB NVIDIA RTX GPUs (RTX 3070 8 GB, Wave32) and Ryzen 5000 / 5800X3D CPUs** — built on **`readmet3xt-lab/foxhound` + Wave64 folding & Wave32 visual/lighting parity + RDNA2 DWORD address alignment (`vmem_align4`) + 8 GB anti-paging limits + non-blocking GameInput HID/XInput rumble**.

> *(Previous baselines are preserved at tags [`v3.1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.1), [`v3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3), [`v2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2) / [`v2-trustno1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2-trustno1), and [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable).)*

> [!IMPORTANT]
> **Legal & Asset Notice (No Game Files Included)**
> - **This repository contains no game files, executables, `.rpf` archives, saves, encryption keys, pre-warmed shader/pipeline caches, binaries, or screenshots.**
> - You must supply **your own legally obtained dump** of the title (`Xbox Series v1.0.2.1`) stored outside this repository.
> - This is an independent compatibility research project and is **not affiliated with, endorsed by, or supported by Rockstar Games, Take-Two Interactive, Microsoft, or NVIDIA**.
> - Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).

---

## Screenshots Comparison (`v2` vs `v3` on RTX 3070 8 GB, FrameGen OFF)

| Scene | `v2` (`trustno1`) | `v3` (`foxhound` + Non-Blocking Rumble + `vmem_align4`) |
| --- | :---: | :---: |
| **Prison Cell (`Hold LT to interact`)** | **`22.8 FPS`** (`43.9 ms`, `5899 draws`)<br>![Prison Cell v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v2-22fps.jpg) | **`25 FPS`** (`40.4 ms`, `5041 draws`)<br>![Prison Cell v3](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v3.jpg) |
| **Prison Gate / Hallway** | **`26.5 FPS`** (`37.2 ms`, `3147 draws`)<br>![Prison Gate v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-gate-v2-26fps.jpg) | **`29 FPS`** (`34.5 ms`, `3216 draws`)<br>![Prison Hall v3](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hall-v3.jpg) |
| **Open Water Boat** | **`21.6 FPS`** (`46.3 ms`, `4174 draws`)<br>![Open Water Boat v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v2-21fps.jpg) | **`26 FPS`** (`39.1 ms`, `3862 draws`)<br>![Open Water Boat v3](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v3.jpg) |

*Cell Window view (`v3`): **`26 FPS`** (`38.6 ms`, `4259 draws`) — ![Prison Window v3](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-window-v3.jpg).*

---

## Verified Benchmark System & Results (`v2` vs `v3`)

Tested on Windows 10 (`build 19045`) after shader & pipeline warming:
- **CPU:** AMD Ryzen 7 5800X3D
- **RAM:** 32 GB DDR4
- **GPU:** NVIDIA GeForce RTX 3070 8 GB (Wave32)
- **Settings (`scripts\rtx3070.ps1 -Mode Play`):** Series S profile, uncapped `-Fps 0`, `DLSS Performance` (`540p -> 1080p`), FrameGen **OFF**, `VICTORY_HOST_WAVE=32`, `VICTORY_POOL_SMALL=1`, `VICTORY_TEXTURE_ROOM_PERCENT=75`, `VICTORY_CARD_ROOM_FOR_TARGETS_MB=1024`, `VICTORY_CARD_WINDOWS_MB=256`, `VICTORY_ROOM_BY_BLOCKS=1`, `VICTORY_WAIT_RESIDENT=0`, `VICTORY_HELPER_PRIORITY=1`.

| Metric | Pre-Fix Foxhound (`083119`) | `v2` (`trustno1`, DLSS Quality) | **`v3` (`foxhound` + Stutter Fix, DLSS Perf)** |
| --- | --- | --- | --- |
| **Prison Cell** | `—` | `22.8 FPS` (`43.9 ms`) | **`25 FPS`** (`40.4 ms`, `5041 draws`) |
| **Prison Gate / Hall** | `—` | `26.5 FPS` (`37.2 ms`) | **`29 FPS`** (`34.5 ms`, `3216 draws`) |
| **Open Water Boat** | `8–16 FPS` (`52–170 ms` median) | `21.6 FPS` (`46.3 ms`) | **`24–26 FPS`** (`36.1–46.2 ms` median, `26 FPS` / `39.1 ms` shot) |
| **Worst Frame Spikes** | `237–1230.4 ms` (`2–5` >100 ms/s) | `60.7–84.6 ms` | **`66.5–67.1 ms` max (`0` >100 ms in boat log)** |
| **GPU Starvation (`nothing queued`)** | `55–274 ms` (`12–42%` busy) | `0.4–2.8 ms` (`94–99%` busy) | **`1.0–2.3 ms` (`94–98%` busy)** |

---

## What's New in `v3.2` (`v2` Lighting, Cubemap & Visual Parity Pass)

Built on `v3.1` (`a0f6abf6`), bringing `VIctory-NVIDIA`'s remaining shader, lighting, cubemap, and texture fixes onto the stutter-free Foxhound runtime (`3,509` of `3,509` early pipelines warmed, **`0` failed/dropped runtime shaders**, `9,351 draws/frame` verified on the sunlit deck save):

1. **Wave-Wide Fallback & Zero Dropped Compute Shaders (`emit/mod.rs`, `shader_cache.rs`):** Enables `VICTORY_WAVE_WIDE_FALLBACK` (while skipping the 20 reflection/screen-probe passes in `WIDE_SKIP_DEFAULT` to avoid green/glitter artifacts), recovering the final previously dropped compute shader (`b8f3f7979d6bbc50`).
2. **Cube-Array Slice & Face Decoding (`emit/lower/cube_array.rs`, `emit/lower.rs`, `emit/host.rs`):** Infers `TextureCubeArray` sites, unpacks `8 * slice + face` (`face & 7`, `face >> 3`) with RDNA2 face clamping, and scales `image_get_resinfo` cube counts cleanly.
3. **NaN-Safe Compose & Pixel HDR Range Clamp (`compose.rs`, `emit/lower.rs`):** Enables `VICTORY_COMPOSE_NAN` and `VICTORY_HDR_CLAMP` (`[-65024, 65024]`) to prevent NaN/`+Inf` overflow black specks and blobs in tonemapped targets.
4. **1D, 3D & Cube Neutral Stand-Ins + Deferred Flip Pinning (`descriptor/host.rs`, `draw.rs`):** Enables `VICTORY_NEUTRAL_ALL_KINDS` so unuploaded 1D/3D/Cube/CubeArray textures show `0x80` gray stand-ins instead of `0` black nulls, and pins deferred descriptor flips (`prepare_texture_slot`) to the uploaded view key.
5. **Sunlit Outdoor Lighting & 8 GB Performance Defaults (`scripts/rtx3070.ps1`):** Defaults to **`-Dlss performance`** (`0.50x` for maximum 8 GB FPS headroom, pass `-Dlss quality` for `v2` sharpness) and pairs `VICTORY_BVH_MISS=1` (prevents purple foliage corruption) with **`VICTORY_SHADOW_RAYS_LIT=1`** (stops `CS_RaytraceShadows` from forcing sunlit outdoors into permanent shadow occlusion).

---

## What's New in `v3.1` (Visual & Shader Accuracy Pass)

Built on `v3` (`7055988d`), keeping all `v3` frame-pacing and 8 GB VRAM wins intact while fixing missing Wave32 shaders, lighting artifacts, and dropped meshlets (`45,000` shaders translated, `3,505/3,506` early pipelines warmed, `18 FPS` / `54.9 ms` on the deck vs `14 FPS` / `72.3 ms` on `v2`, `0` frames > 100 ms):

1. **Wave64 Exact Folding (`crates/victory-shader/src/fold.rs`, `emit/mod.rs`, `emit/lower.rs`):** Ports `VIctory-NVIDIA` Wave64 folding (`8f0a0c2`, `a91133e`, `05d1c56`, `b8f365a`, `38c1d10`), preferring exact Wave32 forms first and keeping `lightAtlas` on local waves (`UNFOLDED_BY_DEFAULT`). Recovers 5 of 6 compute shaders previously dropped on Foxhound (`eae3498e6553afa8`, `a1bf269d5b19f025`, `1f1fbd86759b3da2`, `6b82bc7d22016cb5` `CS_CollectTriangles_Meshlets`, and `6871d6e4b3ac9a10`).
2. **No White Dot Grid in Shade + Purple Foliage Fix (`emit/intersect.rs`, `scripts/rtx3070.ps1`):** Enables `VICTORY_BVH_MISS=1` and treats `CS_RaytraceShadows*` node tests as occluded while BVH building is off (eliminates white firefly dot grids in shaded interiors/railings).
3. **Full Constant-Trip PBR/IBL Loops (`emit/lower/trips.rs`, `emit/lower.rs`):** Exempts compile-time constant-trip loops (`PS_IntegrateEnvBRDF` 256/512 iterations) from the 128-iteration pixel loop cap.
4. **Packed Integer TAA Stores (`emit/lower.rs`):** Stores bitfield-packed words via `textureStore.i32` rather than `f32` to avoid NaN-to-0 black splotches.
5. **80×45 Tile-Classifier Stencil SRVs & `readfirstlane` Fix (`descriptor/host.rs`, `emit/lower.rs`):** Emits `textureGather.i32` for `X24_TYPELESS_G8_UINT` stencil SRVs and replaces the nested `readfirstlane` `select` (`fxceless/victory-fork` `#1518`, `#1519`).
6. **X-Only Mesh Indirect Dispatches (`crates/victory-gpu/src/indirect.rs`, `indirect/batch.rs`):** Clamps X-only mesh indirect records to `(X, 1, 1)` with `X * 128` cost (`readmet3xt-lab/foxhound` `#257`).

---

## Key Fixes in `v3`

1. **Non-Blocking PlayStation HID & XInput Rumble (`crates/victory-hle/src/modules/gameinput/`):**
   - **Root cause:** Opening raw HID pads (`DualSense` / `DS4`) with a single synchronous Windows handle caused `HidD_SetOutputReport` to serialize behind `hid-pad`'s blocking `ReadFile` on kernel `FO_LOCK` (~`4.5 ms` measured per call vs ~`0.05 ms` on a separate write handle), while `SetRumbleState` ran synchronously on GTA 6 worker threads holding `Hub::source` Mutex and re-polling XInput / HID enumeration every second during continuous boat/vehicle vibration.
   - **Fix:** DualSense/DS4 pads now open a separate `write_handle` serviced by a dedicated coalescing `hid-rumble` thread (`8 ms` report interval, immediate stop on `(0, 0)`), rejected non-gamepad HID collections (`vid_0c12&pid_0e15&col02`) are cached, and live `SetRumbleState` pushes into a non-blocking `RumbleMailbox` (`gameinput-rumble`) without locking `Hub::source`.
2. **Restored GPU Helper Priority (`scripts/rtx3070.ps1`):**
   - Removed the `VICTORY_HELPER_PRIORITY = '0'` override so `victory-list-*`, `victory-wide-*`, and `victory-submit` inherit `ABOVE_NORMAL` priority (`VICTORY_HELPER_PRIORITY = '1'`), preventing preemption by title `monitorx/mwaitx` + `Sleep(0)` polling threads.
3. **Shader Alignment & 8 GB Contention Improvements:**
   - **RDNA2 DWORD alignment (`crates/victory-shader/src/emit/lower.rs`):** `vmem_align4` clears the low two address bits on DWORD/wider untyped buffer loads & stores (noticeably cleaner geometry/visuals vs `v2`).
   - **Lock-free / Split Fast Paths:** `land.rs` atomic batching, `pipeline/make.rs` per-pipeline `Completion` wakeups, `shadow.rs` allocation outside `BUFFERS.write()`, block-aware 8 GB VRAM eviction (`pool.rs`, `resource.rs`), `VICTORY_WAIT_RESIDENT=textures` (`host.rs`), and opt-in gameplay stall watchdog (`stall.rs`, off by default via `VICTORY_STALL_MS=0`; set `VICTORY_STALL_MS=140` to capture stalled thread stacks).

---

## Known Issues & Work in Progress

- **Remaining Graphical Bugs:** Lighting, colors, cubemaps, and textures now match `v2` closely in `v3.2` (`0` shaders refused during prewarm / deck runtime). Note `VICTORY_SHADOW_RAYS_LIT=1` can occasionally show faint 16×16 dotted noise in deep indoor shade (unset it in `rtx3070.ps1` if preferred); minor upstream artifacts such as black beach sand may still occur.
- **Skipped Ray Tracing & Heavy Passes:** Real RT lighting is off (`VICTORY_HW_RT=0`, `VICTORY_BVH_MISS=1`, `VICTORY_SHADOW_RAYS_LIT=1`; `VICTORY_LEAVE_OUT` skips the decal heap defragmentation and heat-haze passes), relying on `VICTORY_AMBIENT` fallback lighting.
- **Untranslated Shaders:** `0` runtime shaders refused Wave32 lowering in `v3.2` prewarm (`3,509` of `3,509` pipelines compiled, `warm-bad.txt` = `0` bytes).
- **Experimental Scope:** Primarily tested through menus, prologue, sunny deck, and the opening boat drive; extended open-world missions remain WIP.

---

## Requirements & Quick Start (`RTX 3070 8 GB`)

- **OS:** Windows 10 x64 (`19045`+) or Windows 11 x64
- **GPU / CPU:** NVIDIA RTX 3070 8 GB (or other 8 GB RTX Ampere/Turing) + Ryzen 5000 / 5800X3D recommended
- **External SDKs (not committed to git):**
  - **Windows 10 only:** Run `.\scripts\get-d3d12.ps1` (or `victory.exe get-d3d12`) so `D3D12\D3D12Core.dll` sits beside `victory.exe`.
  - **NVIDIA Streamline SDK (`v2.14.16`):** Download from [NVIDIA-RTX/Streamline](https://github.com/NVIDIA-RTX/Streamline/releases) (`sl.interposer.dll`, `sl.common.dll`, `sl.dlss.dll`, `nvngx_dlss.dll`) and point `VICTORY_STREAMLINE_DIR` / launcher Streamline path to `bin\x64`.

1. **Clone & build `victory.exe`:**
   ```powershell
   git clone https://github.com/giangero1/VIctory-RTX3070-8GB.git
   cd VIctory-RTX3070-8GB
   # Optional on Ryzen 5000 / 5800X3D (Zen 3):
   $env:RUSTFLAGS = "-C target-cpu=znver3"
   cargo build --release --locked -p victory
   ```
2. **Pre-warm shaders & pipelines (once per build):**
   ```powershell
   .\scripts\rtx3070.ps1 -Mode Prewarm
   ```
3. **Play (`Series S`, DLSS Performance, uncapped `-Fps 0`):**
   ```powershell
   .\scripts\rtx3070.ps1 -Mode Play -Fps 0 -Dlss performance
   ```

*(Optional diagnostics: set `$env:VICTORY_STALL_MS = '140'` before launching if you want frame-stall thread stack dumps in logs.)*

---

## Credits & Upstream Attribution (`GPL-3.0-or-later`)

- **[readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound)** — `v3` Foxhound base (`VICTORY_THIN=1`, `PORT_CONSTANTS`, `PORT_DESCRIPTORS`, `gameinput/hid.rs`, and submission pipeline).
- **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** — `v2` base, `F1`/`F3` menus, DLSS Streamline integration, AMD FSR 3.1 fallback, memory-stack defaults, and DSP convolution (`Yve` et al.).
- **[Marvisak/VIctory](https://github.com/Marvisak/VIctory)** — Core Xbox Series loader, HLE services, D3D12 backend, and shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)** — NVIDIA Wave32 lowering, `sampler_order`, and GPU/VRAM optimizations.
- **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**, **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**, **[DexNom/VIctory](https://github.com/DexNom/VIctory)**, **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**, **[skornuta/victory-memory-stack](https://github.com/skornuta/victory-memory-stack)**, **[soldsawn/victory-nvidia-8gb](https://github.com/soldsawn/victory-nvidia-8gb)**, **[ItsMK1/VIctory-MnK-patches](https://github.com/ItsMK1/VIctory-MnK-patches)**, and upstream contributors (`FQY55kai`, `myokex`, `Joshua Odom`, `Spexivus`, `joroyt`, `tightfall`, `Geckomacabre`, `cxy0072019-sketch`, `openragee`).

## License

Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**. See [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).
