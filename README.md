# tATA — the Anti Theft Auto

A car anti-theft and GPS/GSM tracking firmware written in `#![no_std]` Rust for a **Raspberry Pi Pico (RP2040, default) or Pico 2 (RP2350)** paired with a **[Waveshare Pico-SIM868 GSM/GPRS/GNSS](https://www.waveshare.com/wiki/Pico-SIM868-GSM/GPRS/GNSS)** module.

[![tATA video](https://img.youtube.com/vi/vHlMRs05CKg/0.jpg)](https://www.youtube.com/watch?v=vHlMRs05CKg)

^ demo of the original Android version.

## Features

- **Location tracking** — On-demand and periodic location fixes using GNSS (GPS/GLONASS), falling back to raw GSM serving/neighbor cell tower info (`AT+CENG`) when GPS has no fix—requiring **zero mobile data** on the tracker SIM. The companion Android app resolves those cell towers automatically via [beaconDB](https://beacondb.net/), and human SMS users can resolve them with [scripts/cell_locate.py](scripts/cell_locate.py).
- **Parking & theft detection** — Detects when the car stays stationary for 25 minutes (or set manually via SMS), refines parking accuracy as better fixes arrive, and alerts by SMS + phone call if the car leaves the zone.
- **Ignition-on detection (`bootcall`)** — Optionally calls the configured alert phone number on boot. When the Pico is wired to charge only while the car's ignition is on, applying charge power reboots the Pico and triggers the boot call.
- **Microphone monitoring** — Auto-answers calls from the paired phone number (rejecting unknown callers), and can call you back on demand.
- **Low battery alerts** — Sends an SMS alert when battery charge drops below 25% (rate-limited to once every 3 hours).
- **Remote configuration & persistence** — Runtime configuration via SMS stored in internal flash alongside device status (location, park zone, battery state).
- **Companion Android app** — Modern Kotlin / Jetpack Compose / MapLibre app in `app/` supporting multiple tracker devices over URL-safe Base64 Protobuf SMS (`$Tata/...`), with a remote device configuration editor and no Google Maps API key required.

> The legacy Android app (*Watcher SMS*, 2014–2018) and its custom text serializer are preserved on the [`old-android-app`](https://github.com/tomicooler/tATA/tree/old-android-app) branch. An earlier C++ prototype with basic SIM868 interfacing is preserved on the [cpp-backup](https://github.com/tomicooler/tATA/tree/cpp-backup) branch.

## How It Works

```mermaid
flowchart LR
    Phone["Owner Phone / tATA App"] <-->|"SMS commands & replies / Voice calls"| Net["GSM Network"]
    Net <--> Modem["Pico-SIM868 (GSM/GPRS/GNSS)"]
    Sats["GNSS Satellites"] --> Modem
    Modem <-->|"UART0 (AT & URCs) + GP14 PWRKEY"| Pico["Raspberry Pi Pico (RP2040/RP2350)"]
    Pico <-->|"64 KiB MapStorage (postcard)"| Flash["Internal Flash (last 64 KiB)"]
```

1. **Boot & initialization**
   - Loads `Configuration` and `DeviceStatus` from the last 64 KiB of flash (`0x101F0000..0x10200000` on Pico 1, `0x103F0000..0x10400000` on Pico 2; saves defaults on first boot or schema mismatch).
   - Starts the hardware watchdog (6 s timeout, fed every 2 s).
   - Probes the SIM868 with `AT` (calling the `GP14` `PWRKEY` power-on sequence only if unresponsive), locks baud rate to `115200`, ensures full RF (`AT+CFUN=1`), waits for SIM readiness (`AT+CPIN?`), and waits for voice/SMS registration (`AT+CREG?`).
   - Initializes call audio/CLIP, UCS2 SMS mode, syncs the board clock (RTC on RP2040, AON timer on RP2350) from the SIM868 cellular/NITZ clock (`AT+CCLK?`, also updated by subsequent GPS fixes and incoming SMS timestamps), and optionally calls the paired phone (`bootcall`).
2. **Main event loop**
   - **Periodic RTC alarm** (interval from `checksecs`): when `service` is enabled, checks battery level and runs a location refresh (GPS first, recording serving/neighbor GSM cells via `AT+CENG` if GPS has no fix), updating parking/theft state and persisting status to flash.
   - **Incoming SMS (`+CMTI`)**: parses `$Tata/<base64url>` (Protobuf commands from the Android app) or `$tATA/...` (human-readable commands), authenticates with the password, executes actions, persists changes, and replies by SMS.
   - **Incoming call (`+CLIP`)**: auto-answers after 2 s if the caller matches the configured `phone`; otherwise hangs up immediately.

## Default Configuration

On first boot (blank flash), tATA saves these default settings:

| SMS key | Description | Default | Valid values |
| :--- | :--- | :--- | :--- |
| `phone` | Paired alert/caller phone number | *(empty)* | Empty (disables outgoing alerts/calls and call auto-answer), or `+` (optional) + digits, max 30 chars |
| `pass` | Password for all SMS commands | `12345` | Non-empty, no `/`, max 30 chars |
| `dbg` | Send machine SMS on park/update/theft events | `on` | `on` / `off` |
| `polls` | Max GPS polling attempts per refresh (~1 s each) | `60` | `1..=300` |
| `checksecs` | Periodic check interval (seconds) | `900` | `60..=86400` (1 min – 24 hours) |
| `bat` | Send low battery SMS alerts (< 25%) | `on` | `on` / `off` |
| `bootcall` | Call paired phone after boot | `on` | `on` / `off` |
| `keepsms` | Target number of SMS messages to keep | `20` | `1..=100` |

> **SIM & empty alert number:** Disable the PIN lock on the SIM card before inserting it into the Pico-SIM868. Leaving `phone` empty is a valid state: boot calls, theft calls, low-battery/debug alerts, and auto-answering incoming calls stay disabled until an alert phone number is configured, while SMS commands still work and reply to the sender.

> **Tip — Car ignition-on detection:** The **call after boot** (`bootcall`) feature can be used to detect when the car's ignition is turned on. If the Pico is powered/charged from a switched 12 V / USB outlet that only supplies power while the ignition is on, starting to charge reboots the Pico and automatically triggers the boot call to your configured alert phone number. To avoid getting billed on the tracker SIM when you decline or miss a boot call, disable voicemail and on-device auto-answering features on your phone (for example, on Google Pixel: **Phone → Settings → Take a Message → Off**).

Configuration and device status persist across reboots and normal reflashes in the last 64 KiB of flash. Performing a full-chip erase resets everything back to defaults.

## tATA Android App

The `app/` directory contains the companion Android app (*tATA*, Kotlin / Jetpack Compose / MapLibre), which communicates with the Pico firmware using compact versioned Protobuf SMS messages (`$Tata/<base64url>`, defined in [proto/tata.proto](proto/tata.proto)).

### App Features

- **Multi-device support** — Manage up to 5 tracker devices (each with a unique name, tracker SIM phone number, SMS password, and independent map/config state). Switch between trackers from the top dropdown selector, and tap **+** on the selector to add, edit, or delete devices (with a Contacts picker for phone numbers).
- **Interactive MapLibre map** — Opens zoomed to a ~5 km radius around the phone's current location with a live blue location dot, a GPS recenter button, and a light/dark map theme switcher (OpenFreeMap *Liberty* / *Dark* styles, no API key required).
- **Explicit user control (no surprise SMS costs)** — Opening the app or switching devices never sends an SMS automatically; commands are sent only when you press a button (Service toggle, Park toggle, Refresh location, Request callback, or Device configuration actions).
- **Voice calls & navigation** — Dedicated buttons on the map screen to navigate to the car, center on the car or park zone, request a callback from the tracker via SMS, or place a direct phone call to the tracker SIM.
- **Remote device configuration** — Load and update all tracker settings over SMS from the **Device configuration** screen. When the tracker's **Alert Phone Number** is empty, the app tries to pre-fill the phone's main SIM number and notes that it is not yet saved to the tracker device.
- **Background alerts & cell-tower fallback** — Incoming `$Tata/...` status SMS messages from any configured tracker update its cached state and post a per-device notification when the app is in the background; tapping the notification opens the app directly to that device. When a status reply contains `AT+CENG` cell towers (no GPS fix), the app automatically resolves an approximate location via [beaconDB](https://beacondb.net/) using the phone's internet connection and labels it `(cell)` on the map.

### Building & Installing the Android App

Prerequisites:
- **JDK 17 or 21** (set as default or via `JAVA_HOME`)
- **Android SDK** (`android-36`, `build-tools 36.0.0`), exposed via `ANDROID_HOME` or `app/local.properties` (`sdk.dir=/path/to/Android/Sdk`)

Building and testing:

```shell
cd app

# run unit tests (includes shared Protobuf golden-vector tests)
ANDROID_HOME="$HOME/Android/Sdk" ./gradlew testDebugUnitTest

# build debug APK
ANDROID_HOME="$HOME/Android/Sdk" ./gradlew assembleDebug
# output: app/app/build/outputs/apk/debug/app-debug.apk
```

Installing on a phone:

```shell
# recommended: install via adb (bypasses Android 13+ restricted settings)
adb install -r app/app/build/outputs/apk/debug/app-debug.apk
```

If sideloading the APK file directly (browser / file manager) on **Android 13+**:
1. Install `app-debug.apk` (allowing unknown apps for that installer).
2. Open **Settings → Apps → tATA → ⋮ → Allow restricted settings**.
3. Open **tATA**, tap **+** on the top device selector, and tap **Grant** to allow SMS, location, and notification permissions.
4. Add a tracker device (name, tracker SIM phone number, and SMS command password), then optionally open **Configure … (SMS)** to load/set the tracker's **Alert Phone Number** and other device settings.

## Human-Readable SMS Configuration & Interaction

You can also configure and control the Pico directly from any phone using plain-text `$tATA/...` SMS messages—no Android app required.

### Changing Configuration via SMS

Format (trailing `/` is optional):

```text
$tATA/config/<current_password>/<key>:<value>/<key>:<value>/...
```

- You only need to include the keys you want to change.
- Updates are **atomic**: if any key is unknown or out of range, nothing is changed and tATA replies with `Config error: <reason>`.
- On success, tATA saves the new configuration to flash and replies with the **full configuration (without the password)**.
- Wrong passwords are ignored silently.

**Recommended first SMS** (set your own alert phone number and password):

```text
$tATA/config/12345/phone:+36309998877/pass:54321/
```

**More examples:**

```text
$tATA/config/54321/dbg:off/polls:15/checksecs:300/bat:off/bootcall:off/keepsms:10
$tATA/config/54321/phone:/   # clears the alert phone number
$tATA/config/54321/phone:+36309998877/pass:54321/dbg:on/polls:60/checksecs:900/bat:on/bootcall:on/keepsms:20/
```

**Example confirmation reply:**

```text
phone:+36309998877
dbg:on
polls:60
checksecs:900
bat:on
bootcall:on
keepsms:20
service:on
```

### Operational SMS Commands

All human-readable operational commands use the format `$tATA/<command>/<password>`:

| SMS | Action |
| :--- | :--- |
| `$tATA/location/<password>` | Refreshes battery + location and replies with a Google Maps link, accuracy, battery %, timestamp, and park distance (or `Cells: ...` from `AT+CENG` if GPS has no fix) |
| `$tATA/call/<password>` | Calls the sender back (up to 5 minutes) for microphone monitoring |
| `$tATA/park on/<password>` | Sets the current location as the parked zone (minimum 150 m radius) |
| `$tATA/park off/<password>` | Clears the parked zone |
| `$tATA/service on/<password>` | Enables periodic background battery/location checks (persisted) |
| `$tATA/service off/<password>` | Disables periodic background checks (manual `$tATA/location` still works; persisted) |

### Resolving Cell-Tower SMS Replies (No GPS Fix)

When GPS cannot get a fix (for example in an underground garage), `$tATA/location/<password>` replies with the serving and strongest neighboring GSM cells in `<mcc>-<mnc>-<lac>-<cellid>@<dbm>` format (plus the last known GPS link if it fits in 160 chars):

```text
No GPS fix
Cells: 216-30-6699-15437@-73,216-30-6699-15438@-81
Bat: 85%, Service: on
Last: https://maps.google.com/?q=46.7624859,18.6304591
```

Paste the `Cells: ...` line (or the whole SMS) into [scripts/cell_locate.py](scripts/cell_locate.py) (uses Python 3 stdlib only and queries the free, no-API-key [beaconDB](https://beacondb.net/) API):

```shell
python3 scripts/cell_locate.py "Cells: 216-30-6699-15437@-73,216-30-6699-15438@-81"

# optional fallback using a free OpenCelliD API key:
python3 scripts/cell_locate.py --opencellid-key YOUR_KEY "Cells: 216-30-6699-15437@-73"
```

## Known Limitations

- **Why `AT+CLBS` (SIMCom built-in GSM location) is not used:** SIM868's `AT+CLBS` command talks over a proprietary TCP protocol to SIMCom's free `lbs-simcom.com:3002` backend, which is unreliable outside China and consistently returns backend errors (`+CLBS: 1` *Location Failed* / `+CLBS: 7` *Other Error*) even on a working GPRS bearer. In addition, the SIM868's built-in SSL stack (`AT+HTTPSSL=1`) cannot reliably negotiate modern TLS 1.2/1.3 + SNI handshakes directly with public HTTPS geolocation APIs such as beaconDB or OpenCelliD. Instead, tATA queries raw serving/neighbor cell IDs locally via `AT+CENG` (requiring **no APN or mobile data** on the tracker SIM) and resolves them on the Android app or via [scripts/cell_locate.py](scripts/cell_locate.py).
- Because the Pico does not resolve `AT+CENG` cell IDs to coordinates on-device, automatic parking/theft detection relies on GPS fixes (plus `bootcall` for ignition-on alerts).
- On Android 13+, sideloaded APKs must enable *Allow restricted settings* in *App info* before granting SMS permissions.

## Project Structure

- `proto/tata.proto` — Shared Protobuf wire schema for firmware and Android app (`$Tata/<base64url_nopad>`).
- `pico/` — Active Rust firmware workspace:
  - `pico/app/` (`tATA-pico`) — RP2040/RP2350 binary (`embassy-rp`, `embassy-executor`, `embassy-usb`, `atat`, `sequential-storage`, `defmt`).
  - `pico/pico-lib/` — `#![no_std]` library containing SIM868 AT drivers (`AT+CENG`, GNSS, SMS, calls), URC definitions, UCS2 SMS encoding, Protobuf protocol (`protocol.rs`), persistence (`store.rs`), and `Service` business logic.
- `app/` — Kotlin / Jetpack Compose / MapLibre Android companion app (*tATA*, sideloaded APK, requires JDK 17–21 to build). See the `old-android-app` branch for the legacy Java/Google Maps app.
- `scripts/` — Helper utilities, including [scripts/cell_locate.py](scripts/cell_locate.py) for resolving human-readable `Cells: ...` SMS replies via beaconDB / OpenCelliD.
- `docs/` — Helper script (`download-pdfs.sh`) to fetch SIM800/SIM868 reference PDFs (gitignored via `docs/.gitignore`).

## Documentation

Download the SIM800/SIM868 reference manuals and application notes into `docs/` with:

```shell
make init-docs
```

This runs [docs/download-pdfs.sh](docs/download-pdfs.sh), which fetches the AT command manual, GSM location application note, GNSS application note, and hardware design PDFs from Waveshare (skipping files that already exist). See also [pico/README.md](pico/README.md) for direct links and AT command notes.

## Development

Building and flashing the pico app:

```shell
cd pico/app

# Pico 1 (RP2040, default)
cargo build
cargo run
probe-rs attach --chip RP2040 ../target/thumbv6m-none-eabi/debug/tATA-pico

# full flash erase on Pico 1 (wipes firmware + stored config/status; resets to defaults on next boot)
# Note: power-cycle the Pico while holding BOOTSEL first so the 6 s hardware watchdog stays off during erase
probe-rs erase --chip RP2040
cargo run

# Pico 2 (RP2350)
cargo build --target thumbv8m.main-none-eabihf --no-default-features --features rp2350
cargo run --target thumbv8m.main-none-eabihf --no-default-features --features rp2350
probe-rs attach --chip RP2350 ../target/thumbv8m.main-none-eabihf/debug/tATA-pico

# full flash erase on Pico 2 (wipes firmware + stored config/status; resets to defaults on next boot)
# Note: power-cycle the Pico while holding BOOTSEL first so the 6 s hardware watchdog stays off during erase
probe-rs erase --chip RP2350
cargo run --target thumbv8m.main-none-eabihf --no-default-features --features rp2350
```

Running the tests, etc:

```shell
cd pico/pico-lib

# run the tests
cargo test

# analyze
cargo check

# run a specific test case
RUST_BACKTRACE=1 cargo test test_call_number -- --nocapture

# format check (from pico/)
cd .. && cargo fmt --check
```

### Reading Firmware Logs (RTT + USB CDC)

The firmware mirrors all `defmt` log frames simultaneously to **SEGGER RTT** (for `probe-rs`) and a **USB CDC-ACM** serial port (`/dev/ttyACM0` on Linux), so both work out of the box without rebuilding:

- **Via debug probe (SWD / RTT):**

  ```shell
  cd pico/app
  probe-rs attach --chip RP2040 ../target/thumbv6m-none-eabi/debug/tATA-pico
  # or for Pico 2 (RP2350):
  probe-rs attach --chip RP2350 ../target/thumbv8m.main-none-eabihf/debug/tATA-pico
  ```

- **Via the Pico's own USB port (no debug probe required):**

  Install `defmt-print` once (`cargo install defmt-print`), plug the Pico directly into USB, and decode `/dev/ttyACM0` against the matching ELF binary:

  ```shell
  cd pico/app
  # Pico 1 (RP2040)
  defmt-print -e ../target/thumbv6m-none-eabi/debug/tATA-pico serial --path /dev/ttyACM0

  # Pico 2 (RP2350)
  defmt-print -e ../target/thumbv8m.main-none-eabihf/debug/tATA-pico serial --path /dev/ttyACM0
  ```

> **Hardware tip — Unshielded debug probe vs. GSM antenna:** GSM 900/1800 MHz transmit bursts (during network registration, SMS, GPRS, or voice calls) draw high peak currents and radiate strong RF. If the GSM antenna is placed right next to the Pico or unshielded SWD debug probe jumper wires, RF coupling can cause SWD probe disconnects, spurious resets, or `HardFault` crashes. Keep the GSM antenna physically separated from the Pico and debug wiring — or disconnect the debug probe altogether and read live logs over USB CDC (`/dev/ttyACM0`) instead.
