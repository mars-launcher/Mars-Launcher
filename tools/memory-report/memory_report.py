"""Where the game's memory went, from the program's own log (`suspect-native-play-*-native.log`); with a second log, before and after beside each other.

    python -I memory_report.py <log> [<log with the change>] [--json out.json]

It counts from the first line on that has over 1000 MiB streamed in, which is when the city is there: menus and loading would only thin the figures.
"""
import json
import re
import statistics
import sys

MB = r"(\d+) M(?:i)?B"
# What is read off a line: the figure's name and how the log says it.
FIGURES = [
    ("Reserved by the game, the card's part included", re.compile(rf"this program has {MB}, the card's included")),
    ("On the graphics card", re.compile(rf"card memory: the card's own in use {MB}")),
    ("In RAM right now (working set)", re.compile(rf"of the PC's own memory it has {MB}")),
    ("RAM the card reads directly", re.compile(rf"the PC's shared with the card in use {MB}")),
    ("City data streamed in", re.compile(r"streamed memory: (\d+) of \d+ MiB in use")),
    ("Streaming memory held back for later", re.compile(r"streamed memory: .*?, (\d+) MiB more kept")),
    ("Textures no longer shown, on the card", re.compile(r"files: .*?; \d+ kept with (\d+) MiB")),
    ("The heap for both processors", re.compile(r"the heap for both processors has (\d+) MiB")),
    ("Card copies taken out of RAM by Rage Mode", re.compile(r"Rage Mode: (\d+) MB of what the card has a copy of")),
]
LEFT = [
    ("Windows can still give", re.compile(rf"Windows' memory with the page file: {MB} left")),
    ("RAM free in the PC", re.compile(rf"it has \d+ MB, and {MB} are free")),
]
FPS = re.compile(r"frames: ([\d.]+) fps, [\d.]+ ms a frame")
STREAMED = FIGURES[4][1]
OWN = "Of that in the PC's memory"


def read(lines):
    """The figures of one session: for each a list of MB in the order they came."""
    got = {name: [] for name, _ in FIGURES + LEFT}
    got[OWN], got["fps"] = [], []
    began, card, rage = False, None, False
    for line in lines:
        rage = rage or "Rage Mode is on:" in line
        streamed = STREAMED.search(line)
        began = began or bool(streamed and int(streamed[1]) > 1000)
        for name, says in FIGURES + LEFT:
            found = says.search(line)
            if not found:
                continue
            value = int(found[1])
            # (The card's figure and the program's come one after the other, for the same moment.)
            if name == FIGURES[1][0]:
                card = value
            if began:
                got[name].append(value)
                if name == FIGURES[0][0] and card is not None:
                    got[OWN].append(max(0, value - card))
        fps = FPS.search(line)
        if began and fps:
            got["fps"].append(float(fps[1]))
    return {"rage": rage, "figures": got}


def rows(session):
    """(name, usual, worst): the median and the most, or the least of what is left."""
    got = session["figures"]
    names = [FIGURES[0][0], OWN] + [name for name, _ in FIGURES[1:]]
    out = [(name, statistics.median(got[name]), max(got[name])) for name in names if got[name]]
    out += [(name, statistics.median(got[name]), min(got[name])) for name, _ in LEFT if got[name]]
    if got["fps"]:
        out.append(("Frames a second", statistics.median(got["fps"]), min(got["fps"])))
    return out


def table(sessions):
    said = [{name: rest for name, *rest in rows(session)} for session in sessions]
    names = list(dict.fromkeys(name for one in said for name in one))
    number = lambda x: "-" if x is None else f"{x:,.0f}" if x >= 200 else f"{x:.1f}".removesuffix(".0")
    heads = [f"{'Rage Mode' if s['rage'] else 'Usual'}, {what}" for s in sessions for what in ("median", "worst")]
    if len(sessions) == 2:
        heads.append("Change of the median")
    lines = [[name] + [number(x) for one in said for x in one.get(name, (None, None))] for name in names]
    if len(sessions) == 2:
        for line, name in zip(lines, names):
            a, b = (one.get(name, (None,))[0] for one in said)
            line.append("-" if a is None or b is None else f"{b - a:+,.0f}" + (f" ({(b - a) / a:+.0%})" if a else ""))
    all_ = [["MB, but for the frames"] + heads] + lines
    wide = [max(len(line[i]) for line in all_) for i in range(len(all_[0]))]
    show = lambda line: "| " + " | ".join(cell.ljust(w) if i == 0 else cell.rjust(w) for i, (cell, w) in enumerate(zip(line, wide))) + " |"
    rule = "|" + "|".join("-" * (w + 1) + ("-" if i == 0 else ":") for i, w in enumerate(wide)) + "|"
    return "\n".join([show(all_[0]), rule] + [show(line) for line in lines])


def main(args):
    out = None
    if "--json" in args:
        at = args.index("--json")
        out, args = args[at + 1], args[:at] + args[at + 2:]
    if not 1 <= len(args) <= 2:
        sys.exit(__doc__)
    sessions = []
    for path in args:
        with open(path, encoding="utf-8", errors="replace") as log:
            sessions.append(read(log))
    for path, session in zip(args, sessions):
        if not session["figures"][FIGURES[4][0]]:
            sys.exit(f"{path}: the city was never there in this session, so there is nothing to compare")
    print(table(sessions))
    if out:
        with open(out, "w", encoding="utf-8") as file:
            json.dump([{"rage": s["rage"], "rows": rows(s)} for s in sessions], file, indent=1)


if __name__ == "__main__":
    main(sys.argv[1:])
