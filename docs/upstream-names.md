# Names from before that are still in Mars

Mars is made from Suspect Native 3.0.1, which is based on Darner. What a player sees says Mars. These older names stay, each for a reason:

| Name | Where | Why it stays |
| --- | --- | --- |
| `SUSPECT_NATIVE_*` | variables | Scripts and launch options use them. `MARS_*` says the same (`crates/suspect-core/src/names.rs`). |
| `suspect-native.exe` | the game's program in `native` | AMD's driver keeps finished shaders by file name: under another name all are compiled again. Task Manager shows Mars. |
| `HUSTLER2`, `larp dstorage` | first bytes of the shader pack and of a kept file | Files players have stay readable. |
| `suspect` as a value | `settings.ini`, `controls.ini` (`profile = suspect`) | It is in the files players have. The menu shows Mars. |
| `suspect-settings`, `suspect-keybinds` | files players sent each other | Read, no longer written (now `mars-settings`, `mars-keybinds`). |
| `darner.exe` | the host's name for mods | Mods written for Darner ask for it. |
| `suspect 0.1`, `suspect_nvngx.dll`, `suspect_nr_*` | NVIDIA's libraries | Not changed: no NVIDIA card was there to try it with. |
| `larpLook*`, `larp_look.*` | the game's interface script, in memory alone | Made up at run time; nobody meets them. |
| `.suspect-root` | the source tree | Tools look for it. |
| `suspect-pc` and the other crates, types, comments, `HUSTLER_TEST_*` | the code | Changes made upstream can still be brought over and compared. |
| Suspect Native, Darner | notices, credits, "About" | The licence asks for it. |

To count them again: `git grep -icE "suspect|darner|hustler|larp"`, and for texts at run time `git grep -nE '"[^"]*(suspect|darner|hustler|larp)' -- '*.rs'`.
