# Polaris on Vulkan, the cache guard, and the 8 GB profile

Status words used here: **measured**, **implemented, untested on hardware**, **needs hardware**, **not done**. Nothing in this page was run on a Polaris card (RX 400 / 500) or in the game; the target PC (RX 580 8 GB, Ryzen 9 7900X, 32 GB RAM) was not used. What the wrapper settings do was checked by reading the pinned VKD3D-Proton 3.2 source, and the code by its unit tests (see [Tests](#tests)).

## What changed

- **Vulkan mode on Polaris** (`apps/suspect/src/native/compat.rs`, `compat/vulkan.rs`, `compat/get.rs`, `native.rs`): the wrapper environment is set from keys verified in the pinned VKD3D-Proton 3.2, including a shader-quirks file; the Vulkan judge reports the card, vendor and device numbers, every required extension and its `maxPushConstantsSize`, and can waive `VK_EXT_mesh_shader` when emulated mesh shaders are active. A player's own `VKD3D_*` / `DXVK_*` value stays. The effective environment is logged once before the game starts.
- **Cache guard and preflight** (`apps/suspect/src/native/driver_cache.rs`, `preflight.rs`, `native.rs`): the AMD shader cache guard has strict path checks and tests, logs Windows commit free/limit and warns when it is short; VKD3D-Proton's `vkd3d-proton.cache*` is removed when the disabled-extension list changes; a preflight line reports the card's VRAM (dedicated / used / budget), shared memory, RAM, commit, pagefile, cache sizes and pinned wrapper versions before every native start.
- **8 GB profile** (`native/crates/suspect-pc/src/render/small8.rs`, `render/card.rs`, `render/mod.rs`, `start.rs`, `settings/mod.rs`): automatic on Polaris cards (RX 400 / 500): card budget at most 7 GiB, textures beside the card when it is full and RAM has room, texture detail one level down by default, ray tracing off and Ares on. A player's environment or `settings.ini` wins.

## Vulkan mode on Polaris: preset and rollback

### Environment set on Polaris in Vulkan mode

Set only in Vulkan mode on a Polaris card, and only when the player has not set that variable. The pinned downloads and hashes in `compat/get.rs` are unchanged (VKD3D-Proton 3.2, DXVK 3.2.1, WARP 1.0.23).

| Variable | Value | Verified in pinned VKD3D-Proton 3.2 source | Purpose |
|---|---|---|---|
| `VKD3D_CONFIG` | `nodxr` | `nodxr` in `config_flag_decl.h` | no D3D12 ray tracing (the card has none; ray tracing is off anyway) |
| `VKD3D_DEBUG` | `err` | `err` in `libs/vkd3d-common/debug.c` | errors only in the wrapper log, not the default noise |
| `VKD3D_DISABLE_EXTENSIONS` | `VK_EXT_mutable_descriptor_type,VK_VALVE_mutable_descriptor_type,VK_EXT_shader_module_identifier` | `libs/vkd3d/device.c:205` | the two mutable-descriptor extensions are the reported cause of graphics PSO failures on Polaris; `VK_EXT_shader_module_identifier` stops the AMD driver reusing nothing and makes VKD3D's own cache effective |
| `VKD3D_SHADER_QUIRKS` | path to `<cache>\vulkan\vkd3d-polaris-quirks.txt` | `libs/vkd3d-shader/vkd3d_shader_main.c:443` (a **file path** in a 128-byte buffer, not a list in the variable) | the quirks file holds `0000000000000000 ffffffffffffffff CLAMP_WAVE_SIZE_TO_THREAD_GROUP32` (all shader hashes; the wave32-in-a-32-thread-group clamp for 64-lane cards, vkd3d #3561). Written by `compat::prepare` before the start; left out when the path is not ASCII or is 128 bytes or longer |
| `VKD3D_SHADER_CACHE_PATH` | `<cache>\vulkan` | `libs/vkd3d/cache.c:3230` | already set before this change; Mars's own cache folder |
| `DXVK_CONFIG_FILE` | `<native>\dxvk.conf` | DXVK's config file | already set before this change |
| `SUSPECT_NATIVE_CVV` | `0` | Mars's own switch | already set before this change; NVIDIA's CVV interface knows only Direct3D devices |

A value the player sets in the environment stays (`for_polaris` checks each name). The log line `native         Vulkan environment: ...` prints the effective `VKD3D_*` / `DXVK_*` variables before the game starts.

### Not set, and why

- `VKD3D_FEATURE_LEVEL=12_1`: present in 3.2 (`device.c:10089`) but it only **raises** what the card is said to do (`d3d12_device_caps_override`); it would claim features the card lacks. Shader Model 6.6 is answered independently by the wrapper's shader-model code. Never set to 12_2 either.
- `VKD3D_SHADER_MODEL`: would forge a capability. Not set.
- `VKD3D_SHADER_CACHE_PSO_BLOB`, `VKD3D_DGC_EMULATE_MAX_COMMANDS`, `VKD3D_DGC_MULTI_DRAW_BLOCKS`: **not read by VKD3D-Proton 3.2** (no such environment variables in its source). They are upstream asks, not invented here. Persisting `VkPipelineCache` needs wrapper source, which is out of scope.
- `VK_EXT_descriptor_buffer`: left out of `VKD3D_DISABLE_EXTENSIONS` on purpose. Disabling it also invalidates the pipeline cache (slow first launch); it is a separate trial. If tried, add it to the variable by hand and expect a recompile.
- FP16: the device feature stays on. VKD3D-Proton 3.2 has a per-shader `FORCE_MIN16_AS_32BIT` quirk (`vkd3d_shader_main.c:401`, used at `dxil.c:1141` to turn off native 16-bit min precision), but it is selected by shader hash and is not stage-scoped: a range covering all shaders would also hit compute shaders where native 16-bit operations are needed (five compute shaders break with native 16-bit off globally). Not enabled until the graphics-only shader hashes are identified on hardware; the quirks file can then name those hashes.
- `VKD3D_CONFIG=single_queue` is never set (research reports it 5× slower); `no_upload_hvv` is not set (low value without ReBAR).
- `VK_EXT_present_timing` is not in the disable list. Research notes that adding it to `VKD3D_DISABLE_EXTENSIONS` avoids a white screen with frame generation under Proton; frame generation is off in the 8 GB profile, so it is left for a frame-generation trial.

### Vulkan judge

`apps/suspect/src/native/compat/vulkan.rs` asks the card in a process of its own (`Mars.exe native-vulkan [emulate-mesh]`). It needs Vulkan 1.3, `VK_KHR_swapchain`, `VK_EXT_robustness2` (or `VK_KHR_robustness2`) and `VK_KHR_push_descriptor`. `VK_EXT_mesh_shader` is required unless mesh emulation is active; with emulation active the judge accepts the card without that extension and still refuses a card lacking any other needed extension. The log names the card, Vulkan version, vendor and device ids, each extension's result, and `maxPushConstantsSize` (Polaris reports 64, which is why ranges over 64 bytes matter).

`mesh_emulation_active()` currently returns `false`. It is the integration point for the mesh-emulation work (thread `fps-finder/mesh-emu`): until that flag exists and emulation actually draws, the judge still refuses Polaris for missing `VK_EXT_mesh_shader`, because the game cannot draw without it. The judge's emulation path is covered by unit tests with a synthetic RX 580 (Vulkan 1.3, no mesh shader extension, push constants 64).

### Rollback

- Set `graphics_mode=native` in `mars.ini` (the launcher's graphics mode setting) or pick native mode in the launcher. That removes the wrapper libraries beside `native\` on the next start and sets none of the Polaris Vulkan variables.
- To keep Vulkan but undo one setting, set that `VKD3D_*` variable yourself; the player's value wins.
- `SUSPECT_NATIVE_CACHE_GUARD=0` turns the cache guard off; `SUSPECT_NATIVE_DXC_CACHE_MB` / `SUSPECT_NATIVE_VK_CACHE_MB` change its limits.
- Deleting `vkd3d-proton.cache*` or the `vulkan` cache folder is safe: the wrapper recompiles its shaders on the next start (slower first launch).
- To undo the 8 GB profile, set `SUSPECT_NATIVE_CARD_BUDGET_MB`, `SUSPECT_NATIVE_RRB` or `SUSPECT_NATIVE_TEXTURE_DETAIL` to your value, or change texture detail in `settings.ini`.

## Cache guard and preflight

The cache guard (`apps/suspect/src/native/driver_cache.rs`) is on automatically for Polaris cards (`SUSPECT_NATIVE_CACHE_GUARD=1` forces it on any card, `0` off). Before a start it removes the oldest files in `%LOCALAPPDATA%\AMD\DxcCache` over `SUSPECT_NATIVE_DXC_CACHE_MB` (default 1500 MiB) and `%LOCALAPPDATA%\AMD\VkCache` over `SUSPECT_NATIVE_VK_CACHE_MB` (default 512 MiB), until each is under its limit. It:

- accepts only an absolute path with no `.` or `..` whose last two components are `AMD` and `DxcCache` or `VkCache`; **`DxCache` is never touched** (AMD's service holds it open);
- keeps the folders and skips files in use;
- logs `AMD <folder>: <held> MB, <removed> MB removed (limit <limit> MB)`.

Why: research reports `DxcCache` reached 4.0 GB and pushed commit to 30.9 GB of a 32.3 GB limit, after which the compile worker died silently and "Compiling Shaders" stayed forever.

`before_start` also logs Windows commit (`native         Windows commit: <free> MB free of <limit> MB (RAM and page file)`) and warns when the commit limit is under 18 GB (what the game is said to need) or commit headroom is under 4 GB. `preflight::report` prints one `native         preflight:` line before a start: card name and ids, dedicated VRAM (used / budget), shared memory (used / budget), RAM total / free, commit limit / free, pagefile setting (system-managed or fixed maximum), the three cache sizes, the pinned wrapper versions, and whether the 8 GB profile is active. `native         preflight warning:` lines appear when commit is short, free RAM is under 2 GB, or no pagefile was found. Anything Windows cannot answer is left out, not guessed.

`note_extensions` stores the effective `VKD3D_DISABLE_EXTENSIONS` value in `<cache>\vulkan\mars-vkd3d-extensions.txt`. When the marker is missing or the list changed, it removes plain files named `vkd3d-proton.cache*` directly in that folder (not in subfolders, and nothing else) and writes the marker. That is what makes a changed extension list recompile the wrapper's shaders instead of loading stale ones. (The extension list is the only input tracked by the marker; changing `VKD3D_CONFIG` or the quirks file does not clear the cache — delete `vkd3d-proton.cache*` by hand after such a trial if needed.)

## 8 GB profile (automatic on RX 400 / 500)

`native/crates/suspect-pc/src/render/small8.rs` applies the profile once at the start, before `settings::load`, so the default texture detail is already in the engine's first settings. It logs `PC renderer: 8 GB profile (RX 400/500, ...)`.

| What | Value on Polaris | Player override | Notes |
|---|---|---|---|
| Card memory budget | seven eighths of the card's own memory, at most 7 GiB (7,168 MiB on an RX 580 8 GB) | `SUSPECT_NATIVE_CARD_BUDGET_MB` | `limit::set_most`; the budget the renderer plans with |
| Textures beside the card when it is full | on | `SUSPECT_NATIVE_RRB` (`0` / `1`) | Reverse ReBAR (`limit::set_beside`): its own guards move textures to PC memory only past the card's line or 97 % ceiling and only while the PC keeps 2 GiB free (`limit::ordinary_has`); with room on the card nothing moves |
| Texture detail | one level down (`1`) | `SUSPECT_NATIVE_TEXTURE_DETAIL`, or `settings.ini` | streamed textures one level coarser; whole-object textures keep their levels |
| Ray tracing | off | `SUSPECT_NATIVE_MENU_RT` | already off on a card without DXR 1.1 (`render/light.rs`) and with the existing 8 GB / Series S defaults; Ares (balanced) lights the scene |
| Console profile | Series S | `SUSPECT_NATIVE_CONSOLE` | existing automatic choice for cards up to 12 GiB (`profile.rs`); Series S streaming target starts at a third of the capped card (~2,389 MiB) and grows only while the capped card has room; staged reads wait at most 128 MiB; kept textures leave at an eighth free |

Why these numbers: the target is 8 GB VRAM / 32 GB RAM. Seven eighths leaves an eighth (1 GiB) of headroom under the card's own memory for the desktop, the wrapper and driver allocations; 7 GiB is the cap for any Polaris card reporting more. Research on Polaris forks reports 6–6.6 GB VRAM and 20–23 GB RAM in use, so the card cap matters and the 32 GB PC RAM is enough for textures beside the card and a system-managed pagefile. The commit limit check (18 GB) and pagefile warning in preflight cover the 16 GB case too.

Detection uses the first DXGI adapter at start (the profile runs before `settings.ini` is read, so the adapter row cannot be known yet). On the single-GPU target PC that is the RX 580; on a multi-GPU PC where another adapter is chosen, the profile goes by the first adapter. This is documented, not fixed here.

## FSR and frame generation

- **FSR upscaling stays working.** Nothing in this change disables FSR upscaling or the upscaler path; FSR is the upscaler for a Polaris card (DLSS needs NVIDIA). Upscaling lowers the internal render size and is the main GPU-side saving on an RX 580.
- **Frame generation stays off in the 8 GB profile and is not a default win.** Research reports host FSR frame generation under the wrapper waits 21–41 ms/frame on the serial submit thread (`Present()` waits on the previous interpolation); moving present and the wait off the submitting thread is a separate change. Native release notes also say FSR frame generation at 4K on cards of 8 GB or less lowers FPS a lot. No frame-generation default is changed here.
- If frame generation is tried later on Vulkan, research notes that adding `VK_EXT_present_timing` to `VKD3D_DISABLE_EXTENSIONS` avoids a white screen under Proton; it is not in the default disable list now because frame generation is off.
- FSR 4 / 3.x DLLs and the FSR path are not downloaded or changed here.

## Measurement arms (not run)

Nothing below was run; these are the arms to run on hardware. Do not treat any number as measured.

**RX 580 8 GB (needs hardware):**

1. Native Direct3D 12 baseline: `graphics_mode=native`, default profile. Expect the launcher to refuse (no mesh shaders / Polaris on the native path) until emulation lands; record the refusal and the `preflight` line.
2. Vulkan mode: `graphics_mode=vulkan` with the wrapper files fetched in the launcher's settings (it needs `d3d12.dll`, `d3d12core.dll`, `dxgi.dll`; `Mars.exe get-fsr` fetches FSR as in `docs/environment-variables.md`). Capture `play.log`: `native         preflight:`, `native         Vulkan environment:`, `native         vulkan: ...`, `PC renderer: 8 GB profile ...`, `native         AMD DxcCache: ...`, `native         Windows commit: ...`, `RRB:` lines if any.
3. A/B on the wrapper: with and without `VKD3D_DISABLE_EXTENSIONS` (remove `VK_EXT_shader_module_identifier`, or add `VK_EXT_descriptor_buffer` as a separate trial; expect a recompile), and with/without the quirks file (delete `vkd3d-proton.cache*` when changing it).
4. 8 GB profile arms: default (profile on) vs `SUSPECT_NATIVE_CARD_BUDGET_MB=8192` and `SUSPECT_NATIVE_RRB=0` vs `SUSPECT_NATIVE_TEXTURE_DETAIL=full`. Record frame time / FPS, VRAM used/budget from preflight and logs, commit, RAM, stutter, crashes.

**RX 6900 XT 16 GB (development PC, can simulate the 8 GB profile without Polaris):**

Set `SUSPECT_NATIVE_CARD_BUDGET_MB=7168`, `SUSPECT_NATIVE_RRB=1`, `SUSPECT_NATIVE_TEXTURE_DETAIL=1 level down`, `SUSPECT_NATIVE_CONSOLE=series-s`, `SUSPECT_NATIVE_MENU_RT=off`. The profile's own log line does not appear (the card is RDNA 2), but the limit, RRB, texture detail and console row apply. This arm was not run in this thread.

## Tests

Run on 2027-01-01 on the development PC (RX 6900 XT, 16 GB RAM), not on a Polaris card and not in the game. After the branch was rebased onto `main` (`8495a65`, the December 31 tag), the launcher check and tests, and the native check, were run again (215 launcher tests now; main adds nine).

| What | Command | Result |
|---|---|---|
| Launcher unit tests | `cargo test -p suspect-native --bin suspect-native` | 206 passed, 0 failed, 6 ignored (197 passed, 6 ignored before this work; 9 tests added) |
| Repository map | `cargo test -p suspect-core --test repo_map` | 2 passed (new page is in `MAP.md`) |
| Native renderer compile | `cargo check --manifest-path native/Cargo.toml -p suspect-pc --lib` and `--lib --tests` | passed (dev profile; no warnings in the changed files) |
| Native targeted unit tests | debug test binary, filters `render::small8`, `profile::tests`, `render::card::tests`, `render::limit::tests`, `settings::tests`, `render::files_card::tests` | 2 + 6 + 6 + 6 + 15 + 8 passed, 0 failed (1 ignored in `files_card`) |
| Switch registry | `cargo test -p suspect-core --test switch_registry` | fails as before this work (pre-existing undocumented switches); no new switch was added by this change |

Not run: the full renderer suite (the rest of the 1,063 `suspect-pc` unit tests), any release build of `Mars.exe`, the game, and any run on an RX 580. The development PC's build script compiles replacement HLSL with four concurrent `dxc` processes; under low free memory those crashed in this session, so the launcher test build used a local serializing wrapper around the same Windows Kits `dxc.exe` (no repository change).
