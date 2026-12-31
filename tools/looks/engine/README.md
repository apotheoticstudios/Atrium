# The engine of Atrium looks

`AtriumLooks.dll` runs in the game (Skyrim 1.6.1170 and newer) with SKSE, Address Library, RaceMenu and the Visual C++
runtime 14.38 or newer. It reads `AtriumLooks.txt`, the list that `atrium-looks write` makes, and gives each adult NPC in
it a shape, a skin and paints.

- `src/core.h`: reads the list, says who may get something, and chooses. No game needed, tested by `tests/core.cpp`.
- `src/main.cpp`: what is done in the game.
- `src/racemenu.h`: what we use of RaceMenu.

In a save are only the shapes and the places for paints, both kept by RaceMenu. It drops our shapes at the next loading if
this file is gone. It never drops places, and each one is drawn, also an empty one. So we write into the save who has
places from us, and take them away from whoever has no paint any more: turn the paints off, load the save, and save again
before you remove this file.

GitHub builds and tests it. What it does and does not do is in its log, `AtriumLooks.log`, beside the
one of SKSE.

## Licence

Everything in this folder is under [GPL-3.0](LICENSE). Only this folder has the extra permissions: the two extra permissions in
[EXCEPTIONS.md](EXCEPTIONS.md) are those of CommonLibSSE-NG: they let a mod run together with the game. For our own code
"Modded Code" means Skyrim and RaceMenu, and "Modding Libraries" means SKSE and Windows. They do not count for what
comes from OSkin NG, whose authors give no such permission.

If the DLL is given to others, its source must be given too, and the licence texts of all that is named here: `LICENSE`,
`EXCEPTIONS.md`, this file and the folder `licenses`.

| In our source | Version | Licence | What |
|---|---|---|---|
| [OSkin NG](https://github.com/Aietos/OSkin-NG) | 1.3.0 | GPL-3.0 | How textures are changed: `dress`, `shown` and `loaded` in `main.cpp` follow it, changed by us since 2026-12-30 |
| [Papyrus Extender](https://github.com/powerof3/PapyrusExtenderSSE) | 6.4.3, commit `160d627` | [MIT](licenses/PapyrusExtender-MIT.txt), GPL-3.0 since 2026-08-25 | OSkin NG has the first form of `dress` from there |

| Built into the DLL, not copied into this repository | Version | Licence |
|---|---|---|
| [CommonLibSSE-NG](https://github.com/alandtse/CommonLibSSE-NG), the library for the game | 22.6.0 | GPL-3.0 or later with the same permissions, older parts [MIT](licenses/CommonLibSSE-MIT.txt) and [BSD-2-Clause](licenses/hde64-BSD.txt) |
| [commonlib-shared](https://github.com/libxse/commonlib-shared) | 2026.11.16 | GPL-3.0 or later |
| [spdlog](https://github.com/gabime/spdlog) | 1.16.0 | [MIT](licenses/spdlog-MIT.txt) |
| [DirectXMath](https://github.com/microsoft/DirectXMath), [DirectXTK](https://github.com/microsoft/DirectXTK) | 2024.02, 24.2.0 | [MIT](licenses/DirectXMath-MIT.txt), [MIT](licenses/DirectXTK-MIT.txt) |
| [rapidcsv](https://github.com/d99kris/rapidcsv) | 8.92 | [BSD-3-Clause](licenses/rapidcsv-BSD.txt) |

The list of functions in `racemenu.h` is written by us, in the order that RaceMenu gives them.
