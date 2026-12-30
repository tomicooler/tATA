# tATA — the Anti Theft Auto

A car anti-theft and GPS/GSM tracking system written in `#![no_std]` Rust for a **Raspberry Pi Pico (RP2040, default) or Pico 2 (RP2350)** paired with a **[Waveshare Pico-SIM868 GSM/GPRS/GNSS](https://www.waveshare.com/wiki/Pico-SIM868-GSM/GPRS/GNSS)** module, with a modern Kotlin / Jetpack Compose / MapLibre Android companion app.

[![tATA video](https://img.youtube.com/vi/vHlMRs05CKg/0.jpg)](https://www.youtube.com/watch?v=vHlMRs05CKg)

^ demo of the original Android version.

## Features

- **Location tracking (zero SIM mobile data)** — On-demand and periodic GNSS (GPS/GLONASS) fixes, falling back to raw GSM serving/neighbor cell tower info (`AT+CENG`) when GPS has no fix. The Android app resolves cell towers automatically via [beaconDB](https://beacondb.net/), and human SMS users can resolve them with [scripts/cell_locate.py](scripts/cell_locate.py).
- **Parking & theft detection** — Detects when the car stays stationary for 25 minutes (or set manually), refines parking accuracy as better fixes arrive, and alerts by SMS + phone call if the car leaves the zone.
- **Ignition-on detection (`powercall`)** — Optionally calls your alert phone number on boot and whenever USB charging starts (e.g. wired to a switched car ignition outlet).
- **Microphone monitoring** — Auto-answers calls from the configured alert number (rejecting unknown/withheld callers) and calls you back on demand.
- **Low battery alerts** — Rate-limited SMS alerts when battery charge drops below 25% (gated on a validly synced clock to prevent reboot-loop spam).
- **Remote configuration & persistence** — Runtime settings and status stored in internal flash across reboots and normal reflashes; configurable via both the Android app (`$Tata/...`) and plain-text SMS (`$tATA/...`).
- **Companion Android app** — Multi-device (up to 5 trackers), MapLibre light/dark map with blue car accuracy circle, green park zone circle, live phone location dot, Contacts picker, and zero automatic SMS costs on app open.

> The legacy Android app (*Watcher SMS*, 2014–2018) is preserved on the [`old-android-app`](https://github.com/tomicooler/tATA/tree/old-android-app) branch. An earlier C++ prototype is preserved on the [`cpp-backup`](https://github.com/tomicooler/tATA/tree/cpp-backup) branch.

## System Overview

```mermaid
flowchart LR
    Phone["Owner Phone / tATA App"] <-->|"SMS commands & replies / Voice calls"| Net["GSM Network"]
    Phone <-->|"Cell tower lookup (HTTPS)"| BeaconDB["beaconDB"]
    Net <--> Modem["Pico-SIM868 (GSM/GNSS)"]
    Sats["GNSS Satellites"] --> Modem
    Modem <-->|"UART0 (AT & URCs) + GP14 PWRKEY"| Pico["Raspberry Pi Pico (RP2040/RP2350)"]
    Pico <-->|"64 KiB MapStorage (postcard)"| Flash["Internal Flash (last 64 KiB)"]
```

## Documentation

| Guide | What it covers |
| :--- | :--- |
| **[Dev Environment Setup](docs/setup-dev-env.md)** | Setting up Arch Linux build dependencies from scratch (Rust, `protoc`, `probe-rs`, `picotool`, JDK 21, Android SDK) and building reproducible Android `.apk` and Pico `.uf2` artifacts via Docker (`docker/build.sh`) |
| **[Install & Build Guide](docs/install-guide.md)** | Hardware requirements, building & flashing Pico 1 (RP2040) / Pico 2 (RP2350), reading RTT & USB CDC logs (`/dev/ttyACM0`), building & installing the Android APK, running tests |
| **[User Guide](docs/user-guide.md)** | SIM prep, default configuration, ignition-on `powercall` tips, setup & daily use with the **tATA Android app** and **Human-Readable SMS API**, resolving `Cells: ...` replies with `scripts/cell_locate.py`, known limitations |
| **[Pico Firmware Architecture](docs/architecture-pico.md)** | `#![no_std]` Embassy task graph, hardware pinout & memory map, `ReliableUartTx`, dual RTT + USB CDC `defmt` logger, low-power optimizations, `FlashStore`, `BoardClock`, cellular/NITZ clock sync, parking/theft logic, host testing |
| **[Pico Hardware Test Plan](docs/pico-test-plan.md)** | Checklist-style manual test execution plan for validating boot, SMS/call wake from sleep, USB hot-plug, GPS/cell fallback, parking/theft alerts, and battery soak on real hardware |
| **[Android App Architecture](docs/architecture-android.md)** | Kotlin/Compose/MapLibre structure, multi-device DataStore schema, `$Tata/...` Protobuf SMS pipeline, `BeaconDbClient`, map accuracy/location layers, permissions & unit tests |
| **[3D-Printable Case Blueprint](case/blueprint.md)** | Enclosure dimensions, internal bay & cable-routing layout, 90° GSM antenna & SMA bulkhead placement, PETG/ASA print settings, BOM, and assembly instructions |

## Project Structure

- `proto/tata.proto` — Shared Protobuf v3 wire schema for firmware and Android app (`$Tata/<base64url_nopad>`).
- `pico/` — Active Rust firmware workspace:
  - `pico/app/` (`tATA-pico`) — RP2040/RP2350 binary (`embassy-rp`, `embassy-executor`, `embassy-usb`, `atat`, `sequential-storage`, `defmt`).
  - `pico/pico-lib/` — `#![no_std]` library containing SIM868 AT drivers (`AT+CENG`, `AT+CLTS`/`AT+CCLK`, GNSS, SMS, calls), URC definitions, UCS2 SMS encoding, Protobuf protocol (`protocol.rs`), persistence (`store.rs`), and `Service` business logic.
- `app/` — Kotlin / Jetpack Compose / MapLibre Android companion app (*tATA*, sideloaded APK, requires JDK 17–21).
- `case/` — 3D-printable enclosure ([case/blueprint.md](case/blueprint.md), parametric [case/tata_case.scad](case/tata_case.scad), STL generator [case/generate_case.py](case/generate_case.py), and ready-to-print `.stl` files for bottom shell, lid, and optional battery spacer).
- `docker/` — Reproducible Docker build environment ([docker/Dockerfile](docker/Dockerfile)) and helper script ([docker/build.sh](docker/build.sh)) for building the Android `.apk` and RP2040/RP2350 `.uf2` images.
- `scripts/` — Helper utilities, including [scripts/cell_locate.py](scripts/cell_locate.py) for resolving human-readable `Cells: ...` SMS replies via beaconDB / OpenCelliD.
- `docs/` — Architecture, installation, and user guides, plus `download-pdfs.sh` (`make init-docs`) to fetch gitignored SIM800/SIM868 PDF manuals locally. See also [pico/README.md](pico/README.md) for direct manual links and AT notes.

## Known Limitations

- **No `AT+CLBS` / GPRS location:** SIMCom's free `lbs-simcom.com:3002` backend is unreliable (`+CLBS: 1` / `+CLBS: 7`) and SIM868's SSL stack cannot reliably negotiate modern TLS 1.2/1.3 + SNI directly. tATA instead sends raw `AT+CENG` cell IDs (requiring zero SIM data) for off-device resolution; see [User Guide — Known Limitations](docs/user-guide.md#5-known-limitations) for details.
- **On-device parking/theft detection** relies on GPS fixes (plus `powercall` for ignition-on alerts).
- **Android 13+ sideloading:** Direct APK installs require *Allow restricted settings* before granting SMS permissions (or install via `adb install`).
