# Zapret 2 GUI

A small native Windows front-end for the Flowseal zapret 2 assets in this
folder (`bin/`, `lists/`, `lua/`, `utils/` and the `general*.bat` strategies).
It is built with Rust + Dioxus Desktop and drives `winws2.exe` and the
`zapret2` Windows service directly.

## Requirements

- Windows 10/11 with WebView2 (preinstalled on current Windows builds)
- Rust 1.83 or newer
- A working linker: Visual Studio Build Tools (MSVC) or a MinGW-w64 toolchain
  (`stable-x86_64-pc-windows-gnu`)

## Run

Place the GUI repository/folder next to the zapret assets and start it from
that folder:

```powershell
cargo run --release
```

The app asks for administrator rights through UAC. Accept the prompt; without
elevation the dashboard still opens in limited mode, but starting `winws2.exe`,
installing the service and changing network settings will fail. For UI-only
development, `ZAPRET2_NO_ELEVATE=1` skips the UAC relaunch.

The executable is produced at:

```text
target/release/zapret2-gui.exe
```

It can be copied next to `bin/`, `lists/`, `lua/`, `utils/` and the `.bat`
strategies, or run from the repository root.

MSVC builds statically link the WebView2 loader. GNU builds cannot, so
`build.rs` copies the x64 `WebView2Loader.dll` next to the executable. When
moving the GNU-built `.exe` elsewhere, copy that DLL with it.

## What it does

- **Dashboard** – start/stop the engine, pick a strategy parsed from the
  official `.bat` files, install/update/remove the `zapret2` Windows service.
- **Settings** — Game Filter modes (`Disabled`, `TCP + UDP`, `TCP`, `UDP`) with
  editable port ranges, IPSet modes (`Loaded`, `None`, `Any`), YouTube WS modes
  (`disabled`, `ws-fake`, `ws-disorder`, `ws-disorder2`), and replacement
  of `ACTIVE_DISCORD_UDP.bin` / `ACTIVE_GAME_UDP.bin` from the fakes in `bin/`.
- **Tests & Diag** — downloads the official IPSet, general lists and hosts
  block, checks BFE, TCP timestamps, system proxy and conflicting services,
  clears Discord caches, and runs an automatic strategy tester using
  `utils/targets.txt`.

Settings are stored in `gui_data/settings.json` next to the assets; the folder is
created on the first save. The Game Filter
choice and the YouTube WS mode are mirrored into
`utils/game_filter.enabled` / `utils/youtube_ws.enabled` so the original `.bat`
scripts and this GUI stay consistent. Changing the YouTube WS mode restarts a
running service or quick-launched `winws2.exe` automatically.

## Strategy parsing

Each `general*.bat` is parsed from its caret-continued `winws2.exe` command.
Placeholders are expanded with absolute paths:

- `%BIN%`, `%LISTS%`, `%LUA%`, `%~dp0`
- `%GameFilterTCP%`, `%GameFilterUDP%`, `%GameFilter%`
- `%YoutubeWSOptions%`, `%YoutubeWSProfile%` (built from the selected YouTube WS
  mode exactly like `service.bat`)

`service.bat` is ignored on purpose; the GUI installs its own `zapret2` service.

## Notes

- Quick launch starts `winws2.exe` hidden (`CREATE_NO_WINDOW`) and stops it with
  `taskkill`. The auto-tester always stops the process when a strategy finishes
  or the test is cancelled.
- IPSet updates back up the previous list to `lists/ipset-all.txt.backup` and
  reset the filter to `Loaded`.
- Hosts updates save `hosts.bak` and replace only the block managed by the GUI
  (markers plus mappings for Flowseal domains); unrelated user lines stay.
- This is stage 1: the strategy list is read on startup, so restart the app
  after adding new `.bat` files.
