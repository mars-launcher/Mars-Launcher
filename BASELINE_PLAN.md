# Polaris: baseline

Where the code stands for AMD's RX 400 and 500 cards (Polaris, GCN 4), and how to check it. Nothing here was run on such a card.

**The game does not start on them.** They have no mesh shaders, and Mars cannot yet draw without them.

## Commands

```powershell
cargo test --workspace
```

```powershell
cargo build --release -p suspect-native
```

```powershell
.\Mars.exe run "<path to game_scarlett_master.exe>" --console series-s
```

- Vulkan mode: the launcher's compatibility setting, or `graphics_mode=vulkan` in `mars.ini`.
- The native renderer's tests are a second workspace: `cargo test --release --manifest-path native/Cargo.toml -p suspect-pc --features suspect-pc/bench-remote --lib`.
- Benchmark kit: `tools/bench-kit/README.md`.

## What exists and what is missing

| Piece | Where | State |
|---|---|---|
| Card is recognised as Polaris | `native/crates/suspect-pc/src/render/card.rs:58`, `crates/suspect-pack/src/lib.rs:61` | exists |
| Refusal names what is missing | `card.rs:105` (`Can::lacks`), `card.rs:478` | exists |
| Second gate: shader capabilities | `crates/suspect-gpu/src/host.rs:2856` (`require_shader_caps`) | unchanged: refuses without barycentrics or mesh shaders |
| Third gate: enhanced barriers | `crates/suspect-gpu/src/host.rs:3692` | unchanged: no legacy barrier path |
| Mesh pipelines refused | `crates/suspect-gpu/src/pipeline/host.rs:847` | unchanged |
| Mesh draws recorded | `native/crates/suspect-pc/src/render/recorder.rs:1094` | unchanged |
| Mesh shader translation | `crates/suspect-shader/src/emit/lower.rs:7222` (`mesh_prologue`) | unchanged: no compute form |
| Wave size on a 64-lane-only card | `crates/suspect-shader/src/emit/lower.rs:3315` | unchanged: no re-emission for 64 lanes |
| Wave lanes logged | `crates/suspect-gpu/src/host.rs:3385` | exists (not passed to the translator) |
| Vulkan mode requires mesh shaders | `apps/suspect/src/native/compat/vulkan.rs:16` | unchanged, on purpose while there is no emulation |
| Vulkan mode settings for Polaris | `apps/suspect/src/native/compat.rs:106` | exists |
| AMD shader cache guard | `apps/suspect/src/native/driver_cache.rs` | exists |

## Log lines to look for

- `PC renderer: the card: <name>, ...` with what the card can do.
- `host device: wave lanes min=64 max=64` on Polaris (expected, not seen).
- `native         AMD DxcCache: <held> MB, <removed> MB removed (limit <n> MB)` from the launcher.

## Pass and fail for the first session on a Polaris card

Today's build:

1. Pass: the game does not start, and the launcher says the card lacks mesh shaders.
2. Pass: the two `native         AMD ...` lines appear, and only the oldest files of those two folders are gone.
3. Fail: any other message, a crash, or a file removed outside `AMD\DxcCache` and `AMD\VkCache`.

After mesh emulation exists: the game reaches the world, no pipeline is refused for wave size 32, no mesh output overflow is reported, and 30 minutes of play pass without a crash. No frame rate target is set: none is known.
