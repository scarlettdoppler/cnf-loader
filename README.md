# cnf-loader

Mod loader and mod manager for cnf 2. Mods made for larp, VODKA, ViceHook, VISE and more can be used with it.

![The mod manager](https://i.imgur.com/375g74B.png)

## Install

1. Download `cnf-mods.exe` from the [releases](https://github.com/scarlettdoppler/cnf-loader/releases/latest) and start it.
2. Press Change and choose `cnf.exe` in cnf's `bin` folder.
3. Press Install.

## Add a mod

1. Close cnf.
2. Drop the mod on the window as it was downloaded. Zips do not have to be unpacked.
3. Press Start cnf.

The switch next to a mod turns it off, Del removes it. To update a mod, drop the new version. Its settings are kept.

## Supported mods

Tested in cnf `ee424ca0e9`. Other mods made for larp, VODKA, ViceHook or VISE most likely work as well.

### Drop the download

| Mod | Version | |
| --- | --- | --- |
| [cnf-weather](https://github.com/scarlettdoppler/cnf-weather/releases) | 0.9.6-cnf.1 | Weather, seasons and snow. Needs VISE or ViceHook. F12 opens the menu, snow is off at first |
| FairRaces | 0.4.1 \* | |
| [Homestead](https://git.gtahub.st/seven/homestead/releases) | 0.6.1 \* | Drop `Homestead-0.6.1.zip`, not the `-pengvin` one and not the zip of its separate installer |
| [JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls/releases) | 1.7.0-rc.2, 1.7.0-rc.3 \* | 1.6.0 can crash at the start. Press Space on the start screen |
| [Kerosene](https://github.com/ACDevkit/Kerosene/releases) | 0.15.6-alpha | Drop the `larp.zip`, which has ViceHook in it, and turn VISE off. F7 opens the menu |
| [VarIable Weather Everywhere](https://github.com/Adstar123/VarIable-Weather-Everywhere) | 0.2.4 \* | |
| [ViceHook](https://github.com/0x000NULL/vicehook) with ViceMenu | 0.39.0 | Turn VISE off |
| [vicerpf mod loader](https://github.com/0x000NULL/vicerpf-modloader/releases) | 0.2.11 \* | Drop `vicerpf_mods.dll` |
| [WorldSmith Trainer](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI) | 2026.12.30 | Its `Install.cmd` is not needed. F8 opens the menu |
| [x3GPS](https://github.com/Alexr03/x3GPS/releases) | 0.3.3 \* | |

### Install VISE, then drop the download

Press Install next to VISE in the mod manager. Insert opens VISE's menu.

| Mod | Version | |
| --- | --- | --- |
| [VISE](https://github.com/letilav0/VISE) | 1.2.6 | |
| [Barber Unlocked](https://github.com/berkeflz-real/barber-unlocked/releases) | 1.0.0 \* | |
| [BikeOutfitTrunk](https://github.com/Tainkan/BikeTrunkOutfits) | 0.2 \* | |
| [Extended Trunk Outfits](https://github.com/Vausito/extended-trunk-outfits/releases) | 1.1.2 \* | |
| [ExtendedShops](https://github.com/iMex6K/ExtendedShops) | 1.3.5 \* | With Leonida Outfitters its NPC clothing is off |
| [Hair Control](https://github.com/Vausito/hair-control/releases) | 1.0.0 \* | |
| [Leonida Exchange](https://github.com/Geovannisz/leonida-exchange/releases) | 1.4.4 \* | Drop the `-manual.zip` |
| [Mirror Styles](https://github.com/Vausito/mirror-styles/releases) | 1.0.3 \* | |
| [Parq](https://github.com/bagelshootingvertigo/vise-parq) | 0.4.4-alpha | With ViceGarage its phone messages are off |
| [Persistent Makeup](https://github.com/Vausito/persistent-makeup/releases) | 1.0.0 \* | |
| [Superhuman](https://github.com/pbweb-studio/superhuman-mod) | 1.0.0 \* | |
| [VIronMan](https://github.com/ApolloVulpez/VIronMan) | 0.3.2 | |

### Use the mod's own installer

Unpack the download to a new folder, close cnf and start the installer in it.

| Mod | Version | |
| --- | --- | --- |
| [FasterMP](https://fastermp.app/download) | build 219 | Multiplayer. Choose `bin\cnf.exe` and the game's file, install it, then start cnf. F8 opens the list of servers |
| [Leonida Outfitters](https://github.com/SirReborn/leonida-outfitters) | 2.4.1 | Install VISE first. Choose `bin\cnf.exe`. Takes 10 to 20 minutes |
| [Real Car Logos](https://github.com/robin00795/gta6-real-car-logos) | 2.3 | Choose the game's folder, then `bin\mods` |
| [truekeys](https://github.com/FiveNine/truekeys) | 0.7.1 | Install it in the game's folder, then drop its `avrt.dll` on the mod manager, or [cnf-truekeys](https://github.com/scarlettdoppler/cnf-truekeys) instead. For the mouse in cnf's menu set `overlay_key = F11` in `truekeys.ini` |
| [Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami) | 1.3 \* | |

What an installer asks for is one of these:

| Asks for | Choose |
| --- | --- |
| the launcher, or the program that runs the game | `bin\cnf.exe` |
| the mods folder | `bin\mods`, not a `mods` folder next to `bin` |
| the game's folder | the folder with `game_scarlett_master.exe` |

### Not fully tested

These load and the game runs with them. Their functions have not been tried yet.

| Mod | Version | |
| --- | --- | --- |
| [cnf-interiors](https://github.com/scarlettdoppler/cnf-interiors/releases) | 0.7.1-cnf.2 | Buildings you can enter. Needs VISE or ViceHook. Three buildings tried, cnf crashed in two of six runs |
| [ViceGarage](https://github.com/vicegarage/vicegarage) | 0.6.1 | Needs VISE |
| [ViceGarageBoats](https://github.com/vicegarage/ViceGarageBoats) | 0.5.0 | Needs VISE |
| [ViceGaragePics](https://github.com/vicegarage/ViceGaragePics) | 0.4.1 | Needs VISE |
| gta6_wheel | 0.3.0 | |

### Not working

| Mod | Version | |
| --- | --- | --- |
| [NativeFirstPerson](https://github.com/0xAuro/NativeFirstPerson) | 0.7.1 \* | Ends the game with exit code 3 |
| [Valoria Weather](https://github.com/Biscuitfr/Valoria-Weather) | 0.4.4 | Loads, but stays off. Use cnf-weather |

\* Reported by players.

## Problems

- **A mod does not load:** the reason is shown next to it.
- **The game crashes or does not start:** turn all mods off, then on again one by one. Report puts all logs into one `.zip` file to send.
- **Mods get in each other's way:** use VISE or ViceHook, not both, and only one keyboard and mouse mod. The `ViceHook.dll` next to `cnf.exe` is part of VISE and stays there.
- **"Another avrt.dll is in its place":** a file of another mod has replaced the loader. Press Replace.
- **Start cnf opens the mod manager again:** it was renamed to `cnf.exe`. Name it `cnf-mods.exe`.
- **Textures or models of a mod do not show:** empty the texture cache in the System tab of cnf's settings.

## Updates

The mod manager looks for a new version when it opens and installs it. "Check for updates" at the top right does the same. The loader is updated with it as soon as cnf is closed.

## Without the mod manager

Put `avrt.dll` from the [releases](https://github.com/scarlettdoppler/cnf-loader/releases/latest) next to `cnf.exe`, and mods in a `mods` folder there. If a download has a `bin` folder, merge it with cnf's.

```
bin\
  cnf.exe
  avrt.dll
  mods\
    example.dll
```

`bin\mods.log` lists each mod and whether it loaded. To turn a mod off, rename it to `example.dll.disabled`.

## Uninstall

Delete `avrt.dll` from cnf's `bin` folder. The one in `C:\Windows\System32` is never changed.

## About

- Mods are only loaded into `cnf.exe`. No files of cnf or the game are modified.
- The loader has no network access. The mod manager connects to GitHub to look for updates and to download VISE.
- [How it works, writing mods, building](docs/development.md)
- Releases are built by [GitHub Actions](.github/workflows/release.yml) from the source in this repository. To check a file: `gh attestation verify cnf-mods.exe -R scarlettdoppler/cnf-loader`

<!-- portwatch-verify-zwbeqaiznjaa -->
