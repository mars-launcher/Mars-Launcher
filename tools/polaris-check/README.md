# polaris-check

Standalone checker for the Polaris work (Mars Polaris plan, Phase 1 item 6). It reads a Mars
log (or the newest one under `%LOCALAPPDATA%\mars\logs`), prints the D3D12 capabilities the log
recorded (`wave lanes min=.. max=..`, mesh shader support mode, card, ReBAR, startup refusals),
the wrapper/Polaris environment of the shell, the emulated-mesh mode status (from the source
tree: translator implemented, renderer/pipeline wiring constants), and checks the RX 580 session
log assertions of `MEASUREMENT_PLAN.md`.

    python tools/polaris-check/check.py [log-file]

Stdlib only (Python 3); safe to run on the RX 580 once the stable build exists. It does not
start the game.
