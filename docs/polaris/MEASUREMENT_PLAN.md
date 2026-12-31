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

| # | Setting | What it tries | State |
|---|---|---|---|
| 0 | none | baseline | needs hardware |
| 1 | `SUSPECT_NATIVE_LEAN=1` | trimmed shaders, as NVIDIA cards get | implemented, untested |
| 2 | `SUSPECT_NATIVE_CLASS_CONE=1` | a trial switch of the translator | exists, not measured here |
| 3 | `SUSPECT_NATIVE_SHADER_OPT=255` | adds loop-invariant code motion | exists, not measured here |
| 4 | `SUSPECT_NATIVE_ROOT_CONSTANTS=1` | measured faster on one NVIDIA card only | exists, not measured here |
| 5 | `SUSPECT_NATIVE_MENU_RT=off` | no ray tracing in the menu | exists, not measured here |
| 6 | `SUSPECT_NATIVE_MIP_BIAS=auto` | texture sharpness by render size | exists, not measured here |

Leave `SUSPECT_NATIVE_FAST_FP` as it is on AMD.

`SUSPECT_NATIVE_AMD_FIXES`, `SUSPECT_NATIVE_RADEON_TRY`, `SUSPECT_NATIVE_KILLS_GO_ON` and the other Suspect Native 3.2.0 AMD switches are **not in Mars**: setting them does nothing.

If arm 1 crashes or draws wrong, remove the variable: the next start makes the old shader pack again.

## Cache guard on the RX 6900 XT (optional)

The guard is off on this card. `SUSPECT_NATIVE_CACHE_GUARD=1` turns it on. It deletes the oldest of the driver's cached shaders, so the next starts compile more.

## Arms on a Polaris card

Today only the pass and fail checks in `BASELINE_PLAN.md`: the game does not start. When a second (compute) form of the mesh programs exists, add:

1. On the RX 6900 XT: mesh shaders against the emulated path, same place, with screenshots side by side.
2. On the Polaris card: emulated path, native Direct3D 12 against Vulkan mode.
3. Log checks: `host device: wave lanes min=64 max=64`, no refusal that names wave size 32, the number of refused pipelines, the number of shaders that did not translate, and any mesh output overflow.
