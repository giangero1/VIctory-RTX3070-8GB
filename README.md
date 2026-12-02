# VIctory-RTX3070-8GB (`v3.4` on Foxhound `v0.8.3`)

An experimental, community-tuned compatibility layer for **NVIDIA GeForce RTX 3070 8 GB (`Wave32`)** and **AMD Ryzen 5000 / 5800X3D** systems, rebased onto **[`readmet3xt-lab/foxhound`](https://github.com/readmet3xt-lab/foxhound) `v0.8.3`**. Combines `v3`–`v3.2` Wave64 folding, cubemap decoding, and non-blocking GameInput HID/XInput rumble with upstream **Foxhound**, **[`ProjectLeonida/mandy`](https://github.com/ProjectLeonida/mandy)**, **`VIctory-xmem`**, and **`Leila`** rendering, 8 GB VRAM/RAM stability, and frame-pacing fixes.

> *(Previous baselines are preserved at tags [`v3.3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.3), [`v3.2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.2), [`v3.1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.1), [`v3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3), [`v2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2) / [`v2-trustno1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2-trustno1), and [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable).)*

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

*Archived baselines on [`screenshots`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/screenshots): **`v1`** ([Cell `11.3 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-11fps.jpg), [Hallway `14.2 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hallway-14fps.jpg)) and **`v3`** ([Window `26 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-window-v3.jpg), [Cell `25 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v3.jpg), [Hall `29 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hall-v3.jpg), [Boat `26 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v3.jpg)).*

---

## Benchmarks & Evolution (`v1` -> `v3.4`)

Tested on **Windows 10 (`19045`)**, **AMD Ryzen 7 5800X3D**, **32 GB DDR4**, **NVIDIA GeForce RTX 3070 8 GB (`Wave32`)** after full shader & pipeline prewarming (`64,117` shaders, `88,793` pipelines):
- **Launcher defaults (`scripts\rtx3070.ps1 -Mode Play`):** `Series S`, uncapped `-Fps 0`, `DLSS Performance` (`0.50x`, NGX `310.9.16`), FrameGen **OFF**, `VICTORY_HW_RT=0`, `VICTORY_HOST_WAVE=32`, `VICTORY_POOL_SMALL=1`, `VICTORY_TEXTURE_ROOM_PERCENT=75`, `VICTORY_D3D12_BACKGROUND=world`, `VICTORY_WAIT_RESIDENT=textures`.

| Date | Version | Prison (`Cell` / `Hall`) | Boat (Open Water) | Summary |
| --- | --- | --- | --- | --- |
| `2026-11-28` | [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable) | `11.3` / `14.2 FPS` | `—` | Initial 8 GB boot baseline; broken shaders & texture pop-in |
| `2026-11-28` | [`v2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2) | `22.8` / `26.5 FPS` | `21.6 FPS` | `VIctory-NVIDIA` Wave32 & DLSS Quality (`+100%` FPS over `v1`) |
| `2026-12-01` | [`v3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3) | `25` / `29 FPS` | `24–26 FPS` | Foxhound rebase, `vmem_align4`, non-blocking HID rumble (`0` >100 ms boat spikes) |
| `2026-12-01` | [`v3.1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.1) & [`v3.2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.2) | `25` / `29 FPS` | `24–26 FPS` | Wave64 `lightAtlas` folding, Wave-Wide Fallback (`0` dropped shaders), `CubeArray`, sunlit shadows |
| `2026-12-02` | [`v3.3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.3) | `—` | `—` | Foxhound `v0.8.3` external Title Profile, `#367` SSE4a, `Mandy` & `VIctory-xmem` fixes |
| `2026-12-02` | **[`v3.4`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/v3.4) (Latest)** | **`22` / `29 FPS`** | **`22–25 FPS`** | `Leila` mirrors/depth/8 GB fallback/RAM trim/F4 menu, pipeline stall caps (`0` >100 ms settled) |

---

## Summary of `v3.3` & `v3.4` Changes

### `v3.4` (`Leila` Ports + Frame-Pacing & Input Fixes)
- **Lit Interior Mirrors (`Leila 0025`, `victory-gpu/src/mirror.rs`):** Illuminates interior mirrors via `ambient::around()` and precompiles the `MIRROR` shader in `shader_sources::forms()` (`VICTORY_MIRROR_AMBIENT=0` disables).
- **Reflection / Ambient Depth & Ray-Miss Fixes (`Leila 0021 & 0023`):** Enforces valid `DEPTH_READ | SHADER_RESOURCE` transitions and skips noisy opaque/alpha ray-miss dispatches (`VICTORY_RAYMISS_KEEP=1` restores them).
- **8 GB Neutral Texture Fallback (`Leila 0022`):** Uses gray neutral descriptors instead of null views on slot fallback (`0` host texture allocation failures).
- **Zero-Stutter Pipeline & RAM-Trim Budgets (`rtx3070.ps1`):** Sets `VICTORY_PIPELINE_WAIT_ALL=0`, `VICTORY_PIPELINE_WAIT_MS=100`, `VICTORY_SCREEN_WAIT_MS=500`, `VICTORY_COMPUTE_WAIT_MS=150`, and `VICTORY_TRIM_BELOW_MB=2048` (`Leila 0012` gentle trimmer), preventing multi-second pipeline freezes and premature working-set purges on 32 GB systems.
- **HID Pad Compatibility (`gameinput/hid.rs`):** Preserves non-blocking DualSense/DS4/XInput rumble (`RumbleMailbox` + dedicated `write_handle`) alongside read-only third-party PS4-layout USB HID pads (`0C12:0E15`, `is_gamepad_collection`).
- **Opt-In F4 Mod Menu & JSON Saves (`Leila 0016–0019`):** Off in stock `Play.cmd`; pass `-ModMenu -SaveCapture` (or run `Play-ModMenu.cmd`) to enable `VICTORY_LEILA_MENU=1` and `VICTORY_SAVE_CAPTURE`.

### `v3.3` (Foxhound `v0.8.3` Rebase + Community PRs)
- **Foxhound `v0.8.3`:** External Title Profile loading (`VICTORY_TITLE_PROFILE_DIR` wired via launcher scripts), persistent Sony HID slot ownership (`#420`), HID queue draining (`#421`), ultrawide scaling (`#422`), and in-place immediate SSE4a stub patching (`#367` Part 1).
- **`ProjectLeonida/mandy` (`#2893`, `#2929`, `#2847`, `#2688`, `#2860`–`#2862`):** LDS-tiled ambient gather, `StorePipeline` stream guard, `VICTORY_D3D12_BACKGROUND=world`, double-buffered Wave64 loop exchange banks, immediate sampler caching, `Module::bounded()`, and root-header bounds safety.
- **`VIctory-xmem` (`VICTORY_QUAD_GUARD`):** Guards pixel quad reads from inactive lanes.

<details>
<summary><b>Archived `v3.2`, `v3.1`, and `v3` Changes</b></summary>

- **`v3.2` (`e9d580de`):** `VICTORY_WAVE_WIDE_FALLBACK` + `WIDE_SKIP_DEFAULT` (`0` dropped shaders), `TextureCubeArray` decoding (`cube_array.rs`), `VICTORY_HDR_CLAMP` + `VICTORY_COMPOSE_NAN`, `VICTORY_NEUTRAL_ALL_KINDS`, deferred texture flip pinning, sunlit shadows (`VICTORY_SHADOW_RAYS_LIT=1` + `VICTORY_BVH_MISS=1`), and `-Dlss performance` default.
- **`v3.1` (`a0f6abf6`):** Wave64 exact folding (`lightAtlas`), `PS_IntegrateEnvBRDF` constant-trip exemption, `textureStore.i32`, stencil `textureGather.i32` (`fxceless #1519`), `readfirstlane` fix (`#1518`), and X-only mesh indirect-dispatch fix (`foxhound #257`).
- **`v3` (`7055988d`):** Async `RumbleMailbox` + dedicated HID `write_handle`, restored GPU helper priority (`VICTORY_HELPER_PRIORITY=1`), `vmem_align4`, lock-free/split fast paths, and opt-in `VICTORY_STALL_MS=0`.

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
<summary><b>Key `v3.4` Switches & Upstream Documentation</b></summary>

| Switch | `rtx3070.ps1` Default | Purpose |
| --- | --- | --- |
| `VICTORY_TITLE_PROFILE_DIR` | `run-foxhound\profile` (if present) | External title profile folder (`profile.toml` + `bcpack-tables.dat`) |
| `VICTORY_PIPELINE_WAIT_ALL`, `VICTORY_SCREEN_WAIT_MS`, `VICTORY_COMPUTE_WAIT_MS` | `0`, `500`, `150` | Caps per-frame synchronous waits on uncached pipelines |
| `VICTORY_PIPELINE_WORKERS`, `VICTORY_PIPELINE_WAIT_MS` | `8`, `100` | Background pipeline workers & draw wait budget |
| `VICTORY_MIRROR_AMBIENT` | `1` (in code) | Ambient lighting pass for interior mirrors (`0`: off) |
| `VICTORY_RAYMISS_KEEP` | `0` | `1`: keep reflection ray-miss dispatches on opaque/alpha layers |
| `VICTORY_TRIM_BELOW_MB`, `VICTORY_TRIM_GENTLE` | `2048`, `1` | Gentle working-set trim below MiB free RAM (`0` disables) |
| `VICTORY_LEILA_MENU`, `VICTORY_SAVE_CAPTURE` | off (`-ModMenu -SaveCapture`) | Opt-in F4 mod menu (`1`) & portable JSON save directory |
| `VICTORY_STALL_MS` | `0` | Set e.g. `140` to log stalled thread stack dumps |

**Upstream Docs (`docs/`):**
[Architecture](docs/architecture.md) · [Title Profiles](docs/title-profile-format.md) · [Asset Policy](docs/asset-policy.md) · [DLSS](docs/dlss.md) · [Commands](docs/commands.md) · [Status & Known Issues](docs/status.md) · [Saves](docs/saves.md)

</details>

---

## Credits (`GPL-3.0-or-later`)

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
