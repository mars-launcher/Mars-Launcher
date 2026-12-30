# Polaris work: findings

Status words used here: **measured**, **implemented, untested on hardware**, **needs hardware**, and **not done**.

## Summary

**Mars still does not run on a Polaris card (RX 400 and 500).** The main blocker, drawing without mesh shaders, is **not done**. What was built is the groundwork around it. Nothing was measured, and nothing was run on a Polaris card or in the game.

## Findings

| Switch or change | Files | Default | Expected effect | Uses less of | Visual risk | Status |
|---|---|---|---|---|---|---|
| Polaris cards told apart | `render/card.rs`, `render/pipelines.rs`, `suspect-pack/src/lib.rs` | on | the refusal says why | nothing | none | implemented, untested on hardware |
| `SUSPECT_NATIVE_CACHE_GUARD`, `_DXC_CACHE_MB`, `_VK_CACHE_MB` | `apps/suspect/src/native/driver_cache.rs` | on for Polaris only | a cache that cannot fill memory | disk, RAM | none; later starts compile more | implemented, untested on hardware |
| Vulkan mode settings for Polaris | `apps/suspect/src/native/compat.rs` | Polaris in Vulkan mode only | fewer known wrapper problems | unknown | unknown | needs hardware |
| `SUSPECT_NATIVE_LEAN=1` | `suspect-pack/src/lib.rs`, `apps/suspect/src/native/card.rs` | off | fewer shader instructions on RX 6000 | GPU | possible; the AMD driver has stopped on such forms | implemented, untested on hardware |

## Vulkan wrapper

Checked against VKD3D-Proton's source (main branch, commit `f5210c14`; **not** checked against the 3.2 tag itself).

Set on Polaris: `VKD3D_CONFIG=nodxr`, `VKD3D_DEBUG=err`, `VKD3D_DISABLE_EXTENSIONS=...`. A value the player sets stays. `VKD3D_SHADER_CACHE_PATH` and `DXVK_CONFIG_FILE` were set before.

Not set, against what was asked:

- `VKD3D_FEATURE_LEVEL=12_1`: the source only **raises** capabilities with it (`d3d12_device_caps_override`), so it would claim features the card lacks.
- `VKD3D_SHADER_QUIRKS`, `VKD3D_SHADER_CACHE_PSO_BLOB`, `VKD3D_DGC_EMULATE_MAX_COMMANDS`, `VKD3D_DGC_MULTI_DRAW_BLOCKS`: no such environment variable was found there.

The probe of the Vulkan path on the RX 6900 XT was **not done**: it needs a game run.

## Renderer: what is not done

| Item | Why |
|---|---|
| Mesh shader emulation (compute step, then ordinary draw) | Thousands of lines across translator and renderer; it can only be checked by running the game. |
| Wave32 programs re-made for 64 lanes; lane minimum passed to the translator | Without mesh emulation it changes nothing that can be tried. |
| Barycentrics emulation | Same. |
| Legacy resource barriers | Same. |
| Relaxing `require_shader_caps` and the Vulkan mesh requirement | Refusing is correct while there is no emulation. |
| Suspect Native 3.2.0 AMD switches | Needs that release downloaded and merged; neither was approved or done. |
| 8 GB memory profile additions | Not touched. |
| Build tuning (`target-cpu`, fat LTO, PGO) | Not touched; these builds are heavy on a PC that has been crashing. |

## Design notes for the emulated mesh path

- Each mesh program becomes a compute program that writes vertices and triangles into a buffer, plus a vertex shader that reads them by `SV_VertexID`, then an ordinary draw.
- Count what overflows the buffer and report it. Do not drop it silently.
- Mars's Polaris variant keeps the same special case as other Radeons for the glass program (`render/pipelines.rs`).
- Prior art to read, not copy: `cgz12345/vodka-legacy`, `larp/crates/larp-shader/src/emit/mesh_emu.rs` and `docs/nomesh-cross-project-audit.md` (GPL notices apply if anything is adapted).

## Traps

- AMD's driver shader caches have two folders that may be pruned (`DxcCache`, `VkCache`). `DxCache` is held by AMD's service: never touch it.
- A card can report feature level 12_0 and the newest shader model and still lack mesh shaders.

## Tests

Run on 2026-12-30 on the development PC (RX 6900 XT). None of them is a test on a Polaris card or in the game.

| What | Result |
|---|---|
| Launcher (`suspect-native`) | 197 passed, 0 failed, 6 ignored |
| Shader pack maker (`suspect-pack`) | 54 passed |
| File map (`suspect-core`, `repo_map`) | passes, after the old `darner` folder names in `MAP.md` were corrected |
| Switch list (`suspect-core`, `switch_registry`) | fails, as before this work: `SUSPECT_NATIVE_ENGINE` has no row and some rows name switches it does not find. None of the new switches is among them. |
| Renderer (`suspect-pc`), panel, card and pipeline tests only | 142 passed, 1 failed (`the_quad_masks_program_is...`, which the test script lists as failing in the original too), 7 ignored |

Not run: `cargo test --workspace`, the other 952 renderer tests, a release build of `Mars.exe`, offline shader validation, and the game.

## The new look

The launcher and the in-game panels and menu use one dark neutral glass with a single ember accent, and the small FPS counter is new (a mark down its side turns amber under 50 and red under 30 frames a second). The launcher was checked in a browser with example data; the panels and menu in pictures the tests draw. None of it has been seen in the running game.

## Environment

Base: Suspect Native 3.0.1. Wrapper versions the launcher pins: VKD3D-Proton 3.2 and DXVK 3.2.1. Tests were built in release mode, one job, without link-time optimisation for the renderer.

## Next steps, by expected value

1. The compute form of the mesh programs, tried on the RX 6900 XT behind a test switch.
2. Indirect mesh draws and overflow reports.
3. Wave32 for 64 lanes, barycentrics, legacy barriers.
4. Measure `SUSPECT_NATIVE_LEAN` on the RX 6900 XT.
5. The 8 GB memory profile.
