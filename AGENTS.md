# AGENTS.md

## Project Overview

**tATA (the Anti Theft Auto)** is a car anti-theft/tracking project with two parts:

- **`pico/`** — Active `#![no_std]` Rust firmware for a Raspberry Pi Pico (RP2040, default) or Pico 2 (RP2350) paired with a Waveshare Pico-SIM868 GSM/GPRS/GNSS module.
- **`proto/tata.proto`** — Shared Protobuf v3 schema for `$Tata/<base64url_nopad>` SMS communication between firmware and Android app.
- **`app/`** — Modern Kotlin / Jetpack Compose / MapLibre Android companion app (*tATA*, sideload APK). The legacy Java/Google Maps app is preserved on the `old-android-app` branch.

## Repository Layout

- `pico/Cargo.toml` — Cargo workspace (`resolver = "3"`, members: `app`, `pico-lib`).
- `pico/app/` (`tATA-pico`) — RP2040/RP2350 firmware binary. Default feature is `rp2040` (`thumbv6m-none-eabi`, configured in `pico/app/.cargo/config.toml`); pass `--target thumbv8m.main-none-eabihf --no-default-features --features rp2350` for Pico 2 (RP2350A). Uses `embassy-rp`, `embassy-executor`, `embassy-time`, `embassy-sync`, `embassy-usb`, `atat`, `defmt` (dual SEGGER RTT + USB CDC-ACM logger in `pico/app/src/logger.rs`), `panic-probe`, and a 4 KiB `embedded_alloc::LlffHeap`.
- `pico/pico-lib/` — `#![no_std]` + `extern crate alloc` library containing:
  - `at.rs` — `PicoHW` hardware abstraction trait, `NoResponse`, and test mocks (`ClientMock`, `PicoMock`, `cmd_serialization_tests!`).
  - `urc.rs` — `Urc` enum of all unsolicited result codes (including `AT+CLTS=1` NITZ URCs).
  - `network.rs`, `call.rs`, `sms.rs`, `gps.rs`, `gsm.rs` (`AT+CENG` cell info), `battery.rs`, `location.rs` — SIM868 AT command structs, parsers, and async helpers.
  - `hexstr.rs` — UTF-8/UTF-16 (UCS2) hex string encoding/decoding (`UCS2HexString<N>`).
  - `protocol.rs` — Protobuf (`prost`) + URL-safe Base64 (`$Tata/<base64url_nopad>`) encoding/decoding from `proto/tata.proto`, plus human-readable `$tATA/...` command parsing and reply formatting.
  - `service.rs` — `Service`, `Configuration`, `DeviceStatus`, and SMS/call/location/parking/config business logic.
  - `store.rs` — `Store` trait, versioned `postcard` encode/decode helpers (`CONFIG_SCHEMA_VERSION`, `STATUS_SCHEMA_VERSION`), and `StoreMock` for host tests.
  - `utils.rs` — Haversine distance, GSM timestamp parsing/formatting, accuracy estimation, `send_command_logged`, and conversion helpers.
- `proto/tata.proto` — Shared Protobuf schema compiled by `pico/pico-lib/build.rs` (`prost-build`) and `app/app/build.gradle.kts` (`protobuf-gradle-plugin` + `protoc`).
- `app/` — Kotlin / Jetpack Compose / Material 3 / MapLibre / DataStore Android app (`compileSdk 36`, `minSdk 26`, JDK 17–21).
- `scripts/` — Helper utilities, including `scripts/cell_locate.py` (Python 3 stdlib, resolves `Cells: ...` SMS replies via beaconDB / OpenCelliD).
- `docs/` — Project documentation and SIMCom PDF downloader:
  - `docs/architecture-pico.md` — Pico firmware architecture, tasks, hardware map, logger, storage, clock sync, and state machine.
  - `docs/architecture-android.md` — Android companion app architecture, DataStore schema, SMS/beaconDB pipeline, MapLibre layers, and tests.
  - `docs/user-guide.md` — Setup and operation via the Android app and Human-Readable SMS API, defaults, and known limitations.
  - `docs/install-guide.md` — Building, flashing, log capture (RTT + USB CDC), Android APK build/install, and test commands.
  - `docs/download-pdfs.sh` (run via `make init-docs`) to fetch gitignored SIM800/SIM868 PDFs locally (`SIM800_Series_AT_Command_Manual_V1.11.pdf`, `SIM800_Series_GSM_Location_Application_Note_V1.03.pdf`, `SIM868_Series_GNSS_Application_Note_V1.02.pdf`, `SIM868_Series_Hardware_Design_V1.07.pdf`). Additional doc links live in `pico/README.md`.

## Build, Test, and Format Commands

All Rust crates use **Rust edition 2024**. `rust-toolchain.toml` configures components `rustfmt`, `rustc-dev`, and targets `thumbv6m-none-eabi`, `thumbv8m.main-none-eabihf`.

CI (`.github/workflows/rust.yaml`) runs these exact Rust checks:

```shell
# Build RP2040 firmware (Pico 1, default)
cd pico/app && cargo build

# Build RP2350 firmware (Pico 2)
cd pico/app && cargo build --target thumbv8m.main-none-eabihf --no-default-features --features rp2350

# Run unit and async tests on the host
cd pico/pico-lib && cargo test

# Check formatting across the pico workspace
cd pico && cargo fmt --check
```

Android companion app checks (requires JDK 17–21 and Android SDK `android-36`):

```shell
cd app && ANDROID_HOME="$HOME/Android/Sdk" ./gradlew testDebugUnitTest assembleDebug
```

Useful extras:

```shell
# Run a single Rust test with output
cd pico/pico-lib && RUST_BACKTRACE=1 cargo test <test_name> -- --nocapture

# Flash and run on hardware via probe-rs (default runner in pico/app/.cargo/config.toml)
cd pico/app && cargo run

# Attach probe-rs RTT logs or decode USB CDC logs
probe-rs attach --chip RP2040 pico/target/thumbv6m-none-eabi/debug/tATA-pico
defmt-print -e pico/target/thumbv6m-none-eabi/debug/tATA-pico serial --path /dev/ttyACM0
```

- `pico/app/Cargo.toml` sets `test = false`, `doctest = false`, `bench = false`. Add unit and async tests in `pico/pico-lib`.

## Conventions & Architecture

### `no_std` and Memory
- Keep `pico-lib` and `pico/app` strictly `#![no_std]` (using `alloc` where needed). Gate `std` strictly behind `#[cfg(test)]`.
- Use `defmt` for logging (`#[derive(Format)]`), `libm` for floating-point math, `fasttime` for UTC timestamps, and `atat::heapless` fixed-capacity buffers for AT/URC structs.
- `pico/app` uses a 4 KiB heap (`HEAP_SIZE` in `main.rs`); avoid unnecessary heap allocations in hot paths or long-lived state.

### Hardware & AT Command Abstraction
- Write `pico-lib` async logic generically over `T: atat::asynch::AtatClient, U: crate::at::PicoHW` so it stays host-testable using `at::tests::ClientMock` and `at::tests::PicoMock`.
- Send AT commands via `utils::send_command_logged`.
- When adding AT commands, comment the corresponding SIM800/SIM868 manual section (matching existing files) and add both serialization tests (`cmd_serialization_tests!`) and response parsing tests.
- Register every expected Unsolicited Result Code in `urc::Urc` (`pico/pico-lib/src/urc.rs`); `atat` requires all URCs to be declared. Do **not** register command-reply prefixes that would collide with `atat` URC-first matching (e.g. `+CPIN`, `+CENG`).
- Incoming SMS reading uses UCS2 (UTF-16 big-endian hex) via `hexstr::UCS2HexString<N>` (`AT+CSCS="UCS2"`). Outgoing SMS temporarily switches to `AT+CSCS="IRA"` (with GSM 7-bit DCS `AT+CSMP=17,167,0,0`, up to 160 chars) and unconditionally restores `AT+CSCS="UCS2"` afterwards. SMS storage uses `AT+CPMS="MT","MT","MT"` (combined `SM` + `ME`) so pruning covers overflow messages too.
- Check the PDFs in `docs/` (when present) or the WaveShare/SIMCom links in `pico/README.md` before guessing AT command syntax, timeouts, or response formats.

### Wire Protocol (`proto/tata.proto` & `protocol.rs`)
- Incoming SMS commands:
  - `$Tata/<base64url_nopad>` — Protobuf `TataCommand` (`version = 1`, `password`, action `call | refresh | set_park | set_service | get_config | set_config`). Outgoing machine replies use `$Tata/<base64url_nopad>` Protobuf `ProtectorEvent` (`status | config | config_error`).
  - `$tATA/<command>/<password>` — human-readable commands (`location`, `call`, `park on`, `park off`, `service on`, `service off`).
  - `$tATA/config/<password>/<key>:<val>/...` — human-readable atomic config update.
- `bytes` in `pico/pico-lib/Cargo.toml` enables `extra-platforms` so `prost` builds cleanly on `thumbv6m-none-eabi` (RP2040).
- Whenever `proto/tata.proto` changes, regenerate and update the shared golden vectors in `app/app/src/test/java/com/tomicooler/tata/app/TataProtocolTest.kt` from `cargo test protocol::tests -- --nocapture`.

### Hardware Details (`pico/app/src/main.rs`)
- Pins: LED `PIN_25`, SIM868 PWRKEY `PIN_14`, UART0 TX `PIN_0` / RX `PIN_1`, ADC `PIN_26` + internal temp sensor.
- UART0 TX uses `ReliableUartTx` (1024-byte `TX_BUF`, 10 ms `UART0_IRQ` kick workaround for `embassy-rp` 0.10 PL011 TX wrap-around stall).
- Watchdog: 6000 ms timeout, fed every 2000 ms by `watchdog_task`.
- Board clock (`BoardClock`): `Rtc` (`RTC_IRQ`, full `DateTimeFilter`) on `rp2040`, `AonTimer` (`POWMAN_IRQ_TIMER`) on `rp2350`. Synced at boot via `AT+CCLK?` (NITZ / SIM868 battery-backed RTC), with GPS fixes (written back to `AT+CCLK`) and incoming SMS timestamps also keeping it synced.
- Persistent storage: last 64 KiB of flash (`STORAGE` `0x101F0000..0x10200000` in `pico/app/memory-rp2040.x`, `0x103F0000..0x10400000` in `pico/app/memory-rp2350.x`, selected in `pico/app/build.rs`) via `FlashStore` / `sequential-storage` (`MapStorage`, `postcard` versioned records for `Configuration` and `DeviceStatus`). Always bump `CONFIG_SCHEMA_VERSION` or `STATUS_SCHEMA_VERSION` in `pico/pico-lib/src/store.rs` whenever `Configuration` or `DeviceStatus` fields/types change. Default config values (empty `phone_number`, `12345`, `polls = 60` (`1..=300`), `checksecs = 900` (`60..=86400`)) are written on blank flash or schema mismatch. Empty `phone_number` is a valid state. No APN/GPRS config is used; when GPS has no fix, `AT+CENG` cell towers are sent via SMS and resolved on the Android app (beaconDB) or `scripts/cell_locate.py`.

## Documentation Maintenance

Keep the repository documentation in sync whenever you change behavior, defaults, configuration keys, wire protocol, hardware wiring, architecture, or build/install steps:

- **`docs/architecture-pico.md`** — Update for Pico firmware architecture, tasks, peripherals, flash schemas, logger, AT drivers, or `Service` logic changes.
- **`docs/architecture-android.md`** — Update for Android app package/component, DataStore schema, `SmsReceiver` / `BeaconDbClient`, MapLibre layers, permissions, or UI flow changes.
- **`docs/user-guide.md`** — Update for any user-visible changes: default config values/ranges, SMS commands, Android app UI controls/workflows, `scripts/cell_locate.py`, or known limitations.
- **`docs/install-guide.md`** — Update for toolchain, target, flashing, logging, APK build, or sideloading changes.
- **`README.md`** — Keep the top-level overview, features list, system diagram, project structure, and links to `docs/` accurate (keep deep technical details in `docs/`).

## Secrets & Safety
- Never commit real phone numbers, SIM PINs, APNs with credentials, `google-services.json`, `api_keys.xml`, or `phonenum.h` (`.gitignore` already ignores `phonenum.h`).

## Verification After Changes
- For Rust changes under `pico/`, run `cd pico/pico-lib && cargo test`, `cd pico/app && cargo build`, `cd pico/app && cargo build --target thumbv8m.main-none-eabihf --no-default-features --features rp2350`, and `cd pico && cargo fmt --check`.
- For Android changes under `app/` or schema changes in `proto/tata.proto`, run `cd app && ANDROID_HOME="$HOME/Android/Sdk" ./gradlew testDebugUnitTest assembleDebug`.
- Review whether `README.md` and `docs/*.md` need updates before finishing a task.
