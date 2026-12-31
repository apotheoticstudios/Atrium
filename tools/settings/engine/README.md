# The engine of the Atrium settings saver

`AtriumSettings.dll` runs in the game with SKSE, Address Library and SkyUI. It reads the menus of mods that keep their
settings in the save, and sets what the user changed in every other save. **It is built and its logic is tested, but nobody
has started it in the game yet.**

It never presses a text that does something, such as "Install" or "Reset", never sets a value outside the limits, never writes
into a save file, and only reads while another mod restores settings.

- `src/core.h`: the two lists, what may be set, and what the user changed. No game needed.
- `src/session.h`: how a menu is read and set, step by step. It knows a menu only as a `Script`, so the tests have a made-up one.
- `src/main.cpp`: all that touches the game: when it is time, the scripts, the events of SkyUI and the two files.
- `tests/core.cpp` tests the first two. `tests/menus.txt` and `tests/wishes.txt` are used by the tests of `atrium-settings` too, so
  both sides know the same form.

GitHub builds the DLL and runs the tests. On a Mac, only the tests: `clang++ -std=c++23 tests/core.cpp -o core && ./core tests`.

## What it needs

`atrium-settings` looks for `AtriumSettings.dll` in its own folder, beside `atrium-settings.exe`. "Turn on" in Atrium puts it into a mod of its own. Without the DLL there is no page "In every save".

In the game it needs Skyrim 1.6.1170 or newer, SKSE, SkyUI, Address Library with the file for that version, and the Visual C++ Redistributable (x64) 14.38 or newer.
`atrium-settings list` names what is missing in `saves.lacks`, apart from SKSE, which Atrium itself knows (`settings/src/game.rs`).

Whoever gets the DLL also gets `LICENSE`, `EXCEPTIONS.md`, this file, its source, and the licence texts of the libraries in the table below.

## What happens in the game

1. After a save is loaded, it waits until SkyUI has the menus, and in a new game until the character is made. Mods show up one after the other, so it looks
   again and again in the first minutes.
2. It opens each menu with a wish the way SkyUI does, but without the journal, looks at each page, sets what differs, and looks at the page once more.
   A setting that changes others can bring them back, so each one gets a second turn, but never a third. Then a line says how many were set.
3. It reads all menus that it does not know, or whose mod has other files or more pages since, one after the other. The user can play meanwhile. If they open
   the journal, it stops at once and goes on later.
4. When the user changes something in a menu of the game, it notes how that was before. After the journal is closed, it reads this menu again and writes
   down what is different.

Everything that waits counts the time in which the game goes on, and gives up after 20 seconds for each answer. A script that does not answer is
left alone until the next save is loaded.

While it reads or sets a menu, `AtriumSettings.attempt.txt` beside its log has the name of it. If the game ends there, the file is still there at the
next start. After two times in a row at the same menu, it leaves this menu out (`off`) and writes `crashed` behind it. Once is not
enough, because something else can end the game at that moment. With "In every save" for this mod in Atrium, it tries again.

Lists hand their entries only to the journal, which is closed. So the one function of SKSE that takes them there (`UI.InvokeStringA`) gets a
table of its own, and we look at what passes. A question of a menu is answered there too: Yes while something is set, No otherwise.
Nothing is written into the save.

Menus of MCM Helper are left out, because their settings are in files that `atrium-settings` changes. So is a script that two menus share, and
the museum of Legacy of the Dragonborn, which has thousands of lines and no settings.

## The two lists

Both are in `Data\SKSE\Plugins`, in UTF-8, one line for each thing, with tabs between its parts. In a text, `\t`, `\n`, `\r`
and `\\` stand for a tab, two kinds of new line and `\`. A file with an odd line is not used at all.

| File                       | Written by                                               | What                                                                                         |
| -------------------------- | -------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| `AtriumSettings.menus.txt` | The game                                                 | All menus with their pages, headlines, options, values and limits, and what could not be set |
| `AtriumSettings.txt`       | The game, and `atrium-settings` while the game is closed | What the user wants in every save                                                            |

| Line of the first file                                     | What                                                                                                                                              |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `other`, name                                              | Another mod that restores settings. With one of them, nothing is set                                                                              |
| `menu`, script, plugin, title, stamp                       | The stamp is the size and time of its files, `/`, and the number of pages. It says whether the menu has to be read again                          |
| `page`, `group`                                            | The page and the headline of all that follow                                                                                                      |
| `toggle`, `key`, `text`, `shown`, name, value, help        | `shown` is a text that can be a button, so it is only set by a `turn`                                                                             |
| `color`, `list`, `slider`, name, value, help, normal value | A list has its entries after that, a slider its limits and its step                                                                               |
| `failed`, page, headline, name, reason                     | What could not be set in the last save. `silent`, without a place, is a menu that did not answer, and `crashed` one at which the game ended twice |

| Line of the second file                                                         | What                                                                                                                                                                 |
| ------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `set`, script, page, headline, name, kind, value, value before the first change | One wish                                                                                                                                                             |
| `set` with the kind `turn`                                                      | A text that shows its next value with each press. `atrium-settings` knows that from the script of the mod. It is pressed until the value is there, or one comes back |
| `off`, script, page, headline, name                                             | This one stays as each save has it. Without a place it is the whole menu, and `off` alone is everything                                                              |
| `take`                                                                          | All settings of the next save that is loaded become wishes. What was one before stays                                                                                |

An option is found by its menu, page, headline, name and kind, never by its number. Capital letters do not count, because the game has one text for all that only differ in them. If two have the same names, neither is set.

## Licence

Everything in this folder is under [GPL-3.0](LICENSE). Only this folder has the extra permissions: the two extra permissions in
[EXCEPTIONS.md](EXCEPTIONS.md) are those of CommonLibSSE-NG: they let a mod run together with the game. For our own code
"Modded Code" means Skyrim and SkyUI, and "Modding Libraries" means SKSE and Windows.

If the DLL is given to others, its source must be given too, and the licence texts of all that is named here.

No code of others is in our source.

| Built into the DLL, not copied into this repository                                                          | Version         | Licence                                                                      |
| ------------------------------------------------------------------------------------------------------------ | --------------- | ---------------------------------------------------------------------------- |
| [CommonLibSSE-NG](https://github.com/alandtse/CommonLibSSE-NG), the library for the game                     | 22.6.0          | GPL-3.0 or later with the same permissions, older parts MIT and BSD-2-Clause |
| [commonlib-shared](https://github.com/libxse/commonlib-shared)                                               | 2026.11.16      | GPL-3.0 or later                                                             |
| [spdlog](https://github.com/gabime/spdlog)                                                                   | 1.16.0          | MIT                                                                          |
| [DirectXMath](https://github.com/microsoft/DirectXMath), [DirectXTK](https://github.com/microsoft/DirectXTK) | 2024.02, 24.2.0 | MIT                                                                          |
| [rapidcsv](https://github.com/d99kris/rapidcsv)                                                              | 8.92            | BSD-3-Clause                                                                 |

How menus can be read without opening them, we learned from these projects. All three are GPL-3.0, and MCM Memory names no such
permissions, so none of their code is here: [MCM Replacer](https://github.com/IvarsLegacy/MCMReplacer), [MCM Memory](https://github.com/legendman89/MCMMemory)
and [SkyManager](https://github.com/CarbonNode/SkyManager).
