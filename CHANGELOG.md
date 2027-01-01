# Changelog

## 0.3.5

The mod manager installs [VISE](https://github.com/letilav0/VISE).

- **Install button for VISE:** downloads the latest version from VISE's releases on GitHub, checks it against the release's SHA-256 list and puts it next to `cnf.exe`. In the game, Insert opens its menu. The button is there as long as VISE is not installed.
- **Mods made for VISE:** dropped before VISE is installed, they are added as soon as it is.
- VISE Manager and VISE for other launchers are recognized, and the manager says how to get the right one. VISE for Kelvaroq was added before but did not start.
- VISE files put into `bin\mods` by hand are switched off when VISE is installed, so it is not loaded twice.

The loader itself is unchanged since 0.3.4.

### Update

1. Close cnf and start the new `cnf-mods.exe`. If it does not find cnf, press Change and choose `cnf.exe`.
2. Press Update.

`avrt.dll` is only needed for installing by hand.

## 0.3.4

The official versions of more mods work in cnf. These are all changes since 0.3.2, including those of the pre-release 0.3.3.

### Works now

- **[VISE](https://github.com/letilav0/VISE) 1.2.6:** phone apps, HUD and the other functions it turned off in cnf. Saving no longer closes the game with mods that keep data in saves.
- **[JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls) 1.7.0-rc.2:** the official version, with mouse and keyboard. On the start screen press Space. Enter can be added in its F2 menu, under Menu select. Use this version, 1.6.0 can crash at the start.
- **[WorldSmith Trainer](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI) 2026.12.30:** its menu (F8) can be used with the keyboard.

[Real Car Logos](https://github.com/robin00795/gta6-real-car-logos) 2.3 and [ViceHook](https://github.com/0x000NULL/vicehook) 0.39.0 with ViceMenu worked before.

### Not tested

- **[ViceGarage](https://github.com/vicegarage/vicegarage):** the two errors in VISE that stopped it in cnf are gone, the mod itself is not tested.
- **[Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami):** uses the same loader as Real Car Logos.

### Changes

- A mod that calls a console function cnf does not have gets "not available" back. Before, cnf closed the game. `mods.log` lists each such call.
- Mods that compare the beginning of the game's lock function find it unchanged.
- Mods that read the keyboard with a hook get the keys while the game's window is in front.
- Manager: a zip with the same mod in several forms adds it once. Install scripts for other launchers and readmes are left out.

### Update

1. Close cnf and start the new `cnf-mods.exe`. If it does not find cnf, press Change and choose `cnf.exe`.
2. Press Update.

`avrt.dll` is only needed for installing by hand.

## 0.3.3

Pre-release. Its changes are listed under 0.3.4.

## 0.3.2

Mods with cnf support of their own work with the loader, for example [CFinley's test build of JF PC Native Controls](https://git.gtahub.st/CFinley/jf-pc-native-controls/releases/tag/v1.6.0-merged.2). The official 1.6.0 does not work in cnf. In 0.3.1 the loader told them of the game before they had found it themselves, and they left out a part of what cnf needs: cnf closed when a controller was connected.

Includes the changes of 0.3.1, which was a pre-release: mods that replace textures or models work, such as [Real Car Logos](https://github.com/robin00795/gta6-real-car-logos). With 0.3.0 the game could crash while loading with it. [Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami) uses the same loader and is not tested yet.

### Update

1. Close cnf and start the new `cnf-mods.exe`. If it does not find cnf, press Change and choose `cnf.exe`.
2. Press Update.

`avrt.dll` is only needed for installing by hand.

## 0.3.1

Fixes mods that replace textures or models, for example [Real Car Logos](https://github.com/robin00795/gta6-real-car-logos) and [Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami). In 0.3.0 they loaded, but their textures and models did not reach the game.

### Changes

- Mods that change what the game reads through DirectStorage work.
- The same goes for every other DLL function a mod replaces: cnf now gets the mod's.
- The manager says so when a mod comes with its own installer.

### Update

1. Close cnf and start the new `cnf-mods.exe`. If it does not find cnf, press Change and choose `cnf.exe`.
2. Press Update.

`avrt.dll` is only needed for installing by hand.

### Real Car Logos and Welcome to Miami

1. Unpack the mod anywhere except the `mods` folder and run its `Install.bat`. Give it the game folder, then `bin\mods` in cnf's folder.
2. Start cnf. If the old textures still show, empty the texture cache in the System tab of cnf's settings and start cnf again.

Both use the same loader. It was tested in cnf `ee424ca0e9`, the mods with their own files were not. If one does not work, `bin\mods.log` and `bin\mods\carswap\carswap.log` show why.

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
