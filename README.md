# Heron

An SNMP monitor and trap receiver for Windows 10 and 11. It polls devices over SNMP v1, v2c and v3, charts interface traffic, walks OID subtrees and records incoming traps. One portable exe: settings (`heron.json`) and data (`heron.db`) stay next to it.

**Stack:** Rust · Tauri 2 · SQLite · Vanilla HTML/CSS/JS

Parts of the window are not built yet. Both lists below say what the code does today.

## Works today

- **Devices:** add a device by IP or hostname with SNMP v1, v2c or v3 credentials (v3: noAuthNoPriv, authNoPriv, authPriv; MD5/SHA1/SHA256/SHA512; DES/AES-128/192/256; optional context name). Credentials are saved and can be reused for the next device.
- **Polling:** every enabled device is polled every 15 seconds, and on demand (Poll, Poll All Now). A poll reads sysDescr, sysObjectID, sysUpTime, sysName and sysLocation, sets the device to `ok` or `down`, and guesses the vendor from sysObjectID and sysDescr.
- **Dashboard:** device table or tiles, filter by name, group and status, device and sensor counts.
- **Interface sensors:** Discover Interfaces walks the interface tables and adds an Rx and a Tx sensor (Mbps) for the interfaces that are up (at most 24), with 64-bit counters where the device has them. Counter wrap and a device restart are handled.
- **Charts:** a sensor's history as a line chart, from 5 minutes to 1 month. Samples are stored in SQLite and removed after 7 days (`raw_retention_days` in `heron.json`).
- **Trap console:** listens on UDP 1162 (the port can be changed, or the listener switched off, in Settings; applied at the next start). Stores v1 and v2c traps and informs; v3 ones are decoded with the saved v3 credentials. Shows the newest 200 with source, OID, severity for the standard traps (coldStart, warmStart, linkDown, linkUp, authenticationFailure) and their varbinds, with a search box.
- **OID walk (MIBs view):** walks a subtree of a saved device with GETNEXT, up to 100 results, from a typed OID or a list of standard shortcuts.
- **Storage:** passwords and community strings are encrypted with Windows DPAPI before they go into the database.
- **Light and dark theme**, remembered.

## Not built yet

- **Alerts:** the Alerts view (active alerts, rules, notification channels) is always empty. No rules, thresholds or notifications exist; "+ New Rule" and "Snooze 1h" do nothing.
- **MIB files:** none are loaded. The "MIB Tree" is a fixed list of shortcuts, and names are shown only for a dozen standard OIDs. There is no BulkWalk.
- **Discovery:** no subnet scan. Devices are added one at a time; only interfaces are discovered.
- **Settings:** only the trap listener (on/off, port) is saved. Poll interval, concurrent polls, retention, tray, toast and rollup options in the dialog have no effect. There are no rollups, backups, tray icon or toasts.
- **Devices** can't be edited or removed from the window, sensors other than interface Rx/Tx can't be added, and saved credentials can't be removed.
- **Status** is only `ok` or `down`: nothing sets `warn` or `crit`.
- **Informs** are recorded but not acknowledged, so the sender may repeat them.

## Requirements

- Windows 10 or 11 (64-bit) with the WebView2 runtime
- To build: Rust (stable), Node.js with npm, and PowerShell 7 for the publish script

## Run, test, build

```powershell
cargo test --workspace                 # the libraries and the update code
cd tauri-app; npm install
cargo test --manifest-path src-tauri/Cargo.toml   # the app's own tests
npm test                               # the update panel
npm run dev                            # run it
pwsh ../scripts/publish-win-x64.ps1    # dist/heron.exe
```

The tests cover counter math, trap text handling, About and the update code. Nothing tests polling against a device.

## Layout

| Path | What |
| --- | --- |
| `core/` | Models and counter math |
| `snmp/` | SNMP requests, the poll loop, walks, interface discovery, the trap listener |
| `mib/` | Names for a few standard OIDs |
| `alerting/` | Alert states only, used by nothing yet |
| `storage/` | SQLite, the settings file, encryption of saved credentials |
| `tauri-app/` | The window: Tauri 2 shell (`src-tauri/`) and plain HTML/CSS/JS (`ui/`) |
| `update/` | Self-update: finds the newest release, checks its signature, swaps the exe, restarts |
| `scripts/publish-win-x64.ps1` | Builds the release exe into `dist/` |
| `assets/` | The icon |

## Updates

Updates itself from its GitHub releases (About, in the title bar): checks every week, every month or never, and installs on a click or by itself. Only downloads signed by the author are installed.

Source and releases: https://github.com/builtwithrust/heron

## Releases

Download the newest from [Releases](https://github.com/builtwithrust/heron/releases/latest): unpack the zip into a folder of its own and start `heron.exe`.

Releases are made by the workflow in `.github/workflows/build.yml`, not by hand: it runs the tests, builds the exe, zips and signs it (`scripts/package.py`), and publishes it when the version in `Cargo.toml` has no release yet.

## License

MIT
