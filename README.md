# cnf-loader

Mod loader and mod manager for cnf, a compatibility layer for Xbox Series on Windows. Mods made for larp and VODKA can be used in it.

![The mod manager](docs/manager.png)

## Install

1. Download `cnf-mods.exe` from the [releases](https://github.com/scarlettdoppler/cnf-loader/releases) and start it.
2. Press Change and choose `cnf.exe`. Next to cnf's `launch.cmd` the program finds it by itself.
3. Press Install.

## Add mods

Close cnf and drop the mod on the window, as it was downloaded: a `.zip`, a folder or a single file. Each part is put where it is loaded from:

| In the download | Goes to |
| --- | --- |
| `.dll` and `.asi` | `bin\mods` |
| `.asi` made for VISE, or for ViceHook if VISE is installed | `bin\plugins` |
| `.luau` | `bin\scripts` |
| a folder with a `vise.mod.json` | `bin\packages` |
| folders named `mods`, `plugins`, `scripts` or `packages` | the folder of that name in `bin` |

- **Update:** drop the new version. Settings in `.ini` files are kept, and a mod that is switched off stays off.
- **Switch off or remove:** with the switch next to the mod, or Del. Del moves the mod to the recycle bin. Models and textures it added to `bin\mods` stay.
- **Mod does not load:** the reason is shown next to it. Report puts all logs into one `.zip` file to send to the mod's author.

### Updates

The mod manager looks for a new release on GitHub when it opens, checks the download against the release's SHA-256 list, replaces itself and starts again. If an older loader is installed, it is updated as soon as cnf is closed. "Check for updates" at the top right does the same by hand.

### Mods for VISE

Some mods are made for [VISE](https://github.com/letilav0/VISE). Press Install next to VISE for these. The manager downloads it from its GitHub releases and puts it next to `cnf.exe`. If a mod for VISE is dropped first, it is added as soon as VISE is installed.

### Mods with their own installer

Some mods make files from the game while they are installed. The manager does not add these and says so. Unpack the whole download to a new folder, close cnf and start the mod's installer. What it asks for is one of these:

| Asks for | Choose |
| --- | --- |
| the program that runs the game, or "another program" | `bin\cnf.exe` |
| the mods folder | `bin\mods` |
| the game's folder | the folder with `game_scarlett_master.exe` |

If the mod needs VISE, install VISE first. Update and remove such a mod with its own installer.

### By hand

1. Download `avrt.dll` from the [releases](https://github.com/scarlettdoppler/cnf-loader/releases) and put it in cnf's `bin` folder, next to `cnf.exe`. This adds a file, it does not replace one.
2. Create a `mods` folder there and put mods in it. If a download has a `bin` folder, merge it with cnf's.

```
bin\
  cnf.exe
  avrt.dll
  mods\
    example.dll
```

`bin\mods.log` lists each mod and whether it loaded. To switch a mod off, rename it to `example.dll.disabled`.

### Uninstall

Delete `avrt.dll` from the `bin` folder. cnf then uses the original in `C:\Windows\System32` again, which is never changed.

## Mods

Tested in cnf `ee424ca0e9`. Other mods made for larp, VODKA, ViceHook or VISE can work as well.

### Working

| Mod | Version | Needs | Notes |
| --- | --- | --- | --- |
| [VISE](https://github.com/letilav0/VISE) | 1.2.6 | | With its menu and scripts. Insert opens the menu. The game froze once after changing the character's model |
| [ViceHook](https://github.com/0x000NULL/vicehook) with ViceMenu | 0.39.0 | | |
| [JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls) | 1.7.0-rc.2 | | Space on the start screen. Enter can be added in its F2 menu under Menu select. 1.6.0 can crash at the start |
| [WorldSmith Trainer](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI) | 2026.12.30 | | |
| [Real Car Logos](https://github.com/robin00795/gta6-real-car-logos) | 2.3 | | Has its own installer |
| [Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami) | 1.3 | | Reported by a player. Has its own installer |
| [Leonida Outfitters](https://github.com/SirReborn/leonida-outfitters) | 2.4.1 | VISE or ViceHook | Has its own installer, which takes 10 to 20 minutes. Tested with VISE |
| [Parq](https://github.com/bagelshootingvertigo/vise-parq) | 0.4.4-alpha | VISE | With ViceGarage its phone messages are off, both change the same function |
| [VIronMan](https://github.com/ApolloVulpez/VIronMan) | 0.3.2 | VISE | |
| [Homestead](https://git.gtahub.st/seven/homestead) | 0.6.1 | | Reported by several players. Drop its `.zip`, not the `-pengvin` one. In its installer, press Add a game and choose the `mods` folder inside `bin` |
| [VarIable Weather Everywhere](https://github.com/Adstar123/VarIable-Weather-Everywhere) | 0.2.4 | | Reported by a player |
| [ExtendedShops](https://github.com/iMex6K/ExtendedShops) | 1.3.5 | VISE | Reported by a player. With Leonida Outfitters its NPC clothing is off |
| [Superhuman](https://github.com/pbweb-studio/superhuman-mod) | 1.0.0 | VISE | Reported by a player |
| [truekeys](https://github.com/FiveNine/truekeys) | 0.7.1 | | Install it in the game's folder, then drop the `avrt.dll` of its release on the mod manager, or use [cnf-truekeys](https://github.com/scarlettdoppler/cnf-truekeys) 1.1.0. Tested with the keyboard, not with the mouse |

### Loading, not fully tested

These load and the game runs with them. Their functions have not been tried yet.

| Mod | Version | Needs | Notes |
| --- | --- | --- | --- |
| [Kerosene](https://github.com/ACDevkit/Kerosene) | 0.15.6-alpha | | The `larp.zip`, which has ViceHook in it. In cnf its menu key is F7, or RB and D-pad left. Tried together with VISE, some of its functions are off then |
| [ViceGarage](https://github.com/vicegarage/vicegarage) | 0.6.1 | VISE | |
| [ViceGaragePics](https://github.com/vicegarage/ViceGaragePics) | 0.4.1 | VISE | |
| [ViceGarageBoats](https://github.com/vicegarage/ViceGarageBoats) | 0.5.0 | VISE | |
| gta6_wheel | 0.3.0 | | Not tested with a wheel |

### Not working

| Mod | Version | Reason |
| --- | --- | --- |
| [Valoria Weather](https://github.com/Biscuitfr/Valoria-Weather) | 0.4.4 | Loads, but stays off. cnf uses the same weather functions, and the mod draws its snow through a graphics device that cnf does not create |

VISE and ViceHook can conflict, use one of them at a time. VISE has a `ViceHook.dll` of its own next to `cnf.exe`, which belongs there.

Mods that replace textures or models can need an empty texture cache, in the System tab of cnf's settings.

## How it works

`cnf.exe` imports `avrt.dll`, a Windows audio library, by name. Windows searches the program's folder before the system folder, so it loads this file instead, which loads every `.dll` and `.asi` file from the `mods` folder.

- [`src/system.rs`](src/system.rs) exports the 20 functions of the Windows `avrt.dll` and forwards each call to it.
- [`src/lib.rs`](src/lib.rs) loads the mods in alphabetical order with `LoadLibraryW`, before `cnf.exe` runs, and writes `mods.log`.
- [`src/first.rs`](src/first.rs) lets one mod decide which of the others are loaded.
- [`src/game.rs`](src/game.rs) gives cnf the functions of other DLLs that mods have replaced, and waits until cnf has mapped the game and its entry point is reached.
- [`src/view.rs`](src/view.rs) then shows the game to the mods as a loaded DLL named `larp-image-<hash>.dll`, as it is in larp and VODKA. This is done in the import tables of the mods, cnf itself is not affected.
- [`src/gaps.rs`](src/gaps.rs) answers for the functions of the console's interfaces that cnf does not have. Called by a mod they return "not available", where cnf would end the game. cnf's own file is not changed, and the game itself still gets cnf's message. `mods.log` lists each such call.
- [`src/lock.rs`](src/lock.rs) moves the jump cnf puts on the game's lock function behind the bytes that VISE, ViceHook and JF PC Native Controls compare. Only done when one of them is loaded.
- [`src/moved.rs`](src/moved.rs) does the same for three functions cnf has changed inside, which ViceGarage and ViceGarageBoats compare. Only done when VISE is loaded.
- [`src/storage.rs`](src/storage.rs) takes requests to read from memory on a DirectStorage queue for files, where cnf would end the game. VISE makes them for textures of mods.
- [`src/keys.rs`](src/keys.rs) calls the keyboard hooks of mods for each key cnf reads. Windows does not while cnf's window is in front, because cnf reads the raw keyboard.
- [`src/memory.rs`](src/memory.rs) speeds up `VirtualQuery` for mods. cnf keeps the game's memory in blocks of up to 1 GB, where a single call takes several milliseconds.

[`manager`](manager) is a separate program. It contains the loader, works with the files in cnf's folder.

Mods are only loaded into `cnf.exe`. No files of cnf or the game are modified. `bin\cnf-loader` holds a link to the game's executable under the name of the DLL, or a copy if the game is on another drive. The loader has no network access and no dependencies besides the Rust standard library. The manager connects to GitHub to look for updates and to download VISE. It uses the `windows` crate.

## Writing mods

A mod finds the game as it does in larp, with any of these:

- `EnumProcessModules`, `GetModuleHandle`, `GetModuleFileName`, `GetModuleBaseName`, `GetModuleInformation`, `Module32Next`
- `VirtualQuery`, which reports the game's memory as `MEM_IMAGE`
- `LdrRegisterDllNotification`

The game appears when its entry point is reached, before any of its code runs. Going through the module list of the process by hand does not find it.

A mod can decide which others are loaded, for example after asking the player. It exports this function, is loaded first, and the others wait until it calls `load`:

```c
int cnf_loader_first(void (*load)(int (*allows)(const wchar_t *path)));
```

Returning 0 loads the others at once. `allows` gets the path of each mod and of `vise_core.dll`, 0 leaves it out. `load(NULL)` loads all. It has to be called before cnf maps the game.

Measured on cnf `ee424ca0e9`:

- The game is mapped at `0x140000000` as private memory.
- `DllMain` runs before the game is mapped, and under the loader lock.
- The game's TLS index is 0.
- cnf patches 3,816 places in the game's code.
- `cnf.exe` imports `XInputGetState` by ordinal (2), not by name.

[`examples/sample_mod.rs`](examples/sample_mod.rs) is a small mod.

## Build

Requires [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```
cargo build --release --lib
cargo build --release -p cnf-mods
cargo test --release --workspace
```

The output is `target\release\avrt.dll` and `target\release\cnf-mods.exe`. The loader has to be built first, the manager contains it. The tests load a sample mod into a stand-in `cnf.exe` with a stand-in game.

## Verify

Releases are built by [GitHub Actions](.github/workflows/release.yml) from the source in this repository.

```
gh attestation verify cnf-mods.exe -R scarlettdoppler/cnf-loader
gh attestation verify avrt.dll -R scarlettdoppler/cnf-loader
```
