# Monitor computers on a local network

RustTop 1.1 includes both the viewer and the background agent in the same application. Install RustTop on each computer. Only computers you choose to share need to run the agent.

[1.1 is a development build](../README.md#current-release). Until the installers are published, [build the checkout](../README.md#building-from-source). The earlier 0.4.1 installer has no LAN controls. The [platform guide](platform-support.md) lists package types and application paths.

## Set up a computer to monitor

1. Open the full live dashboard. Press **F3 → Sharing** or open **Preferences → LAN monitoring**. If your keyboard assigns F3 to a system action, use **Fn+F3** or the on-screen Preferences button in Help.
2. Check **Machine name**. It starts with a shortened form of the computer's hostname, which may include your name. To use a label like `Build server`, edit the field and choose **Save name**. Use 1–32 English letters, digits, spaces or `._-'()` with no leading or trailing spaces.
3. Pick an update period. The default is two seconds. Leave **Keep sharing after the window closes** on for background use. You can also enable **Show agent in menu bar or tray**. To share only while this dashboard is open, turn off the background option.
4. On a trusted LAN, choose **Start sharing**. You can turn **Allow discovery on the local network** off before starting if you prefer to give viewers the address yourself.
5. For automatic startup, turn on **Start agent at sign-in** after starting background sharing. This is optional and applies to the default user profile.
6. Select **Create code** when the viewer is ready. Keep the code private. It works once, expires after two minutes and allows up to five pairing attempts. **Cancel code** invalidates it. **Replace code** creates a new one.

![Sharing settings, a fictional one-time code and example manual addresses](images/lan-sharing.png)

## Connect from the viewing computer

1. Open **F3 → Add machine**. You can leave sharing off on this computer. To change the name the other computer will see in **Access**, save a name in **Sharing** first.
2. Choose a computer you recognize or type the address shown under **Manual connection** on that computer. The port is optional when using the default, as in `192.168.1.26` or `192.168.1.26:9978`.
3. Type the six digits from the sharing computer, including any initial zeros. Select **Pair machine**. The first reading can take a few seconds. Repeat this process for each computer.
4. Open **Machines** to compare this computer with up to 16 saved machines. Click a column to sort and click again to reverse. Press **T** to switch between bars and the last 60 seconds of readings. Press **F3** or select **Dashboard** to return.

![Add machine with a selected nearby host and a masked code](images/lan-pairing.png)

The images use synthetic readings, addresses and a sample code. Pair using the current code shown by your own agent.

## Read the table

![Example of the 60-second trends view](images/lan-trends.png)

| Column | Meaning |
| --- | --- |
| RAM | Percentage of memory used. On macOS, RustTop also estimates memory pressure when the required counters are available. |
| CPU | Utilization across the entire machine. |
| GPU | Highest utilization among adapters that report activity. |
| CPU temp and GPU temp | Degrees Celsius where sensors are available. GPU temperature follows the busiest measured GPU. A temperature-only GPU may appear if none reports activity. |
| Storage | Used percentage and free capacity on the fullest eligible volume. Read-only images are skipped. The sealed macOS startup volume represents its shared APFS container. |
| Download and Upload | Receive and send rates in MiB/s summed across reporting interfaces. Traffic can include virtual adapters, VPNs and loopback. |

The macOS pressure label uses a separate [estimate](../src/metrics/memory.rs). RustTop adds anonymous, wired and compressed memory from `vm_stat` and compares that sum with physical RAM. **Normal** is below 70%, **Warning** starts at 70% and **Critical** starts at 85%. The RAM percentage beside the label uses total memory in use, so it can cross those thresholds at different times.

A dash indicates missing data. A **Waiting** row is warming up. A missed poll or an old sample can mark a row **Stale**. Repeated failures or a long gap make it **Offline**. Pausing the local recorder marks the local row **Paused**. Only fresh readings count when sorting by load. To move among pages use **1** through **4** outside an input field. **Tab** and **Enter** navigate controls. **Page Up** and **Page Down** move through long lists.

Remote polling runs while **Machines** is visible. Closing Local network clears the in-memory trends. An agent starts its collectors on demand and idles them about 30 seconds after the last request. The listener remains available to paired viewers.

## Decide when the agent runs

| Choice | Behavior |
| --- | --- |
| Default installation | Sharing is off. Opening the viewer does not start an agent. |
| Window only | Turn off **Keep sharing after the window closes** before starting. Sharing ends when the owning dashboard closes. Returning from **Machines** to **Dashboard** keeps that window open. |
| Background | The default after selecting **Start sharing**. You can quit the dashboard and leave the agent running during the session. The optional agent icon has **Open local network** and **Stop sharing**. |
| Start at sign-in | Starts a background agent at the next sign-in if sharing is still enabled. Linux uses a systemd user unit, macOS a LaunchAgent and Windows a per-user Run entry. The Windows launcher may briefly show a console. |
| Windows service | The MSI installs a separate stopped, manual-start service. An administrator can explicitly enable it for use before anyone signs in. See [Windows service](#windows-service). |

Stop sharing to change the background or tray options. Turn off **Start agent at sign-in** before switching to window-only operation. Disabling automatic startup alone leaves the current session running. The dashboard tray and the agent tray are independent.

## Stop sharing and manage access

- **Sharing → Stop sharing** stops readings and cancels any outstanding code. Sharing stays off at the next sign-in. Starting again restores access for remembered viewers.
- **Access → Viewers → Revoke** on the sharing computer cancels one viewer's authorization. A new code is required to reconnect.
- **Access → Saved machines → Forget** on the viewer deletes the local connection. The host still lists the old authorization until you revoke it there. Match the eight-character viewer ID on both screens, especially when names repeat. Each computer can authorize up to 16 viewers.

Both **Forget** and **Revoke** ask for confirmation. Press **Esc** to cancel.

## Terminal setup

Examples use `rust_top`. For a source build use `./target/release/rust_top`. The installed Mac executable is `/Applications/RustTop.app/Contents/MacOS/rust_top`. For Windows PowerShell use `& "$env:ProgramFiles\RustTop\rust_top.exe"` in place of `rust_top`.

On the sharing computer, run the following commands in your own account. Omit the third line if you prefer to start the agent by hand.

```sh
rust_top agent start --name "Build server" --interval 2
rust_top agent status
rust_top agent autostart on
rust_top agent code
```

On the viewer, substitute the host's private address. Type the code at the prompt. A script can supply it on standard input. Keep the code out of shell arguments and logs.

```sh
rust_top machines discover
rust_top machines pair 192.168.1.26:9978
rust_top machines list
rust_top --lan
```

For a single JSON reading, run `rust_top machines read MACHINE_ID` with the full machine ID from `machines list`. To remove that connection use `rust_top machines forget MACHINE_ID`. On the sharing computer, use `rust_top agent revoke VIEWER_ID` with the full viewer ID from `agent status`. Use `rust_top agent cancel` to cancel a code and `rust_top agent stop` to stop sharing.

**Start options.** Stop the agent before starting it with changed options. Settings persist for the selected profile. Use `agent run` for a foreground collector under a service manager. Use `agent start` for the desktop background agent with optional tray support.

| Option | Purpose |
| --- | --- |
| `--interval 1`, `2`, `5` or `10` | Seconds per reading. Temperature and volume checks can refresh more slowly. |
| `--port 9978` | TCP port from 1024 through 65535. Include custom ports when pairing manually. |
| `--discovery off` or `on` | Control the host's discovery advertisement. Manual pairing remains possible. |
| `--gpu off` or `on` | Persistently disable or restore GPU collection for the agent. Opening the dashboard with `--no-gpu` suppresses GPU polling for an agent started from that window for that launch only. |
| `--tray on` or `off` | Show or hide the agent icon when a supported desktop is available. |
| `--loopback` or `--network` | Restrict the agent to this computer, or restore LAN mode. Loopback suppresses discovery. |

To isolate a profile, put `--config path/to/lab.toml` before `agent`, `machines` or `--lan`. Use the same file each time. Sign-in startup requires the default configuration. On Linux it also requires a systemd user manager. The draft Flatpak has no supported sign-in path.

### Windows service

For a computer that must share readings before sign-in, install the MSI. Use an elevated PowerShell window. The service runs as LocalService with a separate name, settings and viewer list. Stop any per-user agent using the same port first. The service has no desktop tray.

```powershell
$rustTop = "$env:ProgramFiles\RustTop\rust_top.exe"
& $rustTop agent --system start --name "Render PC"
& $rustTop agent --system status
& $rustTop agent --system code
```

This explicitly enables sharing now and on subsequent boots. Manage the service with `agent --system status`, `code`, `cancel` and `revoke VIEWER_ID`. Use `& $rustTop agent --system stop` to stop the service and restore manual startup. The Sharing page manages the signed-in user's agent. Use the service commands for machine-wide access.

## Troubleshooting connections

- **No machines appear.** Check that sharing and discovery are on. Use the private IPv4 address under **Manual connection** if Wi-Fi isolation, a VPN or a firewall prevents discovery. On a machine with several addresses, choose one reachable from the viewer. The supported IPv4 ranges are `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, link-local and loopback. Public addresses, IPv6 and hostnames are unsupported.
- **Windows Firewall.** RustTop does not change firewall rules. A service cannot answer a desktop prompt. On the sharing computer, use [Windows Firewall with Advanced Security](https://learn.microsoft.com/en-us/windows/security/operating-system-security/network-security/windows-firewall/configure) if access is blocked. Under **Inbound Rules → New Rule → Custom**, choose the installed `rust_top.exe`, TCP and local port `9978` or your chosen port. Limit remote addresses to trusted viewers or your trusted local subnet and select only the **Private** profile. If using discovery, permit local multicast DNS on UDP 5353 on the trusted subnet as needed. A manual address avoids the discovery step. Remove any custom rule you added when retiring the agent.
- **macOS.** Move RustTop to Applications before enabling startup. If asked, allow RustTop on the local network. Check [System Settings → Privacy & Security → Local Network](https://support.apple.com/guide/mac-help/control-access-to-your-local-network-on-mac-mchla4f49138/mac) on both computers.
- **Offline or Stale.** Check that the host is awake and sharing. Verify the address, port and firewall. The dashboard can learn a new address from discovery after a failed poll and verifies the saved pairing before updating it. The CLI reads the saved address.
- **Check pairing.** Check the address and the host's list of viewers. If access was revoked or settings were reset, request a new code and pair again. A closed connection may also appear as Offline.
- **Check version.** Use compatible builds on both computers. Version 1 of the LAN format accepts additional fields but checks the protocol version, machine identity and reading ranges.
- **A sensor shows a dash.** Confirm the host can report the metric locally. GPU load and CPU and GPU temperatures depend on the [driver and hardware](gpu-support-matrix.md). An available system temperature is not necessarily a CPU temperature.

## What leaves each computer

Discovery uses `_rusttop._tcp.local.` and advertises the chosen name, OS, persistent installation ID, address, port and protocol version to the local network. The viewer sends its chosen name during pairing. Only pair with a computer you recognize on a trusted network. Avoid public networks and port forwarding.

Pairing uses a one-time code with [SPAKE2](https://docs.rs/spake2/0.4.0/spake2/) and a separate credential per viewer. RustTop uses [Noise through Snow](https://docs.rs/snow/0.10.3/snow/) to encrypt the connection. This implementation has not had an independent security review. The [SPAKE2 crate documents its own audit status](https://docs.rs/spake2/0.4.0/spake2/#security-warning).

A reading includes aggregate values, machine identity, a sequence number, age, interval and version. The agent omits process names and IDs, disk paths, interface names and commands. It has no remote process controls. The local [HTTP API](api.md) is separate and can stay off. Remote readings stay out of the local recorder, exports and alert engine.

LAN settings and pairing credentials live in `config.toml.lan/settings.bin` beside the [user configuration](platform-support.md#local-files). Linux and macOS use a private directory and owner-only file permissions. The Unix file is unencrypted on disk. Windows uses DPAPI for the current user. The MSI service uses machine-scoped DPAPI in its access-controlled `AgentState` folder under Program Files. Treat these files as private. Do not share them with reports or copy them to another installation.

## Upgrade or remove RustTop

1. Before uninstalling, revoke viewers you no longer want to authorize. Disable **Start agent at sign-in** or run `rust_top agent autostart off` for each account that enabled it. This removes the per-user Run entry, LaunchAgent or systemd user unit.
2. Before either an upgrade or removal, stop sharing and quit RustTop. Stop the Windows service separately if you enabled it. Otherwise an agent may keep the previous executable running or prevent replacement.
3. After upgrading, start sharing again. Re-enable sign-in startup if you disabled it or moved the executable. The MSI preserves service pairings across upgrades and installs the service in manual mode. Run `agent --system start` again to resume boot-time sharing.
4. Uninstalling the MSI removes the service and its settings. Per-user files remain on all platforms. To discard a user's saved identity and pairings permanently, remove only that profile's `.lan` directory after stopping the app and agent. Pair again after reinstalling if you removed these files.
