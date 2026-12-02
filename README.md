# VIctory-RTX3070-8GB (`v3.4` on Foxhound `v0.8.3`)

An experimental, community-tuned compatibility layer for **NVIDIA GeForce RTX 3070 8 GB (`Wave32`) and Ryzen 5000 / 5800X3D CPUs**, rebased onto **`readmet3xt-lab/foxhound` `v0.8.3` (`4caeda24`)**. Combines `v3`–`v3.2` Wave64 folding, cubemap decoding, non-blocking GameInput rumble, and `Game:Pad 4` (`0C12:0E15`) support with **`ProjectLeonida/mandy`**, **`VIctory-xmem`**, and **`Leila` (`tshado`)** visual, lighting, mirror, and 8 GB stability fixes — plus pipeline & RAM-trim stall caps for zero-stutter pacing (`0` frames `>100 ms`).

> *(Previous baselines are preserved at tags [`v3.3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.3), [`v3.2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.2), [`v3.1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.1), [`v3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3), [`v2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2) / [`v2-trustno1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2-trustno1), and [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable).)*

> [!IMPORTANT]
> **Legal & Asset Notice (No Game Files Included)**
> - **This repository contains no game files, executables, `.rpf` archives, title profiles (`profile.toml` / `bcpack-tables.dat`), encryption keys, saves, shader/pipeline caches, binaries, or screenshots.**
> - You must supply **your own legally obtained dump** of the title (`Xbox Series v1.0.2.1`) and its external **Title Profile** (see [docs/title-profile-format.md](docs/title-profile-format.md)) stored outside this repository.
> - This is an independent compatibility research project and is **not affiliated with, endorsed by, or supported by Rockstar Games, Take-Two Interactive, Microsoft, NVIDIA, or AMD**.
> - Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).

---

## Screenshots Comparison (`v2` vs `v3.4` on RTX 3070 8 GB, FrameGen OFF)

| Scene | `v2` (`trustno1`, DLSS Quality) | `v3.4` (`foxhound v0.8.3` + `Mandy` + `Leila` + `xmem`, DLSS Perf) |
| --- | :---: | :---: |
| **Prison Cell (`Hold LT`)** | **`22.8 FPS`** (`43.9 ms`, `5,899 draws`)<br>![Prison Cell v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v2-22fps.jpg) | **`22 FPS`** (`45.7 ms`, `5,263 draws`) — cleaner shadows/skin, `Game:Pad 4` active<br>![Prison Cell v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v3.4-22fps.jpg) |
| **Prison Gate / Hallway** | **`26.5 FPS`** (`37.2 ms`, `3,147 draws`)<br>![Prison Gate v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-gate-v2-26fps.jpg) | **`29 FPS`** (`34.8 ms`, `3,208 draws`) — ceiling lights & sharper hallway<br>![Prison Hall v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hall-v3.4-29fps.jpg) |
| **Open-Water Boat** | **`21.6 FPS`** (`46.3 ms`, `4,174 draws`)<br>![Open Water Boat v2](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v2-21fps.jpg) | **`22–25 FPS`** (`23 FPS` / `42.6 ms` shot, `3,575 draws`, `0` >100 ms)<br>![Open Water Boat v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v3.4-23fps.jpg) |

*Cell Window view (`v3.4`): **`26 FPS`** (`39.1 ms`, `4,028 draws`) — ![Prison Window v3.4](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-window-v3.4-26fps.jpg)*

*Earlier milestones on [`screenshots` release](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/screenshots): **`v1`** ([Cell `11.3 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-11fps.jpg), [Hallway `14.2 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hallway-14fps.jpg)) and **`v3`** ([Window `26 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-window-v3.jpg), [Cell `25 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-cell-v3.jpg), [Hall `29 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/prison-hall-v3.jpg), [Boat `26 FPS`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/download/screenshots/open-water-boat-v3.jpg)).*

---

## Verified Benchmark System & Results

Tested on **Windows 10 (`build 19045`)**, **AMD Ryzen 7 5800X3D**, **32 GB DDR4**, **NVIDIA GeForce RTX 3070 8 GB (`Wave32`)** after full shader/pipeline prewarming (`64,117` shaders, `88,793` pipelines):
- **Launcher defaults (`scripts\rtx3070.ps1 -Mode Play`):** `Series S`, uncapped `-Fps 0`, `DLSS Performance` (`0.50x`, NGX `310.9.16`), FrameGen **OFF**, `VICTORY_HW_RT=0`, `VICTORY_HOST_WAVE=32`, `VICTORY_POOL_SMALL=1`, `VICTORY_TEXTURE_ROOM_PERCENT=75`, `VICTORY_D3D12_BACKGROUND=world`, `VICTORY_WAIT_RESIDENT=textures`.

| Scene / Metric | Pre-Fix Foxhound (`083119`) | `v2` (DLSS Quality) | `v3` (DLSS Perf) | **`v3.4` (DLSS Perf)** |
| --- | --- | --- | --- | --- |
| **Prison Window** | `—` | `—` | `26 FPS` (`38.6 ms`) | **`26 FPS`** (`39.1 ms`, `4,028 draws`) |
| **Prison Cell** | `—` | `22.8 FPS` (`43.9 ms`) | **`25 FPS`** (`40.4 ms`) | **`22 FPS`** (`45.7 ms`, `5,263 draws`) |
| **Prison Hall / Gate** | `—` | `26.5 FPS` (`37.2 ms`) | **`29 FPS`** (`34.5 ms`) | **`29 FPS`** (`34.8 ms`, `3,208 draws`) |
| **Open-Water Boat** | `8–16 FPS` | `21.6 FPS` (`46.3 ms`) | **`24–26 FPS`** (`36–46 ms` median) | **`22–25 FPS`** (`23 FPS` / `42.6 ms` shot, `93%` GPU busy) |
| **Frame Pacing (`>100 ms`)** | `2–5/s` (`up to 1230 ms`) | `60.7–84.6 ms` | `0` in boat log | **`0` in Prison & Boat settled** (`56.7–81.1 ms` max) |

### Evolution & FPS Timeline (`v1` -> `v3.4`)

| Date | Release | FPS (`Prison` / `Boat`) | Key Milestone |
| --- | --- | --- | --- |
| `2026-11-28` | [`v1-m12-stable`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v1-m12-stable) | `10.8–14.2 FPS` (`—` Boat) | Initial 8 GB boot baseline; broken shaders & texture pop-in |
| `2026-11-28` | [`v2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v2) (`trustno1`) | `22.8–26.5` / `21.6 FPS` | `VIctory-NVIDIA` Wave32 & DLSS Quality (`+100%` FPS over `v1`) |
| `2026-12-01` | [`v3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3) (`Foxhound`) | `25–29` / `24–26 FPS` | Foxhound submission path, `vmem_align4`, non-blocking HID rumble (`0` >100 ms boat spikes) |
| `2026-12-01` | [`v3.1`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.1) & [`v3.2`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.2) | `25–29` / `24–26 FPS` | Wave64 `lightAtlas` folding, Wave-Wide Fallback (`0` dropped shaders), `CubeArray`, sunlit outdoors |
| `2026-12-02` | [`v3.3`](https://github.com/giangero1/VIctory-RTX3070-8GB/tree/v3.3) | `Foxhound v0.8.3` | External Title Profile (`VICTORY_TITLE_PROFILE_DIR`), `#367` SSE4a, `Mandy` + `VIctory-xmem` fixes |
| `2026-12-02` | **[`v3.4`](https://github.com/giangero1/VIctory-RTX3070-8GB/releases/tag/v3.4) (Latest)** | **`22–29` / `22–25 FPS`** | `Leila` mirrors/depth/RAM-trim/F4 menu, `Game:Pad 4`, stall caps (**2x+ `v1` FPS**, cleanest visuals yet) |

---

## What's New in `v3.4`

Built on `v3.3` (`f15d12a6` / Foxhound `v0.8.3` `4caeda24`), delivering major visual polish, mirror/depth fixes, 8 GB safety fallbacks, opt-in tooling, and post-prewarm stutter/controller fixes (`4b58c99d`):

1. **Lit Interior Mirrors (`Leila 0025`, `victory-gpu/src/mirror.rs`):** Gives interior mirrors light from `ambient::around()` instead of rendering pitch black; precompiles `MIRROR` inside `shader_sources::forms()` (toggleable via `VICTORY_MIRROR_AMBIENT=0`).
2. **Reflection / Ambient Depth States & Ray-Miss Cleanup (`Leila 0021 & 0023`, `draw.rs`, `shader_sources.rs`):** Keeps reflection/ambient depth resources in valid `DEPTH_READ | SHADER_RESOURCE` states and cleans miss-layer artifacts (`VICTORY_RAYMISS_KEEP=1` restores full ray-miss dispatches).
3. **8 GB Neutral Texture Fallback (`Leila 0022`, `descriptor/host.rs`):** Falls back to gray neutral views (`neutral_for`) instead of `null_for` when slots cannot be materialized, preventing green/black flashes (`0` host texture allocation failures logged).
4. **Zero-Stutter Pipeline & RAM-Trim Tuning (`4b58c99d`, `scripts/rtx3070.ps1`):**
   - `VICTORY_PIPELINE_WAIT_ALL=0`, `VICTORY_PIPELINE_WAIT_MS=100`, `VICTORY_SCREEN_WAIT_MS=500`, `VICTORY_COMPUTE_WAIT_MS=150` — eliminates multi-second synchronous pipeline-compile freezes (previously `743–2,988 ms`) when entering new areas.
   - `VICTORY_TRIM_BELOW_MB=2048` (`Leila 0012` `residency.rs`) — prevents the working-set trimmer's `8192 MiB` default from firing `VirtualUnlock` (`4.7 s`, `66k` calls) on 32 GB PCs while >7 GB RAM is still free (`0` disables trimming).
5. **Restored `Game:Pad 4` (`0C12:0E15`) + Non-Blocking Sony Rumble (`gameinput/hid.rs`):** Re-enables wired `Game:Pad 4` read-only HID input (`is_gamepad_collection`) alongside DualSense/DS4/XInput pads while preserving our dedicated HID `write_handle` and `RumbleMailbox`.
6. **Opt-In F4 Mod Menu & JSON Story Saves (`Leila 0016–0019`):** Off by default in `Play.cmd`; pass `-ModMenu -SaveCapture` (or `Play-ModMenu.cmd`) to enable `VICTORY_LEILA_MENU=1` (heal/armour, wanted level, 9 vehicles, time/weather, teleports, FPS readout) and portable JSON saves (`VICTORY_SAVE_CAPTURE`).

---

## What's New in `v3.3` (Foxhound `v0.8.3` Rebase)

1. **Upstream Foxhound `v0.8.3` (`4caeda24`):** Brings external **Title Profile** loading (`VICTORY_TITLE_PROFILE_DIR` wired via `rtx3070.ps1` & `play-foxhound.ps1`, required for BCPack texture tables, offsets, and shader roles), `PR #420` (persistent Sony HID slot ownership beside XInput), `PR #421` (HID report queue draining), and `PR #422` (3440x1440 scale).
2. **`Foxhound #367` (Part 1, `console_insn.rs`):** In-place immediate-form SSE4a (`insertq` / `extrq`) stub patching.
3. **`ProjectLeonida/mandy` (`#2893`, `#2929`, `#2847`, `#2688`, `#2860`–`#2862`):** LDS-tiled ambient gather with scoped UAV barriers, `StorePipeline` stream-type safety guard, world-gated D3D12 background shader work (`VICTORY_D3D12_BACKGROUND=world`), double-buffered Wave64 loop exchange banks, immediate sampler caching, `Module::bounded()` improvements, and root-header bounds safety.
4. **`VIctory-xmem` (`VICTORY_QUAD_GUARD`):** Guards pixel quad reads from inactive lanes against undefined lane values.

---

<details>
<summary><b>Archived `v3.2`, `v3.1`, and `v3` Changes (Preserved in Git History)</b></summary>

- **`v3.2` (`e9d580de`):** Wave-Wide Fallback (`VICTORY_WAVE_WIDE_FALLBACK` + `WIDE_SKIP_DEFAULT`, recovering `b8f3f7979d6bbc50` so `0` shaders drop), `TextureCubeArray` slice/face decoding (`cube_array.rs`), HDR clamp (`[-65024, 65024]`) + compose NaN guard (`VICTORY_COMPOSE_NAN`), `VICTORY_NEUTRAL_ALL_KINDS`, deferred texture flip pinning, sunlit shadows (`VICTORY_SHADOW_RAYS_LIT=1` + `VICTORY_BVH_MISS=1`), and `-Dlss performance` default.
- **`v3.1` (`a0f6abf6`):** Wave64 exact folding (`UNFOLDED_BY_DEFAULT = &["lightAtlas"]`), constant-trip PBR/IBL loop cap exemption (`PS_IntegrateEnvBRDF`), packed integer `textureStore.i32`, `textureGather.i32` stencil SRVs (`fxceless #1519`), `readfirstlane` fix (`#1518`), and X-only mesh indirect-dispatch clamping (`foxhound #257`).
- **`v3` (`7055988d`):** Root-cause fix moving DualSense/DS4/XInput rumble off title threads via `RumbleMailbox` + dedicated HID `write_handle`, restored GPU helper thread priority (`VICTORY_HELPER_PRIORITY=1`), RDNA2 DWORD alignment (`vmem_align4`), lock-free/split fast paths, and opt-in `VICTORY_STALL_MS=0` watchdog.

</details>

---

## Requirements & Quick Start (`RTX 3070 8 GB`)

- **OS:** Windows 10 x64 (`19045`+) or Windows 11 x64
- **Hardware:** NVIDIA RTX 3070 8 GB (or other 8 GB RTX card) + Ryzen 5000 / 5800X3D recommended, 32 GB RAM (or pagefile >= 52 GB combined)
- **External Dependencies (not in this repo):**
  - **Windows 10 Agility SDK:** Run `.\scripts\get-d3d12.ps1` so `D3D12\D3D12Core.dll` sits beside `victory.exe`.
  - **NVIDIA Streamline SDK (`v2.14.16`):** Download from [NVIDIA-RTX/Streamline](https://github.com/NVIDIA-RTX/Streamline/releases) (`sl.interposer.dll`, `sl.common.dll`, `sl.dlss.dll`, `nvngx_dlss.dll`) into your Streamline folder (`VICTORY_STREAMLINE_DIR`).
  - **External Title Profile:** Place your legal `profile.toml` + `bcpack-tables.dat` in `run-foxhound\profile\` (or set `VICTORY_TITLE_PROFILE_DIR`). Running without a profile disables BCPack texture decoding and indirect-light shaders (logged at startup).
  - **Disk space:** ~`10 GB` free for shader/pipeline caches (`C:` hosts `%LOCALAPPDATA%\NVIDIA\DXCache`; keep `>= 15 GB` free on `C:` before prewarming).

```powershell
# 1. Clone & build (Zen 3 optimization optional)
git clone https://github.com/giangero1/VIctory-RTX3070-8GB.git
cd VIctory-RTX3070-8GB
$env:RUSTFLAGS = "-C target-cpu=znver3"
cargo build --release --locked -p victory

# 2. Pre-warm all shaders & pipelines (once per build/driver update)
.\scripts\rtx3070.ps1 -Mode PrewarmAll

# 3. Play (Series S, DLSS Performance, uncapped -Fps 0)
.\scripts\rtx3070.ps1 -Mode Play -Fps 0 -Dlss performance

# Optional: enable F4 mod menu & JSON story saves
.\scripts\rtx3070.ps1 -Mode Play -ModMenu -SaveCapture
```

<details>
<summary><b>Key `v3.4` Switches & Upstream Documentation Links</b></summary>

| Switch | `rtx3070.ps1` Default | Purpose |
| --- | --- | --- |
| `VICTORY_TITLE_PROFILE_DIR` | `run-foxhound\profile` (if present) | External title profile folder (`profile.toml` + `bcpack-tables.dat`) |
| `VICTORY_PIPELINE_WAIT_ALL`, `VICTORY_SCREEN_WAIT_MS`, `VICTORY_COMPUTE_WAIT_MS` | `0`, `500`, `150` | Caps per-frame synchronous waits on uncached pipelines (`1` / `10000` / `10000` upstream) |
| `VICTORY_PIPELINE_WORKERS`, `VICTORY_PIPELINE_WAIT_MS` | `8`, `100` | Background pipeline worker count & normal draw wait budget |
| `VICTORY_MIRROR_AMBIENT` | `1` (in code) | Ambient lighting pass for interior mirrors (`0`: off) |
| `VICTORY_RAYMISS_KEEP` | `0` | `1`: keep reflection ray-miss dispatches on opaque/alpha layers |
| `VICTORY_TRIM_BELOW_MB`, `VICTORY_TRIM_GENTLE` | `2048`, `1` | Gentle working-set trim below MiB free RAM (`0` disables trimming) |
| `VICTORY_LEILA_MENU`, `VICTORY_SAVE_CAPTURE` | off (`-ModMenu -SaveCapture`) | Opt-in F4 mod menu (`1`) & portable JSON story-save capture folder |
| `VICTORY_STALL_MS` | `0` | Set e.g. `140` only when capturing frame-stall thread stack dumps |

**Further Upstream Docs (`docs/`):**
[Architecture](docs/architecture.md) · [Title Profiles](docs/title-profile-format.md) · [Asset Policy](docs/asset-policy.md) · [DLSS](docs/dlss.md) · [Commands](docs/commands.md) · [Status & Known Issues](docs/status.md) · [Saves](docs/saves.md)

</details>

---

## Credits & Upstream Attribution (`GPL-3.0-or-later`)

Every upstream project, pull request, and author behind this build:

### `v3.3` & `v3.4` Additions
- **[readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound)** (`v0.8.3` `4caeda24`): External Title Profile system (`victory-profile`), `PR #420` (`Yoshi-233`, persistent Sony HID slots), `PR #421` & `PR #422` (`retroiffy`, HID report draining & ultrawide scaling), and **`PR #367`** Part 1 (`HDFreitas`, in-place SSE4a stub patching).
- **[ProjectLeonida/mandy](https://github.com/ProjectLeonida/mandy)**:
  - `PR #2893` (`djrolfes`): LDS-tiled ambient gather & scoped internal UAV barriers
  - `PR #2860` (`djrolfes`): preserve `builder_bounds` root header size guard under wide loads
  - `PR #2861` (`djrolfes`): `Module::bounded()` zero-identity `Add`/`Sub` & budgeted acyclic `Phi`
  - `PR #2862` (`djrolfes`): cache immediate sampler handles in entry block
  - `PR #2847` (`TheGeogeo`): world-gated D3D12 background shader compilation (`VICTORY_D3D12_BACKGROUND=world`)
  - `PR #2688` (`bobcatchris`): fence single-bank fallback under double-buffered loop exchange
  - `PR #2929` (`Claude`): skip `StorePipeline` for stream types unsupported by pipeline library
- **`VIctory-xmem`** (`lobo`): `VICTORY_QUAD_GUARD` (`ramc1312`, guards pixel quad reads from inactive lanes).
- **`Leila` patches** (`tshado` / `tshadofr`): `0025` lit interior mirrors, `0021`/`0023` reflection ray-miss cleanup & ambient/reflection depth states, `0022` 8 GB neutral texture fallback, `0012` gentle Windows working-set trimmer, and `0016`–`0019` opt-in JSON story saves & F4 mod menu.
- **`giangero1/VIctory-RTX3070-8GB`**: Preserved `v3`–`v3.2` Wave64 `lightAtlas` folding, Wave-Wide Fallback, `cube_array.rs`, `vmem_align4`, HDR/compose NaN guards, shadow-ray lighting, non-blocking `RumbleMailbox` + HID `write_handle`, restored read-only `Game:Pad 4` (`0C12:0E15`) support, `rtx3070.ps1` pipeline/trimmer stall caps, and `Prewarm` / `DXCache` tooling.

### Core Upstream Foundation
- **[Marvisak/VIctory](https://github.com/Marvisak/VIctory)**, **`fxceless/victory-fork`**, **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**, **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**, **[DexNom/VIctory](https://github.com/DexNom/VIctory)**, **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**, and **`trustno1-coder/VIctory-NVIDIA`** (plus upstream contributors **Yve**, **qlfu**, **Ethan Anderson**, **Wiktorxd-1**, **0xkn0wh3r3**, **harrisotiropoulos-jpg**, **mint17**, **BE29ZZ**, **ToolxMaster**, **Miquella135**, **adrianmjim**, **Robotniq**, **Capt-Speed**, **henriazz10**, **shawn**, **FQY55kai**, **myokex**, **Spexivus**, **joroyt**, **tightfall**, **Joshua Odom**, **Geckomacabre**, **cxy0072019-sketch**, **lichenlang89**, **Ahyildiz**, **LucaruluDev**).
- **[XCL](https://github.com/ivall/xcl)** (`GPL-2.0-only`) was read as reference only; instruction decoding & emulation were replaced in Foxhound on 2026-12-02.
- **[Microsoft silicon-rans](https://github.com/microsoft/silicon-rans)** (`MIT`): rANS probability models read externally at runtime from a separate BCPack table file (see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).

## License

Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**. See [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).
