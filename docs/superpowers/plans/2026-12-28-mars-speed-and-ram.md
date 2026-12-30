# Mars part 1, speed and RAM: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** more frames, fewer stutters and less memory on the RX 6900 XT PC, each gain measured.

**Architecture:** one change at a time, each behind a switch, so one build can run with it on and off. The kit's fixed route is the judge. This replaces the 2026-12-28 RX 6900 XT plan, whose Task 1 (unchanged build) and Task 2 (benchmark set-up) are done.

**Tech Stack:** Rust 1.98.1 (msvc), D3D12/DXR, PowerShell and Python bench kit.

**Spec:** `docs/superpowers/specs/2026-12-28-mars-design.md`

## Global Constraints

- Ray tracing stays as it is in this part; lighting must not change.
- At most four ray structure builds at once on RDNA 2 (`Rays::at_once`); more can lose the card.
- AMD, NVIDIA and Intel stay supported. A change for one maker's cards asks which card it is (`card::radeon()`), and the others keep today's behaviour.
- Intel Arc uses FSR, as in Suspect. XeSS is not in the source and is not promised.
- Nothing is written to `C:\Suspect`, `C:\Grand Theft Auto VI` or the original downloads. No game file, save, log or picture goes into Git.
- One change per commit and per measurement. No build runs during a benchmark.
- Keep a change only if average FPS or memory improves by more than the runs differ among themselves, the 99th percentile frame time is no worse, and the pictures match.

## Review Focus

- A PC whose page file cannot grow: unused textures still go in time (Task 1 test).
- Turning quickly after textures were let go: they come back without long frames (Task 1 measurement).
- A switch that is empty, not a number or far too large: the default is used (Tasks 4, 5).
- A card of another maker: nothing changes for it (Task 3, Task 6 test).
- A benchmark stopped halfway: the player's saves are unchanged (Task 2).

---

### Task 1: Unused textures do not grow the page file

**Files:** `native/crates/suspect-pc/src/render/promise.rs`; switch row in `native/docs/PC_RENDER.md`

**Interfaces:** `Promise::with_growth(&self, counts: bool) -> u64`; `SUSPECT_NATIVE_KEPT_INTO_PAGE_FILE=1` brings the old way back.

- [x] Test `textures_nobody_shows_do_not_make_the_page_file_grow`, with the owner's figures: 4915 MiB kept, 1262 left, 7414 of growth. Old way keeps all; new way keeps 2081 MiB.
- [x] Leave the page file's growth out. The notice to the player still counts it.
- [x] Log this program's share of real RAM and what is free, beside the promise.
- [x] Run all `suspect-pc` tests. Expected: only the six failures the unchanged source has too.
- [ ] Commit, build.

### Task 2: Benchmark, with the change on and off

Needs the owner: other large programs closed, hands off.

- [ ] Point the kit at the new build, with its own cache. Hash `C:\Suspect\native\home\data` before and after. Expected: identical.
- [ ] One warm-up run, then on, off, on, off, on, off. The order evens out heat and Windows' own work.
- [ ] One run with `SUSPECT_NATIVE_PC_RENDER_TIMES=1`: the ten slowest passes of the card.
- [ ] Write `docs/superpowers/results/ram-1.md`: average FPS, 99th percentile, long frames, lowest promise left, the program's real RAM, lowest free RAM, texture reads.

**Gate:** if the card's passes add up to less than 85% of a frame, the processor is the limit: Task 6 comes before Task 3.

### Task 3: Ray structures on RDNA 2

**Files:** `native/crates/suspect-pc/src/render/structures.rs`, `rays.rs`

- [ ] Measure the existing `SUSPECT_NATIVE_PC_RENDER_TOP_BUILD=1`, three runs, no code change.
- [ ] If structures are among the five slowest passes, list a frame's builds and updates, and add the exact change here before coding it: this is where the card can be lost.

### Task 4: Memory the streaming keeps

**Files:** `native/crates/suspect-pc/src/system/streamed.rs`

**Interfaces:** `fn kept_mb(value: Option<&str>) -> usize`; `SUSPECT_NATIVE_STREAM_KEEP_MB`, default 256, allowed 32 to 1024.

- [ ] Test `what_stays_is_the_default_unless_a_sensible_number_is_given`: `None`, `""`, `"x"`, `"0"`, `"5000"` give 256; `"128"` gives 128.
- [ ] Implement, run `system::streamed` tests, commit, measure 128.

### Task 5: Room on the card

**Files:** `native/crates/suspect-pc/src/render/card.rs`, `files_card.rs`

**Interfaces:** `pub(crate) fn short_mb(value: Option<&str>) -> u64`; `SUSPECT_NATIVE_CARD_ROOM_MB`, default 768, allowed 256 to 4096; both `SHORT` constants use it.

- [ ] Test `the_cards_room_is_the_default_unless_a_sensible_number_is_given`: `None`, `""`, `"x"`, `"0"`, `"99999"` give 768; `"1536"` gives 1536.
- [ ] Implement, run `render::card` and `render::files_card` tests, commit, measure 1536.

### Task 6: Built for the processor

**Files:** `E:\Suspect-Fork\scripts\build.ps1`

- [ ] Add `-Zen3` (`RUSTFLAGS=-Ctarget-cpu=znver3`), build, test, measure. This build is for this PC only; a shared build stays general.
- [ ] Then "A build that knows how it is played" in `native/docs/PC_SYSTEM.md`: about 20 minutes of the owner's normal play, merge, rebuild, measure.

### Task 7: Result

- [ ] Record each change, dropped ones too, in `docs/superpowers/results/`. Turn on what is kept, with a test that other makers' cards keep their defaults.
- [ ] The owner plays 30 minutes: no crash, same lighting.
- [ ] Three runs against `E:\Suspect-Fork\baseline`.

## Next plans

Parts 2 (Mars look, menu, saves, icon), 3 (Ares, the light) and 4 (8 GB cards and RX 580) each get their own plan when they begin. Part 2 follows the look described in the design.
