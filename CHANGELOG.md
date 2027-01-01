# Changelog

## 0.3.0

- New: `cnf-mods.exe`, a mod manager. It installs and updates the loader, adds mods by drag and drop, switches them on and off, removes them, and shows whether each one loaded.
- VISE and the plugins made for it are supported next to `cnf.exe`. The manager installs its bundle and puts plugins and scripts for it in the right folder.
- An `xinput1_4.dll` in `mods` gets cnf's controller calls.

Download `cnf-mods.exe`. `avrt.dll` is the loader on its own, for installing it by hand.

## 0.2.0

- Mods made for larp and VODKA find the game in cnf. It is shown to them as a loaded DLL named `larp-image-<hash>.dll`.
- Mods that check memory often no longer slow the game down. ViceHook went from about 8 to 39-46 frames per second in cnf `ee424ca0e9`.
- `.asi` files next to `ViceHook.dll` are left to ViceHook, which loads them itself.
- `mods.log` has a line for when the game was found.

Seen working: ViceHook 0.39.0 with ViceMenu. gta6_wheel 0.3.0 finds the game and installs its hooks, not tested with a wheel.

To update, replace `avrt.dll` in cnf's `bin` folder.

## 0.1.0

First release. `avrt.dll` next to `cnf.exe` loads every `.dll` and `.asi` file from the `mods` folder and writes `mods.log`.
