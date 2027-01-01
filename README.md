# cnf-loader

Mod loader and mod manager for cnf, a compatibility layer for Xbox Series on Windows. Mods made for larp and VODKA can be used in it.

![The mod manager](docs/manager.png)

## Install

1. Download `cnf-mods.exe` from the [releases](https://github.com/scarlettdoppler/cnf-loader/releases) and start it.
2. Press Change and choose `cnf.exe`. Next to cnf's `launch.cmd` the program finds it by itself.
3. Press Install.
4. Drop mods on the window, as a `.zip`, folder or file, and start cnf.

Some mods are made for [VISE](https://github.com/letilav0/VISE). Press Install next to VISE for these, the manager downloads it from its GitHub releases. Its plugins and scripts are dropped on the window like other mods.

### By hand

1. Download `avrt.dll` from the [releases](https://github.com/scarlettdoppler/cnf-loader/releases).
2. Put it in cnf's `bin` folder, next to `cnf.exe`. This adds a file, it does not replace one.
3. Create a `mods` folder there and put mods in it.

```
bin\
  cnf.exe
  avrt.dll
  mods\
    example.dll
```

`bin\mods.log` lists each mod and whether it loaded. To disable a mod, rename it to `example.dll.disabled`.

### Uninstall

Delete `avrt.dll` from the `bin` folder. cnf then uses the original in `C:\Windows\System32` again, which is never changed.

## Compatibility

| Mod | In cnf `ee424ca0e9` |
| --- | --- |
| [ViceHook](https://github.com/0x000NULL/vicehook) 0.39.0 with ViceMenu | works |
| [VISE](https://github.com/letilav0/VISE) 1.2.6 with its menu and scripts | works. The game froze once after changing the character's model |
| [Real Car Logos](https://github.com/robin00795/gta6-real-car-logos) 2.3 | works |
| [Welcome to Miami](https://github.com/robin00795/gta6-welcome-to-miami) 1.3 | same loader as Real Car Logos, not tested with its own files |
| [JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls) 1.7.0-rc.2 | works. Space on the start screen, Enter can be added in its F2 menu under Menu select. 1.6.0 can crash at the start |
| [WorldSmith Trainer](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI) 2026.12.30 | works |
| [ViceGarage](https://github.com/vicegarage/vicegarage) 0.6.1 | needs VISE, not tested |
| gta6_wheel 0.3.0 | loads and finds the game, not tested with a wheel |
| [cnf-truekeys](https://github.com/scarlettdoppler/cnf-truekeys) 1.1.0 | loads |

Not every function of these mods is tested. VISE and ViceHook can conflict, use one of them at a time.

A mod with its own installer is installed with that, into `bin\mods`. Mods that replace textures or models can need an empty texture cache, in the System tab of cnf's settings.

VISE is installed next to `cnf.exe`, not in `mods`. `.asi` files next to `ViceHook.dll` are left to ViceHook, which loads them itself.

## How it works

`cnf.exe` imports `avrt.dll`, a Windows audio library, by name. Windows searches the program's folder before the system folder, so it loads this file instead, which loads every `.dll` and `.asi` file from the `mods` folder.

- [`src/system.rs`](src/system.rs) exports the 20 functions of the Windows `avrt.dll` and forwards each call to it.
- [`src/lib.rs`](src/lib.rs) loads the mods in alphabetical order with `LoadLibraryW`, before `cnf.exe` runs, and writes `mods.log`.
- [`src/game.rs`](src/game.rs) gives cnf the functions of other DLLs that mods have replaced, and waits until cnf has mapped the game and its entry point is reached.
- [`src/view.rs`](src/view.rs) then shows the game to the mods as a loaded DLL named `larp-image-<hash>.dll`, as it is in larp and VODKA. This is done in the import tables of the mods, cnf itself is not affected.
- [`src/gaps.rs`](src/gaps.rs) answers for the functions of the console's interfaces that cnf does not have. Called by a mod they return "not available", where cnf would end the game. cnf's own file is not changed, and the game itself still gets cnf's message. `mods.log` lists each such call.
- [`src/lock.rs`](src/lock.rs) moves the jump cnf puts on the game's lock function behind the bytes that VISE, ViceHook and JF PC Native Controls compare. Only done when one of them is loaded.
- [`src/keys.rs`](src/keys.rs) calls the keyboard hooks of mods for each key cnf reads. Windows does not while cnf's window is in front, because cnf reads the raw keyboard.
- [`src/memory.rs`](src/memory.rs) speeds up `VirtualQuery` for mods. cnf keeps the game's memory in blocks of up to 1 GB, where a single call takes several milliseconds.

[`manager`](manager) is a separate program. It contains the loader, works with the files in cnf's folder.

Mods are only loaded into `cnf.exe`. No files of cnf or the game are modified. `bin\cnf-loader` holds a link to the game's executable under the name of the DLL, or a copy if the game is on another drive. There is no network access, and the loader has no dependencies besides the Rust standard library. The manager uses the `windows` crate.

## Writing mods

A mod finds the game as it does in larp, with any of these:

- `EnumProcessModules`, `GetModuleHandle`, `GetModuleFileName`, `GetModuleBaseName`, `GetModuleInformation`, `Module32Next`
- `VirtualQuery`, which reports the game's memory as `MEM_IMAGE`
- `LdrRegisterDllNotification`

The game appears when its entry point is reached, before any of its code runs. Going through the module list of the process by hand does not find it.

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
