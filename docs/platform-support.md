# RustTop 1.1 platform guide

RustTop runs as a desktop monitor, a command-line tool or an optional [LAN agent](lan.md). Start with the [feature matrix](platform-capability-matrix.md) to see what a platform can report. The [1.1 verification record](1.1-verification.md) distinguishes tested systems from packaging targets.

## Installation targets

| Platform | Package | Launch | Remove |
| --- | --- | --- | --- |
| Debian or Ubuntu on x86-64 with glibc 2.39 or later | For a local 1.1 build, run `sudo apt install ./rust-top_1.1.0-1_amd64.deb` | Desktop menu or `rust_top` | `sudo apt remove rust-top` |
| macOS on Intel or Apple Silicon | Open the universal `.dmg`, drag RustTop into Applications and eject the image | Open RustTop in Applications | Quit RustTop and move the application to Trash |
| Windows x64 | Open the `.msi` and approve installation into Program Files | Start menu or `%ProgramFiles%\RustTop\rust_top.exe` | Settings → Apps → Installed apps → RustTop |

Select the package for the desired version on [GitHub Releases](https://github.com/sudoshi/RustTop/releases). For an unpublished version, [build that checkout](../README.md#building-from-source). The 1.1 checks use an ad hoc Mac image for testing. The distribution image requires a Developer ID signature and notarization. Windows installer checks cover an unsigned MSI.

If you enabled sharing, [stop the agent before upgrading or removing the application](lan.md#upgrade-or-remove-rusttop). Disable per-account startup before uninstalling. The MSI installs its separate Windows service stopped. After a major upgrade, re-enable that service explicitly if needed.

The Mac bundle declares macOS 12.0 as its minimum. The test machines cover newer systems. The DEB uses Ubuntu 24.04 as its build baseline. RustTop has no supported BSD, mobile or [Flatpak](flatpak-status.md) package.

## First checks

1. Run `rust_top --version` and `rust_top --summary` from a terminal. On macOS, replace `rust_top` with `/Applications/RustTop.app/Contents/MacOS/rust_top`. On Windows use `& "$env:ProgramFiles\RustTop\rust_top.exe" --summary` in PowerShell.
2. Open the dashboard. **?** or **F1** opens Help. **Tab** switches pages. In the full window, **,** opens Preferences. The original palette is the default. Use **A** to disable gauge animation or **T** to turn off transparency.
3. If GPU polling is expensive or unsupported, try `rust_top --no-gpu`. This disables collection of GPU readings. Window rendering still uses the available graphics backend. **3** opens GPU details and **U** switches devices.
4. To inspect a saved file without sampling the current machine, use `rust_top --replay path/to/file.rusttop`. Add `--summary` to print only the last recorded sample.
5. To compare computers, press **F3** or launch `rust_top --lan`. Follow the [pairing steps](lan.md#set-up-a-computer-to-monitor) on the computers you want to monitor. Opening the viewer alone leaves sharing off.

## Local files

The default configuration folder depends on the operating system.

| Platform | Folder |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/rust_top` or `~/.config/rust_top` |
| macOS | `~/Library/Application Support/RustTop` |
| Windows | `%APPDATA%\RustTop` |

The normal files are `config.toml` and `config.dashboard.json`. Use `--config path/to/work.toml` for a separate setup with `work.dashboard.json`. Event reports and recordings go into `reports/` and `recordings/` beside the chosen config. Two configurations in the same folder share those directories. Removing the application leaves user files in place.

CLI history uses `history.jsonl` in the default configuration folder on macOS and Windows. Linux uses `$XDG_STATE_HOME/rust_top/history.jsonl` or `~/.local/state/rust_top/history.jsonl`. An explicit `--config` changes the settings file. To move CLI history as well, set `path` under `[history]` in that file.

- The live buffer stays in memory. Saving a recording includes process names, identities, interface names and mount points. Treat it as private.
- A single event report hides process names by default. It retains PIDs and start times. A text summary omits process identities entirely.
- A watchlist stays in its current session. A standalone replay leaves preferences untouched. An in-app replay preserves the previous live buffer and keeps its watches separate.
- LAN credentials live under `config.toml.lan` by default. Keep this directory private. The Windows service has separate state. See [what leaves each computer](lan.md#what-leaves-each-computer).
- Process control requires one selected, verified, fresh live identity and a separate confirmation. Filter editing, held or previewed history, pause, Mini, Arrange, open tools and archive replay block the action. OS permissions still apply.

## Desktop integration

The tray and desktop notifications are opt-in. In Preferences, **P** toggles the tray, **N** toggles notifications and **Z** snoozes or resumes them. Closing the window quits the dashboard. A separately enabled background agent can keep sharing. The operating system controls notification permission and delivery.

- **Linux** needs a D-Bus session and a StatusNotifierItem host for the tray. Use the desktop window switcher on Wayland. Only the X11 tray offers window minimize and restore. To try X11 when available, run `env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET rust_top`.
- **macOS** uses the bundle identifier `io.github.sudoshi.RustTop` for notification requests. Per-process traffic depends on `nettop` and refreshes about every two seconds.
- **Windows** uses the same application ID in the MSI shortcut and notification requests. DXGI discovers hardware adapters. PDH counters and driver libraries determine which ones report activity.

See [measured overhead](recorder-performance.md), the [API guide](api.md) and the [keyboard reference](../README.md#live-dashboard) for more detail.
