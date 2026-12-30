# Audit and baseline, before the stability and speed work

2026-12-29, of commit `91d54ce`. Nothing of the program was changed for it. It answers the request section by section: what is there, what is
missing, and what this renderer cannot do. "Test" is what has to pass before a change counts.

## What decides most of the rest

1. **There is one renderer, for Direct3D 12.** It is `native/crates/suspect-pc/src/render/`. There is no Vulkan renderer. The launcher's Vulkan mode
   (`apps/suspect/src/native/compat.rs`) puts VKD3D-Proton's files, which somebody else makes, in the place of Windows' `d3d12.dll`. We cannot ask it for
   Vulkan extensions. So `VK_EXT_present_timing`, `VK_KHR_present_id2`, `VK_EXT_memory_budget`, `VK_KHR_synchronization2`,
   `VK_KHR_fragment_shading_rate`, `VkPipelineCacheHeaderVersionOne`, `VkPipelineCreationFeedbackCreateInfo`, push constants, sparse images and
   FIFO_RELAXED have no place in our code. Each has a Direct3D counterpart below, or none.
2. **An RX 570, 580 or 590 cannot run this game here, and no setting changes that.** Polaris 20 has no mesh shaders. The renderer asks for them before
   it starts (`render/card.rs`, `Can::lacks`), and with reason: 44,581 of the 103,500 pipelines in the shipped list begin with a mesh program, from 6,685 programs
   (`specs/2026-12-28-mars-design.md`). Vulkan is no way round it: the card has none there either. It needs those 6,685 programs made anew as
   compute and vertex programs. Until then a Polaris "path" could be shown but never draw, so it is not added as a switch that does nothing.
3. **No Polaris card is in this PC**, so there is no baseline for one, and none is made up. What can be tested is the choice made for a
   made-up card with its limits.
4. **"War Lighting" is not built.** It is a design and five rows marked "Not built yet" (`war_rooms`, `war_bounce`, `war_contact`, `war_reflect`,
   `war_refresh` in `apps/suspect/src/mars/page/data.json`). There is nothing to rename in shaders, and no player's settings to carry over. What works
   today without ray tracing is the light estimate (`render/light.rs`, `render/estimate.rs`).
5. **The running game does not use the old engine** in `crates/suspect-gpu` and `crates/suspect-hle`. Changes there would be seen by nobody.

## 6. Key bindings (P0)

Files: `native/crates/suspect-pc/src/panels/f1/base/mouse.rs` (what a key does to a row), `panels/f1/menu.rs` (listening for a key),
`panels/f1/look.rs` (the rows), `native/crates/suspect-input/src/mnk.rs` (`bindings.ini`), `controls_ini.rs` (`controls.ini`), `truekeys.rs`.
`mouse.rs` has no test at all.

| # | Fault | Where | Test |
| --- | --- | --- | --- |
| 1 | A new key takes the place of the first key only. Four rows are delivered with two keys (Melee `Space, X`; Cover `Q, Mouse5`; Look behind `C, Mouse3`; Focus `CapsLock, Mouse4`): Melee bound to `F` gets `F, X`. If the new key is there already, all the old ones stay | `rebind_control` | `Esc, P`, bind `F`: `F` and nothing else, in the file too. The same for the four |
| 2 | X, "reset to default", does nothing on a key's row | `look.rs`, `Item::Bind` looks at Enter and Right only | X on a changed row gives its default, also after reading the file again, and works a second time |
| 2b | What a row believes to be its default (`default_text`) is not what the delivered file has for those four | `CONTROLS` | Every row's reset gives what a new `bindings.ini` gives |
| 3 | "Reset all" leaves the rows kept in `controls.ini` as they were: only `bindings.ini` is written | `reset_defaults` | A row of each file changed, reset, both files read again: all as delivered |
| 4 | With TrueKeys on, which is how every player begins, the menu has no key rows and does not say why: they are found only by searching | `base/ready.rs`, `left_out` | The page says whose keys count and how to change that |
| 5 | Two rows can share a line of the file (`A`: Jump and Confirm; `B`: Crouch and Back; `DpadRight`). Which key is whose is known only while the game runs: after a restart a changed key shows on the other row | `SECOND` | `Confirm` bound to `P`, both files read by a new process: still `Confirm`'s |

In order already: a file is written whole or not at all (`save_atomic`); rows are drawn from what was saved, not from a copy; F2, F3, F4, F9 and the
picture key do nothing while a key is listened for (`panels/mod.rs`, `capturing_rebind`); F10 closes nothing then. There is no second window and no
message between programs that could bring an old binding back. Several rows may share a key: that is said, not refused, so there is no conflict to
undo. A row has several keys, each of which does it; there are no key sequences.

## 1. Speed, always on

| Asked | There | Missing | Interface | Test |
| --- | --- | --- | --- | --- |
| No disk work on the window's thread | Copying, deleting and looking for saves run beside it (`mars/mod.rs`, `hear`) | The first look for saves and the size of the shader folder hold the window back (`host`); saving a setting writes on its thread | threads | The page is written without either; both come later |
| Pause the launcher while the game runs | It ends when Play has started the game | Nothing | | |
| At most two frames waiting | The frames are timed by `render/{pace,limit,lead,refresh}.rs`; Reflex on NVIDIA | A swapchain one waits for | `DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT`, `IDXGISwapChain2::SetMaximumFrameLatency` | 60 s of the route: lowest 1 % at least 10 % up, mean frame at most 2 % longer. Otherwise it is not made the default |
| Mailbox, not Fifo | Presents wait for nothing and may tear (`Present(0, DXGI_PRESENT_ALLOW_TEARING)`), flip-discard, three buffers. Direct3D has no Mailbox by name | The mode is in the log, not on the screen | | The overlay's word is what `Present` was given |
| 1 ms timer | Asked for in the game's program only (`system/threads.rs`) | Never given back in words; Windows does it when the program ends, also after a crash | `timeEndPeriod` | After the game the PC's timer is as before |
| Shader cache by card, driver and Direct3D build, with sums | `render/compiled.rs`, `finished.rs`: each entry and each code has its sum, a cut file is cut back to the last whole entry. A second start makes none anew | The words cold, partly warm, fully warm | `ID3D12PipelineState::GetCachedBlob` | As C1 and C5 below |
| Collecting pipelines | `render/ahead.rs` (drawn with), `render/met.rs` (created, not on the list) do it in every game | Nothing worth a second mode | | |
| Budget of the card's memory | `IDXGIAdapter3::QueryVideoMemoryInfo`. Textures nobody shows leave 1 GiB free, on a large card a third of what is above 12 GiB (`render/files.rs`). At choice, textures go beside the card from 90 % on (`render/limit.rs`) | Two lines 5 % apart, and a ceiling of 97 % | the same | A made-up budget: gives back at 90, stops at 85, refuses at 97 |
| Memory in pieces, not one by one | Heaps with placed textures (`render/space.rs`). `CreateCommittedResource` is left in helpers made once | Nothing | `CreatePlacedResource` | |
| Barriers together | `render/layouts.rs`, one call for a group | Nothing measured yet | `ID3D12GraphicsCommandList7::Barrier` | |
| Fewer views, sorted draws, small root signatures, culling on the card | The game's own engine decides them; its programs are translated, not written by us | Needs the maker's source | | |
| Variable rate shading | None | A row, off by default. Only worth it where pixels are what the card waits for | `RSSetShadingRate` | Two flights, measured |
| Foreign overlay DLLs | Named in the log (`render/strangers.rs`) | Keeping them out. Taking another program's DLL out of a process is how crashes and anti-cheat trouble begin: not done | | |
| Anti-Lag 2 | None | Needs AMD's SDK, a download | | |
| Overlay | Frame rate, frame times, card memory, shaders, draws (`panels/overlay/`) | A warning at 90 %, the present mode, how warm the shaders are, what the light costs | | Each figure equals the renderer's own |

## 2. Series S, Series X, auto

The engine asks which console it is on and has its own settings for each. We answer `Xbox Series S` or `Xbox Series X` (`start.rs`), chosen by
`--console` (`apps/suspect/src/main.rs`), the launcher's row "Game version", or F10 > Picture > Console. So the two profiles are the game's own, and
they work today. Missing: the words `auto` and `default`, which name the choice made by the card's memory. That line is at 8 GB now
(`title.rs`, `console_by_card`); the request puts it at 12. Changing it leaves saves and shaders alone. Test: 8, 12 and 16 GB each give the right
one, a choice made by hand stays, and the shader folder is untouched by a change.

## 3. Polaris 20

See "What decides most of the rest", 2 and 3. In the launcher the card's name chooses lighter defaults (`mars/page/app.js`), and nothing says that the game
will not start on it. That is misleading and will be corrected.

## 4. Rage Mode

There: `apps/suspect/src/native/rage.rs`, `native/crates/suspect-pc/src/rage.rs`; one variable for one start, nothing written, so nothing is left when it is
off. It saved 0.7 to 1.1 GB of the PC's memory at the same frame rate on this route. Missing: the switch beside Play, the list of what it changed, the priority of the
game (`SetPriorityClass`), an affinity for processors with two core groups (`SetProcessAffinityMask`; the 5800X here has one, so its gain cannot be
measured here), and the guards below. Not done: changing the frame interval inside the game's file.

## 7. Launch screen and F10 menu

Look: `panels/{load,waiting,theme}.rs`, `panels/f1/look.rs`, already in Mars' colours. Old names in tracked files: `suspect` 10,986 times in 874 files, `darner` 2,276 in 402, `hustler`
230 in 76, and 749 `SUSPECT_NATIVE_*` variables. The file `suspect-native.exe` has to keep its name, because AMD's
driver keeps finished shaders by it. The licence (GPL-3.0) asks that the notices of the earlier authors stay.

## 8. Stability

| Asked | There | Missing |
| --- | --- | --- |
| The card is lost | The report says why and with which option (`render/crash.rs`, DRED), the game ends in order, and that option is off at the next start (`settings/mod.rs`, `without_what_lost_the_card`) | Going on without a new start. The engine holds tens of thousands of objects of the lost device and cannot make them again; only its source could. What can be done: start the game anew, one Rage step lower |
| Cache | Sums, whole files or none, a list of pipelines the driver crashes on (`render/broken.rs`), a separate process that compiles, watched for silence (`native/prepare.rs`) | A mark for a start that did not get through, and leaving the cache out after two |
| Rage guards | | "On trial" until 60 s of steady frames, off after a crash, a line that says so; three generations of settings |

## 9. Tests

The parts are `tools/bench-kit/`. Missing: one command that runs them and writes `qa-report.json`. Going on after a lost card within 3 s (C2) and the
Polaris run (C3, C8) cannot pass, for the reasons above. They will be reported as "not possible", not as passed.

## Baseline

Ryzen 7 5800X, 16 GB, RX 6900 XT 16 GB, driver 32.0.21045.35002, Windows 11, 1920 × 1080 on a 280 Hz screen, FSR Quality, ray tracing on, Rage Mode off. Route
`cam-city60` of the kit: 60 s over the city, each profile twice was planned, in the order default, S, X, X, S, default. The game was started anew each time from the same save.
`low1`: the rate of the slowest hundredth of the frames. Times in ms, memory in MB; `ws` and `private` are the game's own memory at its most, `free` what the PC had left at the least.

| Flight | Frames | FPS | `low1` | Median ms | 99 % ms | Worst ms | Over 50 ms | Draws | Card | `ws` | `private` | `free` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| default 1 | 2,468 | 41.1 | 19.9 | 23.7 | 43.6 | 60.9 | 8 | 6,410 | 8,412 | 9,301 | 18,193 | 392 |
| series-x 1 | 2,489 | 41.5 | 20.8 | 23.4 | 42.1 | 56.5 | 6 | 6,292 | 8,401 | 9,590 | 18,144 | 395 |
| series-x 2 | 2,478 | 41.3 | 20.7 | 23.6 | 41.6 | 80.3 | 8 | 6,351 | 8,446 | 9,615 | 18,093 | 530 |
| series-s 1 | the game crashed before the route, at `suspect-native.exe+0x51f3561` | | | | | | | | | | | |
| series-s 2 | the whole PC stopped (blue screen 0x1A) | | | | | | | | | | | |
| default 2 | not flown | | | | | | | | | | | |

What this says:

- On this card `default` is `series-x`, so the first three are one measurement three times: 41.1 to 41.5 frames a second, and less than half a frame between them. A change
  has to be larger than that to count.
- There is **no number for `series-s`**. Both tries ended in a crash. That may be a fault of that profile or of this PC, and cannot be told yet: in the two weeks before, Windows
  noted 14 fatal errors of the processor, every one from the same core (APIC 0 and 1, bank 5), and 38 restarts without a shutdown. In the first crash the game followed the
  address `0x8000`, which is nothing with one bit changed.
- For the same reason all numbers here are weak. They should be taken again once the processor is put right.
- What is short on this PC is its own memory, not the card's: 392 MB of 16 GB were left, while the card used 8.4 of 15.6 GB.
