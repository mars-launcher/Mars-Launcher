# Handoff

## State

- Goal: run Mars well on a Polaris card (RX 580 class). **It does not run on one yet**: no mesh shaders, and no emulation of them.
- Done: Polaris detection, AMD shader cache guard, Vulkan mode settings, the `SUSPECT_NATIVE_LEAN` trial switch, a new look for the launcher and the in-game panels.
- Details and status of each item: `FINAL_FINDINGS.md`. How to check: `BASELINE_PLAN.md`, `MEASUREMENT_PLAN.md`.

## Files touched

- Polaris: `native/crates/suspect-pc/src/render/card.rs`, `render/pipelines.rs`, `crates/suspect-pack/src/{lib,main}.rs`, `apps/suspect/src/native/{compat,card,driver_cache}.rs`, `apps/suspect/src/native.rs`, `docs/environment-variables.md`.
- Look: `apps/suspect/src/mars/page/{page.html,app.js}`, `native/crates/suspect-pc/src/panels/{theme.rs,overlay/{small,line,stats,draw}.rs,f1/overlay/dfont.rs}`.

## Traps for the next session

- The PC has blue-screened during builds and at idle. Commit first, build with one job at low priority, and do not run the game unasked.
- `E:\Suspect-Fork\tmp\gametest.ps1` builds and runs the game crates' tests (`-Jobs 1`).

## Next

Start the compute form of the mesh programs behind a switch that the RX 6900 XT can use, with offline tests of the records it writes. See the design notes in `FINAL_FINDINGS.md`.
