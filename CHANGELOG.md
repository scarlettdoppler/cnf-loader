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

**Mod manager**
- Installs and updates the loader.
- Adds mods by drag and drop: `.zip`, folders, `.dll`, `.asi` and `.luau`. Updating a mod keeps its `.ini` settings.
- Switches mods on and off, and removes them to the recycle bin.
- Shows whether each mod loaded, or why it did not, and opens its settings and log.

**VISE**
- VISE is supported next to `cnf.exe`. The manager installs its Windows bundle from the `.zip`.
- Plugins and scripts made for VISE are put in its `plugins` and `scripts` folders.
- An `xinput1_4.dll` in `mods` gets cnf's controller calls.

**Compatibility**
- Mods find the game in cnf as they do in larp and VODKA.
- Mods that check memory often no longer slow the game down. With ViceHook it went from about 8 to 39-46 frames per second.
- `.asi` plugins next to `ViceHook.dll` are left to ViceHook, which loads them itself.
- `mods.log` has a line for when the game was found.

### Tested in cnf `ee424ca0e9`

| Mod | |
| --- | --- |
| ViceHook 0.39.0 with ViceMenu | works |
| VISE 1.2.6 with its menu and scripts | works. The game froze once after changing the character's model |
| gta6_wheel 0.3.0 | loads and finds the game, not tested with a wheel |
| cnf-truekeys 1.1.0 | loads |

Not every function of these mods is tested. VISE and ViceHook can conflict, use one of them at a time.

## 0.1.0

First release. `avrt.dll` next to `cnf.exe` loads every `.dll` and `.asi` file from the `mods` folder and writes `mods.log`.
