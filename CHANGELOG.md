# Changelog

## 0.3.8

Microsoft Defender and some other scanners took the mod manager of 0.3.6 and 0.3.7 for malware. It is not, and this version is a test of whether they still do.

- `cnf-mods.exe` and `avrt.dll` now say in their properties what they are, which version, and where the source is.
- **Report** only starts the `tar.exe` of Windows. Before, one lying next to the mod manager would have been started instead.

## 0.3.7

The mod manager updates itself, its report opens in Windows, and more mods work.

### Works now

- **[truekeys](https://github.com/FiveNine/truekeys) 0.7.1**. Its release has an `avrt.dll` for cnf, which has the same name as the loader. Drop it on the mod manager, it works as a mod as well. [cnf-truekeys](https://github.com/scarlettdoppler/cnf-truekeys) 1.1.0 works with this version too.
- **[cnf-weather](https://github.com/scarlettdoppler/cnf-weather)**, a fork of Dynamic Weather & Seasons for cnf: weather, seasons, snow and tire tracks.
- **[cnf-interiors](https://github.com/scarlettdoppler/cnf-interiors)**, a fork of VI Interiors for cnf: buildings you can enter. Not fully tested. The loader loads it before ViceHook does, which is too late for it.
- Reported by players: [ExtendedShops](https://github.com/iMex6K/ExtendedShops) 1.3.5, [Leonida Exchange](https://github.com/Geovannisz/leonida-exchange) 1.4.4 and [Superhuman](https://github.com/pbweb-studio/superhuman-mod) 1.0.0, all with VISE. Drop the `.zip` on the mod manager, for Leonida Exchange the `-manual.zip`. Also [JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls) 1.7.0-rc.3.
- Also reported: [Barber Unlocked](https://github.com/berkeflz-real/barber-unlocked), [BikeOutfitTrunk](https://github.com/Tainkan/BikeTrunkOutfits), [Extended Trunk Outfits](https://github.com/Vausito/extended-trunk-outfits), FairRaces, [Hair Control](https://github.com/Vausito/hair-control), [Mirror Styles](https://github.com/Vausito/mirror-styles), [Persistent Makeup](https://github.com/Vausito/persistent-makeup), [vicerpf mod loader](https://github.com/0x000NULL/vicerpf-modloader) and [x3GPS](https://github.com/Alexr03/x3GPS).

### Mod manager

- **Updates itself:** when it opens, it looks for a new release on GitHub, downloads it, checks it and starts again. "Check for updates" at the top right does it by hand. This version still has to be downloaded by hand.
- **Updates the loader** by itself if an older one is installed and cnf is closed.
- **truekeys in the loader's place:** if truekeys' `avrt.dll` is next to `cnf.exe`, Replace installs the loader and keeps truekeys as a mod.
- **Renamed to `cnf.exe`, it no longer takes itself for cnf.** Before, it installed everything next to itself, and Start cnf opened it again.
- **"Loaded" is only shown if the loader is installed.** Before, it stayed from the last start when another `avrt.dll` had taken its place.
- **The report's `.zip` opens in Windows.** Before, Windows showed it as empty, only programs like 7-Zip showed what is in it.
- **A folder that belongs to a VISE plugin** is added with it. Before, it was left out, and [Leonida Exchange](https://github.com/Geovannisz/leonida-exchange) had to be copied by hand.
- **Mods made for ViceHook** go to `bin\plugins` if VISE is installed, where VISE loads them. Before, they were put in `bin\mods` and did not load. Drop such a mod again to move it.

### All supported mods

**Drop the download**

- [cnf-weather](https://github.com/scarlettdoppler/cnf-weather/releases) 0.9.6-cnf.1
- FairRaces 0.4.1 \*
- [Homestead](https://git.gtahub.st/seven/homestead/releases) 0.6.1 \*
- [JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls/releases) 1.7.0-rc.2, 1.7.0-rc.3 \*
- [Kerosene](https://github.com/ACDevkit/Kerosene/releases) 0.15.6-alpha
- [VarIable Weather Everywhere](https://github.com/Adstar123/VarIable-Weather-Everywhere) 0.2.4 \*
- [ViceHook](https://github.com/0x000NULL/vicehook) with ViceMenu 0.39.0
- [vicerpf mod loader](https://github.com/0x000NULL/vicerpf-modloader/releases) 0.2.11 \*
- [WorldSmith Trainer](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI) 2026.12.30
- [x3GPS](https://github.com/Alexr03/x3GPS/releases) 0.3.3 \*

**Install VISE, then drop the download**

- [VISE](https://github.com/letilav0/VISE) 1.2.6
- [Barber Unlocked](https://github.com/berkeflz-real/barber-unlocked/releases) 1.0.0 \*
- [BikeOutfitTrunk](https://github.com/Tainkan/BikeTrunkOutfits) 0.2 \*
- [Extended Trunk Outfits](https://github.com/Vausito/extended-trunk-outfits/releases) 1.1.2 \*
- [ExtendedShops](https://github.com/iMex6K/ExtendedShops) 1.3.5 \*
- [Hair Control](https://github.com/Vausito/hair-control/releases) 1.0.0 \*
- [Leonida Exchange](https://github.com/Geovannisz/leonida-exchange/releases) 1.4.4 \*
- [Mirror Styles](https://github.com/Vausito/mirror-styles/releases) 1.0.3 \*
- [Parq](https://github.com/bagelshootingvertigo/vise-parq) 0.4.4-alpha
- [Persistent Makeup](https://github.com/Vausito/persistent-makeup/releases) 1.0.0 \*
- [Superhuman](https://github.com/pbweb-studio/superhuman-mod) 1.0.0 \*
- [VIronMan](https://github.com/ApolloVulpez/VIronMan) 0.3.2

**Use the mod's own installer**

- [Leonida Outfitters](https://github.com/SirReborn/leonida-outfitters) 2.4.1
- [Real Car Logos](https://github.com/robin00795/gta6-real-car-logos) 2.3
- [truekeys](https://github.com/FiveNine/truekeys) 0.7.1
- [Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami) 1.3 \*

**Not fully tested**

- [cnf-interiors](https://github.com/scarlettdoppler/cnf-interiors/releases) 0.7.1-cnf.2
- [ViceGarage](https://github.com/vicegarage/vicegarage) 0.6.1
- [ViceGarageBoats](https://github.com/vicegarage/ViceGarageBoats) 0.5.0
- [ViceGaragePics](https://github.com/vicegarage/ViceGaragePics) 0.4.1
- gta6_wheel 0.3.0

\* Reported by players. The [readme](https://github.com/scarlettdoppler/cnf-loader#supported-mods) says what to do for each.

## 0.3.6

Mods that add textures no longer end the game, and the mod manager adds more kinds of downloads and makes reports.

### Works now

- **[Leonida Outfitters](https://github.com/SirReborn/leonida-outfitters) 2.4.1**, with VISE. It has its own installer. The [readme](https://github.com/scarlettdoppler/cnf-loader#use-the-mods-own-installer) says what to choose in it.
- **[Parq](https://github.com/bagelshootingvertigo/vise-parq) 0.4.4-alpha**, with VISE. Drop its `.zip` on the mod manager.
- **[ViceGarageBoats](https://github.com/vicegarage/ViceGarageBoats) 0.5.0**, with VISE, starts together with ViceGarage and ViceGaragePics. Before, cnf ended with exit code 3. Buying garages and boats is not tested yet.
- Reported by players: [Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami), [Homestead](https://git.gtahub.st/seven/homestead) and [VarIable Weather Everywhere](https://github.com/Adstar123/VarIable-Weather-Everywhere).

The [readme](https://github.com/scarlettdoppler/cnf-loader#supported-mods) has the full list.

### Loader

- **Exit code 3 with VISE mods that add textures:** VISE gives the game a mod's texture from memory, where cnf only takes files and ended the game. The loader now takes these requests.
- ViceGarageBoats no longer switches itself off because cnf has changed functions it checks.

### Mod manager

- **Report:** puts the logs of cnf, the loader, VISE and the mods and a list of the installed mods into one `.zip` file and copies it, ready to paste into a chat. The Windows user name is taken out of the logs. Crash dumps are not included.
- If cnf stopped by itself, the reason is shown.
- **Downloads with several folders** (`mods`, `plugins`, `scripts`, `packages`) are added whole. Before, only one of the folders was.
- **VISE packages** (`bin\packages`) are in the list and can be switched off and removed.
- **VISE's own `ViceHook.dll`** is installed as well. Mods made for ViceHook need it to load through VISE, and some installers look for it. If VISE was installed with 0.3.5, press Repair next to VISE.
- Mods whose installer makes files from the game are no longer added in part. The manager says to start the installer.

### Update

1. Close cnf and start the new `cnf-mods.exe`.
2. Press Update, and Repair next to VISE if it is there.

`avrt.dll` is only needed for installing by hand.

### For mod authors

A mod can decide which other mods are loaded, for example after asking the player. It exports `cnf_loader_first`, described in the [readme](https://github.com/scarlettdoppler/cnf-loader#writing-mods). Nothing changes for other mods.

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
