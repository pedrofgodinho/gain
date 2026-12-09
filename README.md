# GainMixer

[![Release](https://img.shields.io/github/v/release/pedrofgodinho/gain)](https://github.com/pedrofgodinho/gain/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/pedrofgodinho/gain/release.yml?label=build)](https://github.com/pedrofgodinho/gain/actions/workflows/release.yml)
[![Platform](https://img.shields.io/badge/platform-Windows-0078D4)](https://github.com/pedrofgodinho/gain/releases/latest)
[![License](https://img.shields.io/github/license/pedrofgodinho/gain)](LICENSE)

GainMixer (`gain.exe`) is a lightweight Windows volume mixer written in Rust. It controls per-app audio via WASAPI, remembers volumes across launches, and lets you organize apps into priority-ordered rules and volume groups.

<p align="center">
  <img src="https://raw.githubusercontent.com/pedrofgodinho/gain/assets/screenshot.png" alt="GainMixer" width="680">
</p>

## What it does

- **Rule-based matching**: Match audio sessions by executable name/path wildcard (e.g. `javaw.exe`, `*steamapps*`) and/or window title substring. Rules are evaluated top to bottom, and the first match wins.
- **Multiplicative groups**: Group rules together under a shared volume and mute toggle. Effective output volume is `rule * group` (for example, a 50% rule inside a 50% group outputs at 25%).
- **Event-driven**: Listens to WASAPI session and device notifications. Closing the window leaves GainMixer in the system tray.
- **Lightweight**: ~5MB RAM, ~0% CPU usage while idle.

## Install

Download the latest `GainMixer-Setup-*.exe` (or the portable `.zip`) from the [Releases](https://github.com/pedrofgodinho/gain/releases) page. 

## Building from source

Requires Windows and a Rust toolchain.

```powershell
cargo build --release -p gain-ui
```

The binary is built at `target\release\gain.exe`.

### CLI flags

- `--tray` / `--minimized`: start directly in the system tray without opening the window.
- `--mock`: run with a simulated audio backend for UI testing (does not touch Windows audio or your saved config).
- `--screenshot <path>`: render the main window, save a PNG screenshot to `<path>`, and exit (typically combined with `--mock`).

## License

GPL-3.0
