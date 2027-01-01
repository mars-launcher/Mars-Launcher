#!/usr/bin/env python3
"""Polaris capability and emulated-mesh status checker (Mars Polaris plan, Phase 1 item 6).

Reads a Mars log (the newest under %LOCALAPPDATA%\\mars\\logs or logs/ beside the program,
or the path given), reports the D3D12 capabilities the log recorded, the wrapper
environment in this shell, the emulated-mesh mode status, and checks the log assertions
of MEASUREMENT_PLAN.md for an RX 580 session. Stdlib only; runnable on the RX 580 later.

    python tools/polaris-check/check.py [log-file]
"""

import argparse
import os
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]

# (key, regex, description) - the log lines the checker looks for.
LINES = [
    ("wave_lanes", re.compile(r"host device: wave lanes min=(\d+) max=(\d+)"), "WaveLaneCountMin/Max"),
    ("mesh_mode", re.compile(r"host device: mesh shader support mode=(\w+)"), "mesh shader support mode"),
    ("mesh_shaders", re.compile(r"host device: mesh shaders supported=(\w+)"), "mesh shaders supported"),
    ("card", re.compile(r"PC renderer: the card: (.+)"), "native renderer card"),
    ("radeon", re.compile(r"PC renderer: one of AMD's cards \(([^)]+)\)"), "Radeon kind"),
    ("rebar", re.compile(r"host device: ReBAR: ([^\n]+)"), "ReBAR"),
    ("unsupported", re.compile(r"host device: unsupported GPU: it does not support ([^\n]+)"), "startup refusal"),
    ("shader_caps", re.compile(r"host device: (SV_Barycentrics and mesh shaders[^\n]*)"), "shader caps refusal"),
]

COUNTS = [
    ("pipeline_refused", re.compile(r"host pipeline refused")),
    ("does_not_translate", re.compile(r"shader does not translate")),
    ("wave32_refused", re.compile(r"wave lane count of 32")),
    ("mesh_dispatch", re.compile(r"DispatchMesh")),
]

ENV_PREFIXES = ("VKD3D_", "DXVK_", "SUSPECT_NATIVE_MESH_EMU", "SUSPECT_NATIVE_CACHE_GUARD", "SUSPECT_NATIVE_LEAN", "SUSPECT_NATIVE_ALLOW_NO_RT", "SUSPECT_NATIVE_AMD_FIXES")


def default_logs():
    roots = []
    local = os.environ.get("LOCALAPPDATA")
    if local:
        roots.append(Path(local) / "mars" / "logs")
    roots.append(REPO / "logs")
    logs = []
    for root in roots:
        if root.is_dir():
            logs += [p for p in root.glob("*.log") if p.is_file()]
    return sorted(logs, key=lambda p: p.stat().st_mtime, reverse=True)


def last_match(text, regex):
    found = None
    for m in regex.finditer(text):
        found = m
    return found


def static_status():
    """What the source tree says the emulated path does today."""
    out = []
    host = REPO / "crates/suspect-gpu/src/host.rs"
    card = REPO / "native/crates/suspect-pc/src/render/card.rs"
    for path, const, what in [
        (host, "pub(crate) const EMULATION_WIRED: bool =", "suspect-gpu emulated mesh wiring"),
        (card, "const MESH_EMU_WIRED: bool =", "native renderer emulated mesh wiring"),
    ]:
        if path.is_file():
            m = re.search(re.escape(const) + r"\s*(true|false)", path.read_text(errors="replace"))
            if m:
                out.append((what, "wired" if m.group(1) == "true" else "not wired (gates still refuse a card without mesh shaders)"))
    shader = REPO / "crates/suspect-shader/src/emit/mesh_emu.rs"
    if shader.is_file():
        out.append(("translator", "implemented (translate_mesh_emu, MARS_BARYCENTRICS, host_min_wave gate)"))
    return out


def main():
    ap = argparse.ArgumentParser(description="Polaris capability and emulated-mesh status checker")
    ap.add_argument("log", nargs="?", help="Mars log file (default: newest under %%LOCALAPPDATA%%\\mars\\logs)")
    args = ap.parse_args()

    if args.log:
        log = Path(args.log)
        if not log.is_file():
            print(f"log not found: {log}", file=sys.stderr)
            return 2
    else:
        logs = default_logs()
        log = logs[0] if logs else None

    print("== Polaris check ==")
    print(f"log: {log if log else '(none found)'}")
    text = log.read_text(errors="replace") if log else ""

    print("\n-- capabilities recorded in the log --")
    found = {}
    for key, regex, desc in LINES:
        m = last_match(text, regex)
        if m:
            found[key] = m
            print(f"  {desc}: {m.group(1) if m.groups() else m.group(0)}")
        else:
            print(f"  {desc}: (not in log)")

    print("\n-- counts --")
    counts = {}
    for key, regex in COUNTS:
        counts[key] = len(regex.findall(text))
        print(f"  {key}: {counts[key]}")

    print("\n-- wrapper / Polaris environment (this shell) --")
    env = sorted((k, v) for k, v in os.environ.items() if k.startswith(ENV_PREFIXES))
    if env:
        for k, v in env:
            print(f"  {k}={v}")
    else:
        print("  (none set)")

    print("\n-- emulated mesh mode status --")
    for what, state in static_status():
        print(f"  {what}: {state}")
    if "mesh_mode" in found:
        print(f"  host mode: {found['mesh_mode'].group(1)}")
    else:
        print("  host mode: (not logged)")

    print("\n-- RX 580 session assertions (MEASUREMENT_PLAN.md) --")
    checks = []
    if "wave_lanes" in found:
        lo, hi = int(found["wave_lanes"].group(1)), int(found["wave_lanes"].group(2))
        checks.append((f"wave lanes min=64 max=64 (got {lo}..{hi})", lo == 64 and hi == 64))
    else:
        checks.append(("wave lanes min=64 max=64 (not logged)", False))
    checks.append(("no 'wave lane count of 32' PSO refusals", counts["wave32_refused"] == 0))
    checks.append(("no startup shader-capability refusal", "unsupported" not in found and "shader_caps" not in found))
    if "mesh_mode" in found:
        checks.append((f"mesh mode Emulate (got {found['mesh_mode'].group(1)})", found["mesh_mode"].group(1) == "Emulate"))
    else:
        checks.append(("mesh mode Emulate (not logged)", False))
    checks.append(("mesh DispatchMesh records seen", counts["mesh_dispatch"] > 0))
    for label, ok in checks:
        print(f"  [{'PASS' if ok else 'FAIL'}] {label}")

    if not text:
        print("\n(no log read: capabilities and assertions are unmeasured here)")
        return 0
    return 0 if all(ok for _, ok in checks) else 1


if __name__ == "__main__":
    sys.exit(main())
