# Development

## How it works

`cnf.exe` imports `avrt.dll`, a Windows audio library, by name. Windows searches the program's folder before the system folder, so it loads this file instead, which loads every `.dll` and `.asi` file from the `mods` folder.

- [`src/system.rs`](../src/system.rs) exports the 20 functions of the Windows `avrt.dll` and forwards each call to it.
- [`src/lib.rs`](../src/lib.rs) loads the mods in alphabetical order with `LoadLibraryW`, before `cnf.exe` runs, and writes `mods.log`.
- [`src/first.rs`](../src/first.rs) lets one mod decide which of the others are loaded.
- [`src/game.rs`](../src/game.rs) gives cnf the functions of other DLLs that mods have replaced, and waits until cnf has mapped the game and its entry point is reached.
- [`src/view.rs`](../src/view.rs) then shows the game to the mods as a loaded DLL named `larp-image-<hash>.dll`, as it is in larp and VODKA. This is done in the import tables of the mods, cnf itself is not affected.
- [`src/gaps.rs`](../src/gaps.rs) answers for the functions of the console's interfaces that cnf does not have. Called by a mod they return "not available", where cnf would end the game. cnf's own file is not changed, and the game itself still gets cnf's message. `mods.log` lists each such call.
- [`src/lock.rs`](../src/lock.rs) moves the jump cnf puts on the game's lock function behind the bytes that VISE, ViceHook and JF PC Native Controls compare. Only done when one of them is loaded.
- [`src/moved.rs`](../src/moved.rs) does the same for three functions cnf has changed inside, which ViceGarage and ViceGarageBoats compare. Only done when VISE is loaded.
- [`src/slot.rs`](../src/slot.rs) turns one of the 53,246 reads of the list of thread-local storage in the game's code into a call that does the same, as larp does with all of them. FasterMP waits for such a call and takes the game's TLS index from it. Only done when its `sixm_host.dll` is loaded.
- [`src/storage.rs`](../src/storage.rs) takes requests to read from memory on a DirectStorage queue for files, where cnf would end the game. VISE makes them for textures of mods.
- [`src/keys.rs`](../src/keys.rs) calls the keyboard hooks of mods for each key cnf reads. Windows does not while cnf's window is in front, because cnf reads the raw keyboard.
- [`src/memory.rs`](../src/memory.rs) speeds up `VirtualQuery` for mods. cnf keeps the game's memory in blocks of up to 1 GB, where a single call takes several milliseconds.

[`manager`](../manager) is a separate program. It contains the loader, works with the files in cnf's folder.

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

[`examples/sample_mod.rs`](../examples/sample_mod.rs) is a small mod.

## Build

Requires [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```
cargo build --release --lib
cargo build --release -p cnf-mods
cargo test --release --workspace
```

The output is `target\release\avrt.dll` and `target\release\cnf-mods.exe`. The loader has to be built first, the manager contains it. The tests load a sample mod into a stand-in `cnf.exe` with a stand-in game.
