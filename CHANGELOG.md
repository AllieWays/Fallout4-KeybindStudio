# Changelog

All notable changes to **AllieWays - Fallout 4 Keybind Studio** will be documented in this file, grouped by **release asset** for direct copy-paste into Nexus Mods file changelogs.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [1.1.4] - 2026-12-29

### `AllieWays-Fallout4-KeybindStudio-Setup-v1.1.4.exe`
- **Rebranded** to **`AllieWays - Fallout 4 Keybind Studio`** (`AllieWays/Fallout4-KeybindStudio`).
- **Standardized installer name:** `FO4-Keybind-Studio-Setup-*.exe` → **`AllieWays-Fallout4-KeybindStudio-Setup-v1.1.4.exe`**.
- Kept Tauri app identifier stable so upgrading over `v1.1.3` replaces cleanly in place.

### `AllieWays-Fallout4-KeybindStudio-F4SE-v1.1.4.zip`
- **Renamed DLL:** `FO4KeybindStudioLive.dll` → **`AllieWays_KeybindStudioLive.dll`** (`WIO_PLUGIN_VERSION` author `AllieWays`, version `1.1.4`).
- **Upgrade note:** Remove `Data/F4SE/Plugins/FO4KeybindStudioLive.dll` before installing so both plugins don't compete for the named pipe.
- Named pipe (`\\.\pipe\FO4KeybindStudio`) unchanged for full compatibility.

---

## [1.1.3] - 2026-12-27

### `FO4-Keybind-Studio-Setup-v1.1.3.exe`
- Fixed orphaned backend processes on exit by terminating the entire PyInstaller sidecar tree via a Win32 Job Object.

### `FO4KeybindStudioLive-F4SE-v1.1.3.zip`
- Version bump matching desktop release; no functional changes.

---

## [1.1.2] - 2026-12-26

### `FO4-Keybind-Studio-Setup-v1.1.2.exe`
- Made MO2 optional — added support for Vortex and manual Fallout 4 `Data` installs.

---

## [1.1.1] - 2026-12-24

### `FO4-Keybind-Studio-Setup-v1.1.1.exe`
- Conflict severity filter, AAF/combo label polish, DualSense Options label, favicon, and CI polish.
