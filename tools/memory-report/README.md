# Memory report

Reads the game's own log and says where its memory went. With two logs it puts them beside each other.

```powershell
python -I tools\memory-report\memory_report.py <Mars>\home\logs\suspect-native-play-<...>-native.log <the other log>
```

- It counts only while the city is loaded.
- "Median" is the usual figure, "worst" the most there was (for what is left, and for the frames, the least).
- "Reserved" counts the card's part too, because Windows does. "Of that in the PC's memory" is the rest.
- The working set needs a build from 29 December 2026 on; older logs do not have it.

Tests: `python tools\memory-report\test_memory_report.py`.
