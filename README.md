# Auto Brightness for Windows 10

Uses your webcam as a light sensor and adjusts your screen brightness to match the room: brighter room, brighter screen. Written in Rust.

Every 5 seconds it turns the camera on for under a second, measures how bright the image is, then turns the camera off. Brightness changes gradually rather than jumping.

If you change the brightness yourself, auto-brightness pauses and leaves your setting alone. Press **Alt+A** to turn it back on.

## Install

Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/Sapfire151/AutoBrightWin10/HEAD/install.ps1 | iex
```

From Command Prompt (cmd) instead, run:

```
powershell -c "irm https://raw.githubusercontent.com/Sapfire151/AutoBrightWin10/HEAD/install.ps1 | iex"
```

This installs to `%LOCALAPPDATA%\AutoBrightWin10`, starts it right away and makes it start with Windows. No admin rights needed. It runs in the background with no window.

## Uninstall

```powershell
irm https://raw.githubusercontent.com/Sapfire151/AutoBrightWin10/HEAD/uninstall.ps1 | iex
```

From Command Prompt:

```
powershell -c "irm https://raw.githubusercontent.com/Sapfire151/AutoBrightWin10/HEAD/uninstall.ps1 | iex"
```

## Updates

Updates are automatic. Every push to the main branch builds a new release on GitHub. The installed app checks for a new build when it starts and once an hour, and installs it by itself.

## Requirements

- Windows 10 or 11 with a webcam.
- Camera access turned on: **Settings > Privacy > Camera > Allow desktop apps to access your camera**.
- A screen whose brightness Windows can control: laptop screens work; external monitors need DDC/CI turned on in the monitor's menu.

If another app (like a video call) is using the camera, that reading is skipped and it tries again 5 seconds later.

## Tuning

Webcams adjust their own exposure, so the readings vary between cameras. To calibrate yours:

1. Install [Rust](https://rustup.rs), clone this repo, and stop the installed copy (Task Manager > `AutoBrightWin10.exe`).
2. Run `cargo run`. Each line shows a reading, for example `luma 153.1 -> target 89% -> set 86%`.
3. Note the `luma` value in your darkest and your brightest conditions.
4. Put them into `DARK_LUMA` and `BRIGHT_LUMA` at the top of [`src/main.rs`](src/main.rs). The other settings there are the min/max brightness, how often it samples, and how gradually it changes.
5. Commit and push; installed copies pick up the change within an hour.

## Building

```powershell
cargo build --release
cargo test
```

`cargo run` (debug build) shows a console with readings. The release build runs without a window. Only builds made by the GitHub workflow update themselves; local builds never do.
