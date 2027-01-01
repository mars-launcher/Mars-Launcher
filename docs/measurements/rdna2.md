# RX 6900 XT (RDNA 2): A/B list

What to try on an RX 6900 XT (RDNA 2, 64-lane waves, mesh shaders, DXR 1.1) with Mars's native renderer, one change per run, and what each is expected to do. **Nothing on this list has been measured**: this workstream built and unit-tested the switches on a PC with an RX 6900 XT but did not start the game or the launcher on it. Status words: **measured**, **implemented, untested on hardware**, **needs hardware**.

How to run a run and what to write down: `MEASUREMENT_PLAN.md`. Commands, probes and log lines: `BASELINE_PLAN.md`. How the switches were ported: `FINAL_FINDINGS.md`.

## Before each arm

- Give every arm its own cache folder so a pack or pipeline cache of another arm is not reused: `$env:SUSPECT_NATIVE_CACHE_DIR = "D:\mars-ab\<arm>"`.
- Set the arm's variables in the PowerShell session, then start `Mars.exe` from that session. The launcher passes its environment to the game's program (`native\suspect-native.exe`); `mars.ini` and `menu_style.ini` do not forward `SUSPECT_NATIVE_*` switches.
- Clear the arm's variables between arms (`Remove-Item Env:SUSPECT_NATIVE_...`) or open a new shell.
- Switches that change the shader pack or a translation (`SUSPECT_NATIVE_LEAN`, `SUSPECT_NATIVE_KILLS_GO_ON`, `SUSPECT_NATIVE_AMD_FIXES`, `SUSPECT_NATIVE_RADEON_TRY`) make the pack or the shader cache again on the next start; count the time to reach the world as part of that run only, and take the second start of the same arm for frame rates.
- Leave `SUSPECT_NATIVE_FAST_FP` as it is on AMD (on).
- Take three runs of each arm on the same route (`tools/bench-kit`, route `cam-city60`, about 65 s) and compare the middle one. Keep a change only if it is faster or smaller in all three runs and the picture is the same.

## Arms

| # | Switch | What it does | Expected effect | Status |
|---|---|---|---|---|
| 0 | none | Baseline: `SUSPECT_NATIVE_LEAN` unset, no tries, no kills going on. | Reference for every other arm. | **needs hardware** |
| 1 | `SUSPECT_NATIVE_LEAN=1` | Shader pack made with the trimmed forms NVIDIA cards get (`emit::set_lean(card.nvidia \|\| card.lean)`); pack word gains `-lean`, shader cache key and pipeline manifest hash `emit::lean()`. | Fewer shader instructions on RX 6000. Risk: the AMD driver has stopped on some of these forms before; remove the variable if the game crashes or a surface looks wrong. | **implemented, untested on hardware** |
| 2 | `SUSPECT_NATIVE_AMD_FIXES=1` | Every AMD correction that waits for hardware: today the same as `SUSPECT_NATIVE_RADEON_TRY=ballots`. Pack word gains `-try8`. | First lane of a 64-lane wave looked for in both words of a ballot (`opt::look_at_both_ballot_words`); against black blocks where a pixel program runs at 64 lanes and lanes 0–31 are gone. Picture fix, no speed target. | **implemented, untested on hardware** |
| 3 | `SUSPECT_NATIVE_RADEON_TRY=exits` | `lower::guard_exits` / `fold_guard`: a loop's iteration count stands in the test the loop is left by, as Suspect Classic has it; pack word gains `-try1`. | Fewer loop exits for AMD's compiler to keep masks and registers for; check the picture is unchanged and no driver reset. | **implemented, untested on hardware** |
| 4 | `SUSPECT_NATIVE_RADEON_TRY=lanes` | A first-lane read of a value every lane holds stays in the program as a first-lane read plus `helper_reads_own`, so AMD's compiler is told the value is alike (`v_readfirstlane_b32`, `TRY_LANES`); `-try2`. | Correct pictures where AMD's compiler treats an alike value as differing per lane. May cost a little; check picture first. | **implemented, untested on hardware** |
| 5 | `SUSPECT_NATIVE_RADEON_TRY=ballots` | Same lowering as arm 2, tried on its own; `-try8`. | As arm 2. | **implemented, untested on hardware** |
| 6 | `SUSPECT_NATIVE_RADEON_TRY=fog` | The 31 `EXACT` light-in-fog hashes are lowered with `emit::with_exact_floats` (no fast floats); with `fog` the 32 `REFUSED` light hashes are exact too; `-try128`. | Against blue dots in fog and clouds (one form gave the first four points of a tile a blue hundreds of times too bright). No speed target; watch for dots in the light of lamps too. | **implemented, untested on hardware** |
| 7 | `SUSPECT_NATIVE_RADEON_TRY=numbers` | Fast-float flags `0x18` instead of `0x1f` on the 32-bit float operations `fast_fp` relaxes: `fast` only where NaNs and infinities still hold; `-try4`. | Against black patches in shadows on RX 6000/7000 cards (vodka-rdna). Only matters with `SUSPECT_NATIVE_FAST_FP` on (default). | **implemented, untested on hardware** |
| 8 | `SUSPECT_NATIVE_KILLS_GO_ON=1` | `Radeon::Rdna2GoingOn`: every lane of a leaf or fence goes on past a kill to the end, as on RX 7000 and newer; pack word gains `-going-on`. | Takes away the thin stepped lines above trees (killed lanes' neighbours read textures at a wrong level otherwise). Risk: driver reset; take it back if the card resets. | **implemented, untested on hardware** |
| 9 | `SUSPECT_NATIVE_RADEON_SPARE=wait` or `wait=<n>` | AMD cards only, no translation change: the draws of the power lines wait behind every `n`th of them (default 8), and those of the plants behind each, with a global barrier (`spared::before_the_draw`). | Picture stays as it is. On RX 7000 cards the stop without the wait was seen; on RX 6000 the thin lines were. Use to find out whether an RX 6900 XT stop is of this kind. | **implemented, untested on hardware** |
| 10 | `SUSPECT_NATIVE_RADEON_SPARE=thin` | AMD cards only: the power lines' mesh pipeline is made without conservative rasterization (`ConservativeRaster = OFF`), as all else is drawn. | Far power lines get thinner or have gaps. Diagnostic only: finds out whether the card stops in the conservative pipeline. | **implemented, untested on hardware** |
| 11 | `SUSPECT_NATIVE_RADEON_SPARE=seats` | AMD cards only: pipelines with the seats' pixel program (`0xb564_0b10_7548_3a54`) are left out. | Stadium seats, poles and bins disappear. Diagnostic only, not for play. | **implemented, untested on hardware** |
| 12 | `SUSPECT_NATIVE_RADEON_SPARE=explosions` | AMD cards only: pipelines with the explosions' mesh program (`0x06a8_af4c_9121_76a2`) are left out. | Explosions disappear. Diagnostic only, not for play. | **implemented, untested on hardware** |
| 13 | `SUSPECT_NATIVE_AMD_DEPTH=0` | Off: the light estimate does not look for the picture's depth among the textures a program takes by their numbers. On by default on AMD's and Intel's cards (NVIDIA's programs have registers). | `0` is the old behavior: rooms dark beside white windows. Run against arm 0 to confirm the default is right and see whether looking by number costs anything. | **implemented, untested on hardware** |
| 14 | `SUSPECT_NATIVE_FSR_CLEAN=0` (and default on) | While FSR makes the picture: values that are not a number, endless, or light less than nothing are taken out of the picture and movements FSR reads (`fsr_clean`). On by default on AMD's and Intel's cards; `1` forces on, `0` off. | Counts in the log (`FSR: in <n> pictures ...`) say whether it does anything; `0` compares cost and picture. | **implemented, untested on hardware** |
| 15 | `SUSPECT_NATIVE_CLASS_CONE=1` | Trial switch of the translator: the console's 0 × infinity rule kept only where a class test or exact output reads the product. | Fewer compares and selects with `SUSPECT_NATIVE_FAST_FP`; bright or black dots possible. | exists, not measured here (**needs hardware**) |
| 16 | `SUSPECT_NATIVE_SHADER_OPT=255` | Adds loop-invariant code motion (bit 128) to the default passes. | Fewer instructions in loops; shader cache key changes. | exists, not measured here (**needs hardware**) |
| 17 | `SUSPECT_NATIVE_ROOT_CONSTANTS=1` | Most-read constant views bound as root constant buffers. | Measured 41.9 → 40.2 ms a frame on an RTX 5070 only; not tested on AMD. | exists, not measured here (**needs hardware**) |
| 18 | `SUSPECT_NATIVE_MENU_RT=off` | No ray tracing in the menu. | Less work in the menu only. | exists, not measured here (**needs hardware**) |
| 19 | `SUSPECT_NATIVE_MIP_BIAS=auto` | Texture sharpness by render size. | Picture sharpness; not measured. | exists, not measured here (**needs hardware**) |
| 20 | `tools/build-rdna2.ps1` | Opt-in build tuning: fat LTO, one codegen unit, `-C target-cpu=znver3` (or `x86-64-v3`), one job; default release profile unchanged. | Possibly fewer instructions and smaller binary; build time much longer. Not measured. | **needs hardware** (no build tuning measured) |

## Combining arms

- Screen arms 1–8 one at a time against arm 0 first. `SUSPECT_NATIVE_AMD_FIXES=1` already includes `ballots`; do not set both.
- `SUSPECT_NATIVE_LEAN=1`, `SUSPECT_NATIVE_KILLS_GO_ON=1` and a `SUSPECT_NATIVE_RADEON_TRY=...` can be combined once each passed alone; their bits add up in the pack word (`-going-on`, `-lean`, `-tryN`), so use a fresh cache folder for the combination.
- `SUSPECT_NATIVE_RADEON_SPARE` arms are diagnostics: use them to locate a stop, not to play.
- If an arm crashes or the driver resets, remove its variable: the next start makes the old pack or the old translations again.

## What was checked without the card

Unit tests only: `crates/suspect-shader` (the new lowering switches and their tests), `crates/suspect-pack` (the card word, `tries()`, the fog `exact()` test), `crates/suspect-gpu` (the lean mode in the manifest identity), and the native renderer's `spared` and `fsr_clean` tests where they compile and run. Nothing here proves what the RX 6900 XT's driver does with any arm.
