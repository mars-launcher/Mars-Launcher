# Measurement plan

One change per run. Give every shader trial its own cache folder, so a run does not reuse another's shaders:

```powershell
$env:SUSPECT_NATIVE_CACHE_DIR = "D:\mars-ab\lean"
```

## What to write down for each run

Frame rate drawn and shown, frame time, 1% low, GPU time, the preparing thread's time, RAM (working set and commit), video memory, shared memory, shader cache sizes, time to reach the world, crashes. Run the same place for the same time (`tools/bench-kit/README.md`). Take three runs of each arm and compare the middle one.

Also look at the picture: black blocks, flickering surfaces, missing objects, blue dots, thin tree lines.

Keep a change only if it is faster or smaller in all three runs and the picture is the same.

## Arms on the RX 6900 XT

Full list with what each does and its status: `docs/measurements/rdna2.md`. One change per run, one cache folder per arm, three runs each.

| # | Setting | What it tries | State |
|---|---|---|---|
| 0 | none | baseline | needs hardware |
| 1 | `SUSPECT_NATIVE_LEAN=1` | trimmed shaders, as NVIDIA cards get (`-lean`) | implemented, untested on hardware |
| 2 | `SUSPECT_NATIVE_AMD_FIXES=1` | AMD corrections: first lane in both words of a ballot (`-try8`) | implemented, untested on hardware |
| 3 | `SUSPECT_NATIVE_RADEON_TRY=exits` | loop iteration count in the loop's exit test (`-try1`) | implemented, untested on hardware |
| 4 | `SUSPECT_NATIVE_RADEON_TRY=lanes` | first-lane read of an alike value stays as such (`-try2`) | implemented, untested on hardware |
| 5 | `SUSPECT_NATIVE_RADEON_TRY=ballots` | as arm 2 on its own (`-try8`) | implemented, untested on hardware |
| 6 | `SUSPECT_NATIVE_RADEON_TRY=fog` | light in fog counts exactly, against blue dots (`-try128`) | implemented, untested on hardware |
| 7 | `SUSPECT_NATIVE_RADEON_TRY=numbers` | fast floats without what a NaN or an infinity breaks (`-try4`) | implemented, untested on hardware |
| 8 | `SUSPECT_NATIVE_KILLS_GO_ON=1` | every lane goes on past a kill as on RX 7000 (`-going-on`) | implemented, untested on hardware |
| 9 | `SUSPECT_NATIVE_RADEON_SPARE=wait` | power lines wait behind every 8th draw, plants behind each | implemented, untested on hardware |
| 10 | `SUSPECT_NATIVE_RADEON_SPARE=thin` | power lines without conservative rasterization (diagnostic) | implemented, untested on hardware |
| 11 | `SUSPECT_NATIVE_RADEON_SPARE=seats` | stadium seats, poles and bins left out (diagnostic) | implemented, untested on hardware |
| 12 | `SUSPECT_NATIVE_RADEON_SPARE=explosions` | explosions left out (diagnostic) | implemented, untested on hardware |
| 13 | `SUSPECT_NATIVE_AMD_DEPTH=0` | light estimate without looking up depth by texture number | implemented, untested on hardware |
| 14 | `SUSPECT_NATIVE_FSR_CLEAN=0` | FSR without the clean pass (default on on AMD) | implemented, untested on hardware |
| 15 | `SUSPECT_NATIVE_CLASS_CONE=1` | a trial switch of the translator | exists, not measured here |
| 16 | `SUSPECT_NATIVE_SHADER_OPT=255` | adds loop-invariant code motion | exists, not measured here |
| 17 | `SUSPECT_NATIVE_ROOT_CONSTANTS=1` | measured faster on one NVIDIA card only | exists, not measured here |
| 18 | `SUSPECT_NATIVE_MENU_RT=off` | no ray tracing in the menu | exists, not measured here |
| 19 | `SUSPECT_NATIVE_MIP_BIAS=auto` | texture sharpness by render size | exists, not measured here |
| 20 | `tools/build-rdna2.ps1` | opt-in tuned build: fat LTO, one codegen unit, `-C target-cpu=znver3` | needs hardware |

Leave `SUSPECT_NATIVE_FAST_FP` as it is on AMD.

The Suspect Native 3.2.0 AMD switches are in Mars behind these switches: `SUSPECT_NATIVE_AMD_FIXES`, `SUSPECT_NATIVE_RADEON_TRY`, `SUSPECT_NATIVE_KILLS_GO_ON`, `SUSPECT_NATIVE_AMD_DEPTH`, `SUSPECT_NATIVE_RADEON_SPARE` and `SUSPECT_NATIVE_FSR_CLEAN`. None has been run on hardware. The 3.2.0 RAM-to-VRAM texture cache was not ported (see `FINAL_FINDINGS.md`).

If an arm crashes or draws wrong, remove the variable: the next start makes the old shader pack or translations again.

## Cache guard on the RX 6900 XT (optional)

The guard is off on this card. `SUSPECT_NATIVE_CACHE_GUARD=1` turns it on. It deletes the oldest of the driver's cached shaders, so the next starts compile more.

## Arms on a Polaris card

Today only the pass and fail checks in `BASELINE_PLAN.md`: the game does not start. When a second (compute) form of the mesh programs exists, add:

1. On the RX 6900 XT: mesh shaders against the emulated path, same place, with screenshots side by side.
2. On the Polaris card: emulated path, native Direct3D 12 against Vulkan mode.
3. Log checks: `host device: wave lanes min=64 max=64`, no refusal that names wave size 32, the number of refused pipelines, the number of shaders that did not translate, and any mesh output overflow.
