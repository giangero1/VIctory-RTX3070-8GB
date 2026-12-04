# VIctory-RTX3070-8GB (`v3.5` on Foxhound `v0.8.3`)

An experimental, community-tuned compatibility layer for **NVIDIA GeForce RTX 3070 8 GB (`Wave32`)** and **AMD Ryzen 5000 / 5800X3D** systems, rebased onto **[`readmet3xt-lab/foxhound`](https://github.com/readmet3xt-lab/foxhound) `v0.8.3`**. Combines `v3`–`v3.4` stability, Wave64 folding, non-blocking GameInput HID rumble, and `Leila` lighting/UI fixes with **`v3.5` 8 GB VRAM headroom guards, shader optimizer fixes, windshield/hair/cloud fixes, and `Lesloo/longroad` zero-staging direct alias copies**.

> *(Previous baselines are preserved at tags [`v3.4`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/v3.4), [`v3.3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.3), [`v3.2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.2), [`v3.1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.1), [`v3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3), [`v2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2) / [`v2-trustno1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2-trustno1), and [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable).)*

> [!IMPORTANT]
> **Legal & Asset Notice (No Game Files Included)**
> - **This repository contains no game files, executables, `.rpf` archives, title profiles (`profile.toml` / `bcpack-tables.dat`), encryption keys, saves, shader/pipeline caches, binaries, or screenshots.**
> - Supply **your own legally obtained dump** of the title (`Xbox Series v1.0.2.1`) and its external **Title Profile** (see [docs/title-profile-format.md](docs/title-profile-format.md)) outside this repository.
> - Independent compatibility research project; **not affiliated with, endorsed by, or supported by Rockstar Games, Take-Two Interactive, Microsoft, NVIDIA, or AMD**.
> - Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).

---

## Screenshots Comparison (`v2` vs `v3.4` on RTX 3070 8 GB, FrameGen OFF)

| Scene | `v2` (`DLSS Quality`) | `v3.4` (`DLSS Performance`) |
| --- | :---: | :---: |
| **Prison Cell** | **`22.8 FPS`** (`43.9 ms`, `5,899 draws`)<br>![Prison Cell v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v2-22fps.jpg) | **`22 FPS`** (`45.7 ms`, `5,263 draws`) — improved lighting & shadows<br>![Prison Cell v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v3.4-22fps.jpg) |
| **Prison Gate / Hallway** | **`26.5 FPS`** (`37.2 ms`, `3,147 draws`)<br>![Prison Gate v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-gate-v2-26fps.jpg) | **`29 FPS`** (`34.8 ms`, `3,208 draws`) — lit ceiling & cleaner surfaces<br>![Prison Hall v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hall-v3.4-29fps.jpg) |
| **Open-Water Boat** | **`21.6 FPS`** (`46.3 ms`, `4,174 draws`)<br>![Open Water Boat v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v2-21fps.jpg) | **`22–25 FPS`** (`23 FPS` / `42.6 ms`, `3,575 draws`, `0` spikes >100 ms)<br>![Open Water Boat v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v3.4-23fps.jpg) |

*Cell Window (`v3.4`): **`26 FPS`** (`39.1 ms`, `4,028 draws`) — ![Prison Window v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-window-v3.4-26fps.jpg)*

*Archived `v3` shots on [`screenshots`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/screenshots): [Window `26 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-window-v3.jpg) · [Cell `25 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v3.jpg) · [Hall `29 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hall-v3.jpg) · [Boat `26 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v3.jpg).*

---

## Benchmarks & Evolution (`v1` -> `v3.5`)

Tested on **Windows 10 (`19045`)**, **AMD Ryzen 7 5800X3D**, **32 GB DDR4**, **NVIDIA GeForce RTX 3070 8 GB (`Wave32`)** after full shader & pipeline prewarming (`v3.5`: `64,082` translated shaders, `88,795` D3D12 pipelines):
- **Launcher defaults (`scripts\rtx3070.ps1 -Mode Play`):** `Series S`, uncapped `-Fps 0`, `DLSS Performance` (`0.50x`, NGX `310.9.16`), FrameGen **OFF**, `VICTORY_HW_RT=0`, `VICTORY_HOST_WAVE=32`, `VICTORY_FFX_RENDER_ALIGN=8` (`952x536`), `VICTORY_SWAPCHAIN_BUFFERS=3`, `VICTORY_POOL_SMALL=1`, `VICTORY_TEXTURE_ROOM_PERCENT=75`, `VICTORY_D3D12_BACKGROUND=world`, `VICTORY_WAIT_RESIDENT=textures`.

| Date | Version | Prison (`Cell` / `Hall`) | Boat (Open Water) | Summary |
| --- | --- | --- | --- | --- |
| `2026-11-28` | [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable) | `11.3` / `14.2 FPS` | `—` | Initial 8 GB boot baseline; broken shaders & texture pop-in |
| `2026-11-28` | [`v2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2) | `22.8` / `26.5 FPS` | `21.6 FPS` | `VIctory-NVIDIA` Wave32 & DLSS Quality (`+100%` FPS over `v1`) |
| `2026-12-01` | [`v3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3) | `25` / `29 FPS` | `24–26 FPS` | Foxhound rebase, `vmem_align4`, non-blocking HID rumble (`0` >100 ms boat spikes) |
| `2026-12-01` | [`v3.1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.1) & [`v3.2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.2) | `25` / `29 FPS` | `24–26 FPS` | Wave64 `lightAtlas` folding, Wave-Wide Fallback (`0` dropped shaders), `CubeArray`, sunlit shadows |
| `2026-12-02` | [`v3.3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.3) | `—` | `—` | Foxhound `v0.8.3` external Title Profile, `#367` SSE4a, `Mandy` & `VIctory-xmem` fixes |
| `2026-12-02` | [`v3.4`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/v3.4) | `22` / `29 FPS` | `22–25 FPS` | `Leila` mirrors/depth/8 GB fallback/RAM trim/F4 menu, pipeline stall caps (`0` >100 ms settled) |
| `2026-12-04` | **[`v3.5`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/v3.5) (Latest)** | `~22` / `29 FPS` | `~22–25 FPS` | 8 GB pool/shadow margin fixes, `longroad` direct alias & kill-quads, `OMSetSampleMaskX`, `952x536` clouds fix, reflection chroma scrub |

---

## Summary of `v3.5` Changes

### 8 GB VRAM, Memory & Scheduling
- **8 GB Card Margin & Spares (`Foxhound #458`, `MiniVI #322`, `pool.rs`, `resource.rs`, `shadow.rs`, `streamline.rs`):** Excludes PC-RAM fallback allocations from card-byte accounting, drops empty pool spares cleanly under 92%+ VRAM pressure, and tightens 8 GB `short_at` headroom.
- **Swapchain, Barriers & Queue Waits (`MiniVI #414`, `#415`, `#417`, `#418`, `ReVIctory #26`):** Triple-buffered swapchain (`VICTORY_SWAPCHAIN_BUFFERS=3`), blocked Alt+Enter exclusive fullscreen transitions, split/joined part waits (`behind.rs`, `host/rec.rs`, `name_gate.rs`), `VICTORY_SECTION_MB=64` XMem pools, core registration updates, and `watch.rs` open/protect race fix (`Foxhound #457`).
- **Zero-Staging Direct Alias Copies (`Lesloo/longroad` `bd444625`/`d086e66a`, `texture.rs`):** Default-on `VICTORY_ALIAS_DIRECT` copies `R32_UINT`/`R32_SINT` <-> `R9G9B9E5` aliases directly via `CopyTextureRegion`, eliminating temporary VRAM staging buffers and extra barriers.

### Visual, Shader Compiler & Pipeline Fixes
- **FFX / Cloud Alignment (`MiniVI #332`, `streamline/plan.rs`, `apps/victory/src/run.rs`):** `VICTORY_FFX_RENDER_ALIGN=8` aligns Series S DLSS Performance internal resolution (`952x536`) so volumetric cloud passes execute cleanly.
- **Whole-Quad Kills (`Lesloo/longroad` `84f08fb8`, `ir.rs`, `emit/mod.rs`, `lower.rs`):** Default-on `VICTORY_KILL_QUADS` keeps helper lanes alive until pixel export on `Wave32`, eliminating wireframe triangle seams on vehicle windshields.
- **Sample-Mask LOD Fading & Head Blend Shapes (`MiniVI #419`, `#381`, `draw.rs`, `pipeline.rs`, `make.rs`, `emit/*`):** Plumbs `OMSetSampleMaskX` via `USER_PIXEL_MASK`, exempts `FACE_PROGRAMS` from unnecessary LDS bounds checks (`VICTORY_LDS_BOUNDS_EXEMPT`), and keys head blend-shape variants accurately.
- **Reflection Fireflies & Neutral Stand-Ins (`MiniVI #401`, `#402`, `#420`, `shader_sources.rs`, `descriptor/host.rs`, `xboxbvh.rs`, `opt.rs`):** Enables ambient reflection clamping (`#define CLEAN`) and chromatic spike scrubbing (`#define CHROMA_SCRUB`), stubs BVH calls when HW RT is off (`VICTORY_BVH_STUB`), fixes polling-loop backedge loads (`DOM_LOADS=128`), keeps `0x7f` neutral gray stand-ins by default (`VICTORY_STANDIN_STRICT=1` opts into `#420` strict pruning), and provides opt-in `VICTORY_NAN_SCRUB`.

<details>
<summary><b>Archived `v3`–`v3.4` Changes</b></summary>

### `v3.4` (`Leila` Ports + Frame-Pacing & Input Fixes)
- **Lit Interior Mirrors (`Leila 0025`):** Illuminates interior mirrors via `ambient::around()` and precompiles `MIRROR` in `shader_sources::forms()` (`VICTORY_MIRROR_AMBIENT=0` disables).
- **Reflection / Ambient Depth & Ray-Miss Fixes (`Leila 0021 & 0023`):** Enforces `DEPTH_READ | SHADER_RESOURCE` transitions and skips noisy opaque/alpha ray-miss dispatches (`VICTORY_RAYMISS_KEEP=1` restores them).
- **8 GB Neutral Texture Fallback (`Leila 0022`) & Zero-Stutter Caps:** Gray neutral fallback descriptors (`0` host allocation failures), `VICTORY_PIPELINE_WAIT_ALL=0`, `VICTORY_PIPELINE_WAIT_MS=100`, `VICTORY_SCREEN_WAIT_MS=500`, `VICTORY_COMPUTE_WAIT_MS=150`, and `VICTORY_TRIM_BELOW_MB=2048` (`Leila 0012` gentle trimmer).
- **HID Pad Compatibility & Opt-In Mod Menu:** Non-blocking DualSense/DS4/XInput rumble (`RumbleMailbox` + `write_handle`), read-only third-party PS4 HID pads (`0C12:0E15`), and opt-in `-ModMenu -SaveCapture` (`Leila 0016–0019`).

### `v3.3` (Foxhound `v0.8.3` Rebase + Community PRs)
- External Title Profile (`VICTORY_TITLE_PROFILE_DIR`), persistent Sony HID slot ownership (`#420`), HID queue draining (`#421`), ultrawide scaling (`#422`), in-place SSE4a stub patching (`#367` Part 1), `Mandy` (`#2893`, `#2929`, `#2847`, `#2688`, `#2860`–`#2862`), and `VIctory-xmem` (`VICTORY_QUAD_GUARD`).

### `v3.2`, `v3.1`, and `v3`
- **`v3.2` (`e9d580de`):** `VICTORY_WAVE_WIDE_FALLBACK` + `WIDE_SKIP_DEFAULT` (`0` dropped shaders), `TextureCubeArray`, `VICTORY_HDR_CLAMP`, `VICTORY_COMPOSE_NAN`, `VICTORY_NEUTRAL_ALL_KINDS`, sunlit shadows (`VICTORY_SHADOW_RAYS_LIT=1` + `VICTORY_BVH_MISS=1`), and `-Dlss performance` default.
- **`v3.1` (`a0f6abf6`):** Wave64 exact folding (`lightAtlas`), `PS_IntegrateEnvBRDF` loop cap exemption, `textureStore.i32`, stencil `textureGather.i32` (`fxceless #1519`), `readfirstlane` fix (`#1518`), and X-only mesh indirect-dispatch fix (`foxhound #257`).
- **`v3` (`7055988d`):** Async `RumbleMailbox`, `VICTORY_HELPER_PRIORITY=1`, `vmem_align4`, lock-free/split fast paths, and opt-in `VICTORY_STALL_MS=0`.

</details>

---

## Requirements & Quick Start

- **OS:** Windows 10 x64 (`19045`+) or Windows 11 x64
- **Hardware:** NVIDIA RTX 3070 8 GB (or similar 8 GB RTX card), Ryzen 5000 / 5800X3D recommended, 32 GB RAM (or >= 52 GB RAM + pagefile)
- **External Dependencies (not in this repo):**
  - **Windows 10 Agility SDK:** `.\scripts\get-d3d12.ps1` (`D3D12\D3D12Core.dll` beside `victory.exe`).
  - **NVIDIA Streamline SDK (`v2.14.16`):** From [NVIDIA-RTX/Streamline](https://github.com/NVIDIA-RTX/Streamline/releases) (`sl.interposer.dll`, `sl.common.dll`, `sl.dlss.dll`, `nvngx_dlss.dll`).
  - **External Title Profile:** Place your legal `profile.toml` and `bcpack-tables.dat` in `run-foxhound\profile\` (or set `VICTORY_TITLE_PROFILE_DIR`). Running without a profile disables BCPack texture decoding and indirect-light passes.
  - **Storage:** Keep `>= 15 GB` free on `C:` before prewarming for `%LOCALAPPDATA%\NVIDIA\DXCache`.

```powershell
# 1. Clone & build (Zen 3 optimization optional)
git clone https://github.com/giangero1/VIctory-RTX3070-8GB.git
cd VIctory-RTX3070-8GB
$env:RUSTFLAGS = "-C target-cpu=znver3"
cargo build --release --locked -p victory

# 2. Pre-warm all shaders & pipelines (once per build/driver update)
.\scripts\rtx3070.ps1 -Mode PrewarmAll

# 3. Launch (Series S, DLSS Performance, uncapped FPS)
.\scripts\rtx3070.ps1 -Mode Play -Fps 0 -Dlss performance
```

<details>
<summary><b>Key `v3.5` Switches & Upstream Documentation</b></summary>

| Switch | `rtx3070.ps1` Default | Purpose |
| --- | --- | --- |
| `VICTORY_TITLE_PROFILE_DIR` | `run-foxhound\profile` (if present) | External title profile folder (`profile.toml` + `bcpack-tables.dat`) |
| `VICTORY_AMBIENT`, `VICTORY_AMBIENT_SPECULAR` | `0.8`, `1` | Scene-matched diffuse & specular reflection stand-ins (`CLEAN` + `CHROMA_SCRUB` active) |
| `VICTORY_FFX_RENDER_ALIGN` | `8` | 8px render-size alignment (`952x536` on Series S DLSS Perf for clouds) |
| `VICTORY_SWAPCHAIN_BUFFERS`, `VICTORY_SECTION_MB` | `3`, `64` | Triple-buffered swapchain (`#414`) & 64 MiB XMem virtual sections (`#418`) |
| `VICTORY_CARD_AWAKE`, `VICTORY_ALIAS_DIRECT`, `VICTORY_KILL_QUADS` | `0`, `1` (code), `1` (code) | Idle awake pool guard, zero-staging direct alias copies, whole-quad windshield fix |
| `VICTORY_PIPELINE_WAIT_ALL`, `VICTORY_SCREEN_WAIT_MS`, `VICTORY_COMPUTE_WAIT_MS` | `0`, `500`, `150` | Caps per-frame synchronous waits on uncached pipelines |
| `VICTORY_PIPELINE_WORKERS`, `VICTORY_PIPELINE_WAIT_MS` | `8`, `100` | Background pipeline workers & draw wait budget |
| `VICTORY_STANDIN_STRICT`, `VICTORY_NAN_SCRUB` | `0` (code), `0` (code) | Opt-in strict `#420` format stand-in pruning & shader NaN scrub (`0`/`1`/`2`) |
| `VICTORY_TRIM_BELOW_MB`, `VICTORY_TRIM_GENTLE` | `2048`, `1` | Gentle working-set trim below MiB free RAM (`0` disables) |
| `VICTORY_LEILA_MENU`, `VICTORY_SAVE_CAPTURE` | off (`-ModMenu -SaveCapture`) | Opt-in F4 mod menu (`1`) & portable JSON save directory |
| `VICTORY_STALL_MS` | `0` | Set e.g. `140` to log stalled thread stack dumps |

**Upstream Docs (`docs/`):**
[Architecture](docs/architecture.md) · [Title Profiles](docs/title-profile-format.md) · [Asset Policy](docs/asset-policy.md) · [DLSS](docs/dlss.md) · [Commands](docs/commands.md) · [Status & Known Issues](docs/status.md) · [Saves](docs/saves.md)

</details>

---

## Credits (`GPL-3.0-or-later`)

### `v3.5` Community Contributions
- **[readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound)**: `PR #457` (`watch.rs` open/protect race fix) & `PR #458` (8 GB card pool spares & headroom).
- **[Androtim/MiniVI](https://github.com/Androtim/MiniVI)**: `PR #322`, `#332`, `#381`, `#401`, `#402`, `#414`, `#415`, `#417`, `#418`, `#419`, and `#420` (plus **HUAXIANs/VIctory-RTX** ambient clean/chroma scrub & BVH stub).
- **[Lesloo/longroad](https://github.com/Lesloo/longroad)**: `VICTORY_ALIAS_DIRECT` (`bd444625`, `d086e66a`) and `VICTORY_KILL_QUADS` (`84f08fb8`).
- **[ReTerryDavis/ReVIctory](https://github.com/ReTerryDavis/ReVIctory)**: `PR #26` descriptor tracking update.

### `v3.3` & `v3.4` Upstream Contributors
- **[readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound)** (`v0.8.3`): External Title Profile system (`victory-profile`), `PR #420` (`Yoshi-233`), `PR #421` & `#422` (`retroiffy`), and `PR #367` Part 1 (`HDFreitas`).
- **[ProjectLeonida/mandy](https://github.com/ProjectLeonida/mandy)**: `PR #2893`, `#2860`, `#2861`, `#2862` (`djrolfes`), `PR #2847` (`TheGeogeo`), `PR #2688` (`bobcatchris`), and `PR #2929` (`Claude`).
- **`VIctory-xmem`** (`lobo`): `VICTORY_QUAD_GUARD` (`ramc1312`).
- **`Leila` patches** (`tshado` / `tshadofr`): `0012` (working-set trimmer), `0016`–`0019` (JSON story saves & F4 mod menu), `0021`/`0023` (ray-miss & depth states), `0022` (8 GB neutral fallback), and `0025` (lit interior mirrors).

### Core Upstream Foundation
- **[Marvisak/VIctory](https://github.com/Marvisak/VIctory)**, **`fxceless/victory-fork`**, **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**, **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**, **[DexNom/VIctory](https://github.com/DexNom/VIctory)**, **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**, **`trustno1-coder/VIctory-NVIDIA`**, and upstream contributors **Yve**, **qlfu**, **Ethan Anderson**, **Wiktorxd-1**, **0xkn0wh3r3**, **harrisotiropoulos-jpg**, **mint17**, **BE29ZZ**, **ToolxMaster**, **Miquella135**, **adrianmjim**, **Robotniq**, **Capt-Speed**, **henriazz10**, **shawn**, **FQY55kai**, **myokex**, **Spexivus**, **joroyt**, **tightfall**, **Joshua Odom**, **Geckomacabre**, **cxy0072019-sketch**, **lichenlang89**, **Ahyildiz**, and **LucaruluDev**.
- **[XCL](https://github.com/ivall/xcl)** (`GPL-2.0-only`) was read as reference only; instruction decoding & emulation were replaced in Foxhound on 2026-12-02.
- **[Microsoft silicon-rans](https://github.com/microsoft/silicon-rans)** (`MIT`): rANS probability models read externally at runtime from a separate BCPack table file (see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).

## License

Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**. See [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).
