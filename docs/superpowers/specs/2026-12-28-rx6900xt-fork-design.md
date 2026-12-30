# Suspect fork for one PC: design

Status: waiting for approval. No product code has been changed.

## Why

More FPS, fewer stutters and lower memory use on this PC, with Claude Code making the source changes.

PC: Ryzen 7 5800X, Radeon RX 6900 XT (16 GB, RDNA2), 16 GB RAM, 1920x1080 at 280 Hz, Windows 11.

## Rules

- **Decided by the owner:** ray tracing stays on (`ray_tracing = hardware`), the lighting looks the same, and the work centres on the graphics card.
- No pass that makes light, shadows or reflections is removed, shortened or run less often.
- The driver safety limits for RX 6000 cards stay, including at most four ray structure builds side by side (`rays.rs`, `at_once`). They prevent lost-card crashes.
- Not goals: other PCs, a rewrite of the renderer, FPS gained only through frame generation.
- It fails if it crashes more, looks different in lighting, or "feels faster" without numbers.
- The installed game in `C:\Suspect`, its saves and the original downloads are not modified. The fork gets its own folder.
- GPL-3.0-or-later: if the fork is shared, its source is shared and notices stay.

## What today's logs show

Sessions of 2026-12-28, five-second samples with more than 2,500 draws. FPS is before frame generation. Scenes and settings differed, so these are clues, not a benchmark.

| Session | Rays | World drawn at | Median FPS at 2.5-5k / 5-8k / over 8k draws |
|---|---|---|---|
| 11:00 | off | 0.93 of 1080p | 44 / 37 / 37 |
| 11:27 | on | 0.93 of 1080p | 30 / 32 / 24 |
| 11:58 | on | 1280x720, FSR 4.1.2 | 54 / 40 / 38 |
| 12:13 (one hour) | on | 1280x720, FSR 4.1.2 | 38 / 34 / 31 |

- Ray tracing appears to cost a real share of the frame, but how much is unknown.
- 1280x720 has about half the pixels of 0.93 scale, yet FPS did not double. Part of the limit is probably not pixels: ray structures, or the processor's recording of draws.
- In a sampled moment of the hour-long session, recording took 19.7 ms of a roughly 28 ms frame. The processor may become the limit soon after the card gets faster.
- Card memory: usually about 13.7 of 14.4 GB, 99% at the worst.
- 623 long frames, 68 over 100 ms. The largest named cause was waiting for the card (312).
- About 19 instance structures are built and 38 geometry structures updated per frame.
- RAM ran short 50 times; its lowest was 1.46 GB free.

The logs hold no per-pass card times. Which pass is slow is therefore unknown.

## Approaches

- **A. Settings only.** Safe, quick, limited.
- **B. Measure, then targeted code changes.** Chosen: recommended earlier, and the owner's answer fits it.
- **C. Rewrite large parts of the renderer.** Most potential, highest risk of crashes and wrong pictures.

## Design

### 1. Baseline

Build the unchanged source with `bench-remote`, build files on E:. Copy `tools/bench-kit` outside the repository and use its fixed route with ray tracing on and frame generation off.

- Three normal runs for FPS, 1% lows, long frames, card memory and RAM.
- One extra run with `SUSPECT_NATIVE_PC_RENDER_TIMES=1` for the card's time per pass. It is kept separate because the timer itself may cost time.

The owner should turn on D.O.C.P. (RAM at 3200) before the baseline, so that gain is not credited to code. Resizable BAR needs no action: the log says `in_place: true`.

### 2. Changes, one at a time

The timing run decides the order. Candidates:

1. **Ray structures** (`structures.rs`, `rays.rs`). Try the existing switch `SUSPECT_NATIVE_PC_RENDER_TOP_BUILD=1`, which builds instance structures faster but may trace slower. Then look for repeated unpacking or waits that can go. The same rays are traced.
2. **Upscaler** (`fsr.rs`). The log offers 4.1.2, 3.1.6 and 2.3.4, and 4.1.2 is used. Add a choice and measure 3.1.6. This can change sharpness and shimmer, so the owner compares pictures before it becomes the default.
3. **Card memory** (`files_card.rs`, `system/aim.rs`). Start making room for textures earlier than the present 768 MiB, to cut stutter near the limit. Texture quality must not visibly drop.
4. **RAM** (`system/streamed.rs`, `system/trim.rs`). Smaller kept caches on a 16 GB PC, only where re-reading does not cause stutter.
5. **Processor build.** Tune for Zen 3 and use the documented profile-guided build. Do this once the card is no longer the clear limit, or first if the timing run shows the processor already is.

Each change is its own Git commit and has a switch back to the old behaviour where practical.

### 3. Keep or drop

A change stays only if all of these hold over three runs before and three after:

- average FPS or 1% lows improve by more than the spread between identical runs, and neither gets worse by more than that spread;
- or, for memory changes, use or long frames fall and FPS holds;
- fixed-camera screenshots show the same lighting;
- the relevant tests pass, and a 30-minute play session has no crash or lost card.

### 4. Result

A separate build with a "This PC" preset, plus a table of every change tried and its numbers, including the ones dropped.

## Risks

- Changes near ray structures can stop the graphics driver. Save other work before those tests.
- The bench kit reads and writes the running game's memory, which some anti-virus programs dislike. If they block it, stop and ask; do not switch protection off.
- The kit expects one exact game build. If this copy differs, use the built-in F1 benchmark instead.
- C: had 24 GB free, so caches and builds go to E: (190 GB free).

## Left to the builder

Names of switches, exact thresholds, and the order of changes after the timing run.
