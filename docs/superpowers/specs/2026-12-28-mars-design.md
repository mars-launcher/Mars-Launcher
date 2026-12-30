# Mars: design

Status: approved 2026-12-28, the look in part 2 too.

## Why
More frames and less memory on an RX 6900 XT, Ryzen 7 5800X, 16 GB PC; a menu that is easy to find your way in; a way to play without ray tracing; a path to 8 GB cards such as the RX 580.

## What was found (2026-12-28)
- RAM now runs at 3200 MT/s. The Hostage session was short: 8 samples in the world, median 39 FPS. Not a benchmark.
- Windows had 1.2 GB left of 36.7 GB of RAM plus page file; the program's own total was 22.5 GB, the card's memory included. Card memory reached 13.1 GB.
- Ray tracing's own structures took about 1.1 GB.
- The renderer refuses a card without mesh shaders. 44,581 of the shipped list's 103,500 pipelines use them, from 6,685 mesh programs.
- AMD programs are already made 64 lanes wide, which is what Polaris runs. Shader model 6.6 and enhanced barriers on Polaris are not confirmed.
- Without rays the present stand-in only knows light from what is on the screen, held in 64x36 cells. That is the likely cause of dark rooms.
- Textures can already go to RAM when the card is full (`SUSPECT_NATIVE_RRB`), off by default. Its cost in frames was never measured.

## Part 1: speed and RAM
- Benchmark the unchanged version first, then one change at a time. Keep a change only if it is faster or uses less memory, with no worse 1 % lows and no picture change.
- RAM, in this order: what the program keeps after it is done with it (pipelines, staging, read blocks), the engine's streaming pool, then the page file's headroom.
- RDNA 2: ray structure builds (at most four at once, smaller after building), heaps, barriers, what runs beside the graphics queue.

## Part 2: Mars look, menu, saves, icon
- Look as in `Mars-Design/mars-mockup.html`, which copies the user's picture (`mars-ui/reference.webp`, 1024 x 1024): dark see-through plates with a thin light edge, white MARS name above the horizon, a centred orange Play button, six tiles with icons in two rows. The page or tab you are on has a hot orange line with a glow; a chosen option has a glowing ring. No half circles. The font is Inter, which Suspect already ships.
- Planet: a height map (8192 x 1280, about 56 MB of card memory with its smaller copies) made once at start. Each point is found by stepping through the hills, so craters and low hills stand up a little and cast soft shadows. The user wants it simple and smooth: no ravines, no hard cliffs. A small sun sits upper right, on the side the light comes from. Stars twinkle one by one and drift, with a shooting star now and then. 30 frames a second at the most; 0.74 ms a frame at 1920 x 1080 on the RX 6900 XT. All of it is let go before the game starts, and "Planet and stars" can be set to Still.
- Four pages: Play, Settings, Graphics card, Saves. Play has the six choices people change most under the Play button. Settings has fourteen groups down the left side with every row of Suspect's menu in plain words; the chosen row's description and cost sit below or beside the list. No preview picture. One search covers all of it. Q and E switch groups. Changes wait for Save, and Undo takes them back.
- Graphics card: AMD, NVIDIA or Intel, each with a drawn card and its own colour. Pressing one opens its two memory sizes ("AMD" and "AMD 8 GB") and its architectures: RDNA 4, RDNA 3, RDNA 2, Polaris 20; Blackwell, Ada Lovelace, Ampere, Turing; Battlemage, Alchemist. Each shows a drawing of its biggest chip. Names never mention DLSS or other features; the choice still sets them (upscaler, whose frame generation, how many extra frames). The card found is chosen by itself. Rows that only another maker's cards use are hidden.
- Rows not in Suspect yet: three for Ares (light without ray tracing, see part 3), card memory to keep free, unused textures to keep, loading memory kept in RAM, the planet, and two for save backups. Those that are not built are marked "Not built yet".
- Suspect's panels, tabs and wording go. Setting names inside files stay, so old settings still load.
- Icon: the top half of Mars rising from the bottom edge.
- How it is shown: a start without arguments opens `apps/suspect/src/mars` in a window with WebView2. Play starts the game in a process of its own and the launcher ends, so it costs the game nothing. Without WebView2 the game starts directly, as before.
- Delete shader cache (Settings, Memory): deletes the translated shaders and the driver's pipelines after a second press, never while the game runs. The lists of which pipelines the game uses stay, and so do saves and settings.
- Other ways to draw, for when Windows' own Direct3D 12 does not work: "Vulkan Compatibility Mode" (Picture, Compatibility) and "CPU Software Emulation (WARP)" (Experimental, under a warning: 1 to 5 FPS, only for tests). They are one value (`graphics_mode` in `mars.ini`), so turning one on turns the other off. `apps/suspect/src/native/compat.rs` puts a mode's files beside the game's program (`native\`, never the game's own folder) before every start and takes them away again; a file of somebody else's in the way is set aside and comes back. A note there has the names and hashes of ours. The files are downloaded only when the player presses "Get files", one version each, checked by hash.
- Vulkan mode is asked about before it is used: Vulkan 1.3, what VKD3D-Proton needs, and mesh shaders. Without mesh shaders this game draws nothing in it either, so it is no way out for the RX 580: that stays part 4.
- WARP has no hook library. The renderer is our own source and is told to take that adapter (`SUSPECT_NATIVE_ADAPTER=warp`).
- Saves: Mars looks in the folders known launchers use and shows what it finds. It copies only when asked, backs up what it replaces, and never changes the original.
- Credits to Suspect and Darner stay, as the licence requires.

## Part 3: Ares (lighting without ray tracing)
Built 2026-12-29, and called War system before that. The player's later wishes changed the way: light and shade of what is near are worked out from the picture (screen space, half its size, kept from frame to frame), over the light estimate there was. `native/docs/PC_RENDER.md`, "Ares", says how. The saved light of way 2 is not built: it may come on top for light that is off the screen.

Ways considered before:
1. Tune the present stand-in. Cheap, but it cannot know light that is off the screen.
2. Chosen then: saved light. With ray tracing on, a strong card records the light of places into a compact map of points in the world. With it off, Ares lights rooms from that map and nothing is built or traced for rays. Places without a record use the improved stand-in.
3. Light computed offline from the game's models. Best coverage, but needs the whole world and its materials outside the game: too large.

Limits: sun, weather and switched lamps change light, so the map keeps daylight and lamplight apart; reflections will be simpler. A trial in one dark room comes first. If the map cannot be made to line up with the world, this part comes back for a new decision.

## Part 4: RX 580 and 8 GB cards
- 8 GB profile: Ares, smaller textures, a limit under 8 GB, textures into RAM only when the card is full and RAM has room. Testable here by limiting the RX 6900 XT.
- RX 580: a second form of each mesh program (a compute step that writes triangles, then an ordinary draw). A switch makes the RX 6900 XT use it, to test the picture here.
- First step: a small checker someone runs on a real RX 580. If the driver lacks shader model 6.6 or enhanced barriers, those need replacing too.
- No promise of a playable frame rate until it has run on a real card.

## Order
1, 2, 3, 4. Each part is built, tested and playable before the next begins, each change its own commit.

## Not in this design
Online play, new game content, NVIDIA features, the closed Suspect launcher.
