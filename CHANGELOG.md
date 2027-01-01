# Changelog

## 0.3.0

Mod loader and mod manager for cnf. Mods made for larp and VODKA can be used in cnf, with a program to install and manage them.

![The mod manager](https://raw.githubusercontent.com/scarlettdoppler/cnf-loader/main/docs/manager.png)

### Install

1. Download `cnf-mods.exe` and start it. It can be anywhere. Next to cnf's `launch.cmd` it finds cnf by itself, elsewhere press Change and choose `cnf.exe`.
2. Press Install, or Update if an older loader is there.
3. Drop mods on the window and start cnf.

`avrt.dll` is the loader on its own, for installing it by hand.

### New since 0.1.0

**Mod manager** (0.3.0)
- Installs and updates the loader.
- Adds mods by drag and drop: `.zip`, folders, `.dll`, `.asi` and `.luau`. Updating a mod keeps its `.ini` settings.
- Switches mods on and off, and removes them to the recycle bin.
- Shows whether each mod loaded, or why it did not, and opens its settings and log.

**VISE** (0.3.0)
- VISE is supported next to `cnf.exe`. The manager installs its Windows bundle from the `.zip`.
- Plugins and scripts made for VISE are put in its `plugins` and `scripts` folders.
- An `xinput1_4.dll` in `mods` gets cnf's controller calls.

**Compatibility** (0.2.0)
- Mods find the game in cnf as they do in larp and VODKA.
- Mods that check memory often no longer slow the game down. With ViceHook it went from about 8 to 39-46 frames per second.
- `.asi` plugins next to `ViceHook.dll` are left to ViceHook, which loads them itself.
- `mods.log` has a line for when the game was found.

### Tested in cnf `ee424ca0e9`

| Mod | |
| --- | --- |
| ViceHook 0.39.0 with ViceMenu | works |
| VISE, core 0.7.1 | starts, finds the game and loads its plugins. Its menu and scripts are not tested |
| gta6_wheel 0.3.0 | finds the game and installs its hooks, not tested with a wheel |
| cnf-truekeys 1.1.0 | starts |

## 0.2.0

- Mods made for larp and VODKA find the game in cnf. It is shown to them as a loaded DLL named `larp-image-<hash>.dll`.
- Mods that check memory often no longer slow the game down. ViceHook went from about 8 to 39-46 frames per second in cnf `ee424ca0e9`.
- `.asi` files next to `ViceHook.dll` are left to ViceHook, which loads them itself.
- `mods.log` has a line for when the game was found.

Seen working: ViceHook 0.39.0 with ViceMenu. gta6_wheel 0.3.0 finds the game and installs its hooks, not tested with a wheel.

To update, replace `avrt.dll` in cnf's `bin` folder.

## 0.1.0

First release. `avrt.dll` next to `cnf.exe` loads every `.dll` and `.asi` file from the `mods` folder and writes `mods.log`.
