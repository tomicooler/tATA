# tATA — the Anti Theft Auto

A car anti-theft and GPS/GSM tracking firmware written in `#![no_std]` Rust for a **Raspberry Pi Pico (RP2040, default) or Pico 2 (RP2350)** paired with a **[Waveshare Pico-SIM868 GSM/GPRS/GNSS](https://www.waveshare.com/wiki/Pico-SIM868-GSM/GPRS/GNSS)** module.

[![tATA video](https://img.youtube.com/vi/vHlMRs05CKg/0.jpg)](https://www.youtube.com/watch?v=vHlMRs05CKg)

^ demo of the original Android version.

## Features

- **Location tracking** — On-demand and periodic location fixes using GNSS (GPS/GLONASS), falling back to GSM base-station positioning (`AT+CLBS`) when GPS has no fix and an APN is configured.
- **Parking & theft detection** — Detects when the car stays stationary for 25 minutes (or set manually via SMS), refines parking accuracy as better fixes arrive, and alerts by SMS + phone call if the car leaves the zone.
- **Microphone monitoring** — Auto-answers calls from the paired phone number (rejecting unknown callers), and can call you back on demand.
- **Low battery alerts** — Sends an SMS alert when battery charge drops below 25% (rate-limited to once every 3 hours).
- **Remote configuration & persistence** — Runtime configuration via SMS stored in RP2040 internal flash alongside device status (location, park zone, battery state).
- **Companion Android app** — Modern Kotlin / Jetpack Compose / MapLibre app in `app/` communicating over URL-safe Base64 Protobuf SMS (`$Tata/...`), with a remote device configuration editor and no Google Maps API key required.

> The legacy Android app (*Watcher SMS*, 2014–2018) and its custom text serializer are preserved on the [`old-android-app`](https://github.com/tomicooler/tATA/tree/old-android-app) branch. An earlier C++ prototype with basic SIM868 interfacing is preserved on the [cpp-backup](https://github.com/tomicooler/tATA/tree/cpp-backup) branch.

## How It Works

```mermaid
flowchart LR
    Phone["Owner Phone / tATA App"] <-->|"SMS commands & replies / Voice calls"| Net["GSM Network"]
    Net <--> Modem["Pico-SIM868 (GSM/GPRS/GNSS)"]
    Sats["GNSS Satellites"] --> Modem
    Modem <-->|"UART0 (AT & URCs) + GP14 PWRKEY"| Pico["Raspberry Pi Pico (RP2040)"]
    Pico <-->|"64 KiB MapStorage (postcard)"| Flash["Internal Flash (last 64 KiB)"]
```

1. **Boot & initialization**
   - Loads `Configuration` and `DeviceStatus` from the last 64 KiB of flash (`0x101F0000..0x10200000` on Pico 1, `0x103F0000..0x10400000` on Pico 2; saves defaults on first boot or schema mismatch).
   - Starts the hardware watchdog (6 s timeout, fed every 2 s).
   - Probes the SIM868 with `AT` (calling the `GP14` `PWRKEY` power-on sequence only if unresponsive), locks baud rate to `115200`, ensures full RF (`AT+CFUN=1`), waits for SIM readiness (`AT+CPIN?`), and waits for voice/SMS registration (`AT+CREG?`).
   - Initializes call audio/CLIP, UCS2 SMS mode, syncs the board clock (RTC on RP2040, AON timer on RP2350) from GNSS time, and optionally calls the paired phone (`bootcall`).
2. **Main event loop**
   - **Periodic RTC alarm** (interval from `checksecs`): when `service` is enabled, checks battery level and runs a location refresh (GPS first, GSM fallback if an APN is set), updating parking/theft state and persisting status to flash.
   - **Incoming SMS (`+CMTI`)**: parses `$Tata/<base64url>` (Protobuf commands from the Android app) or `$tATA/...` (human-readable commands), authenticates with the password, executes actions, persists changes, and replies by SMS.
   - **Incoming call (`+CLIP`)**: auto-answers after 2 s if the caller matches the configured `phone`; otherwise hangs up immediately.

## First-Time Setup & Configuration

On first boot (blank flash), tATA saves these default settings:

| SMS key | Description | Default | Valid values |
| :--- | :--- | :--- | :--- |
| `phone` | Paired alert/caller phone number | *(empty)* | Empty (disables outgoing alerts/calls and call auto-answer), or `+` (optional) + digits, max 30 chars |
| `pass` | Password for all SMS commands | `12345` | Non-empty, no `/`, max 30 chars |
| `apn` | Cellular APN for GSM location fallback | `online` | Max 50 chars (empty disables GSM fallback) |
| `dbg` | Send machine SMS on park/update/theft events | `on` | `on` / `off` |
| `polls` | Max GPS/GSM polling attempts per refresh | `10` | `1..=60` |
| `checksecs` | Periodic check interval (seconds) | `900` | `60..=3540` (1–59 minutes) |
| `bat` | Send low battery SMS alerts (< 25%) | `on` | `on` / `off` |
| `bootcall` | Call paired phone after boot | `on` | `on` / `off` |
| `keepsms` | Target number of SMS messages to keep | `20` | `1..=100` |

> Disable the PIN lock on the SIM card before inserting it into the Pico-SIM868. Leaving `phone` empty is valid: boot calls, theft calls, low-battery/debug alerts, and auto-answering incoming calls stay disabled until an alert phone number is configured, while SMS commands still work and reply to the sender.

### Changing Configuration via SMS

Format (trailing `/` is optional):

```text
$tATA/config/<current_password>/<key>:<value>/<key>:<value>/...
```

- You only need to include the keys you want to change.
- Updates are **atomic**: if any key is unknown or out of range, nothing is changed and tATA replies with `Config error: <reason>`.
- On success, tATA saves the new configuration to flash and replies with the **full configuration (without the password)**.
- Wrong passwords are ignored silently.

**Recommended first SMS** (set your own phone number, password, and carrier APN):

```text
$tATA/config/12345/phone:+36309998877/pass:54321/apn:internet/
```

**More examples:**

```text
$tATA/config/54321/dbg:off/polls:15/checksecs:300/bat:off/bootcall:off/keepsms:10
$tATA/config/54321/phone:+36309998877/pass:54321/apn:online/dbg:on/polls:10/checksecs:900/bat:on/bootcall:on/keepsms:20/
```

**Example confirmation reply:**

```text
phone:+36309998877
apn:internet
dbg:on
polls:10
checksecs:900
bat:on
bootcall:on
keepsms:20
service:on
```

Configuration and device status persist across reboots and normal reflashes in the last 64 KiB of flash. Performing a full-chip erase resets everything back to defaults.

## SMS Commands

All operational commands use the format `<prefix>/<command>/<password>`:

| SMS | Action |
| :--- | :--- |
| `$tATA/location/<password>` | Refreshes battery + location and replies with a Google Maps link, accuracy, battery %, timestamp, and park distance |
| `$tATA/call/<password>` | Calls the sender back (up to 5 minutes) for microphone monitoring |
| `$tATA/park on/<password>` | Sets the current location as the parked zone (minimum 150 m radius) |
| `$tATA/park off/<password>` | Clears the parked zone |
| `$tATA/service on/<password>` | Enables periodic background battery/location checks (persisted) |
| `$tATA/service off/<password>` | Disables periodic background checks (manual `$tATA/location` still works; persisted) |
| `$Tata/<base64url>` | Versioned Protobuf command ([proto/tata.proto](proto/tata.proto)) used by the Android app (`refresh`, `call`, `set_park`, `set_service`, `get_config`, `set_config`) |

## Known Limitations

- During an active voice call, periodic refreshes skip GSM GPRS fallback (GPS only) until the call ends.
- On Android 13+, sideloaded APKs must enable *Allow restricted settings* in *App info* before granting SMS permissions.

## Project Structure

- `proto/tata.proto` — Shared Protobuf wire schema for firmware and Android app (`$Tata/<base64url_nopad>`).
- `pico/` — Active Rust firmware workspace:
  - `pico/app/` (`tATA-pico`) — RP2040/RP2350 binary (`embassy-rp`, `embassy-executor`, `atat`, `sequential-storage`, `defmt`).
  - `pico/pico-lib/` — `#![no_std]` library containing SIM868 AT drivers, URC definitions, UCS2 SMS encoding, Protobuf protocol (`protocol.rs`), persistence (`store.rs`), and `Service` business logic.
- `app/` — Kotlin / Jetpack Compose / MapLibre Android companion app (*tATA*, sideloaded APK, requires JDK 17–21 to build). See the `old-android-app` branch for the legacy Java/Google Maps app.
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
probe-rs erase --chip RP2040
cargo run

# Pico 2 (RP2350)
cargo build --target thumbv8m.main-none-eabihf --no-default-features --features rp2350
cargo run --target thumbv8m.main-none-eabihf --no-default-features --features rp2350
probe-rs attach --chip RP2350 ../target/thumbv8m.main-none-eabihf/debug/tATA-pico

# full flash erase on Pico 2 (wipes firmware + stored config/status; resets to defaults on next boot)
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

Reading the logs:

```shell
minicom -b 115200 -o -D /dev/serial0 # for uart
minicom -b 115200 -o -D /dev/ttyACM0 # for usb
```

### Android App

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
4. Add a tracker device (name, tracker SIM phone number, and SMS command password), then optionally open **Configure … (SMS)** to set the tracker's **Alert Phone Number** and other device settings.
