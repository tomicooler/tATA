# tATA Installation & Build Guide

This guide covers building, flashing, and debugging the **Raspberry Pi Pico firmware** (`pico/`) and building and installing the **Android companion app** (`app/`).

> **Need to set up your machine or build without installing toolchains locally?** See the [Development & Build Environment Setup Guide](setup-dev-env.md) for full Arch Linux dependency installation and one-command Docker builds (`./docker/build.sh`) for both the Android `.apk` and Pico `.uf2` images.

---

## Hardware Requirements

- **Raspberry Pi Pico (RP2040)** or **Raspberry Pi Pico 2 (RP2350)**
- **[Waveshare Pico-SIM868 GSM/GPRS/GNSS](https://www.waveshare.com/wiki/Pico-SIM868-GSM/GPRS/GNSS)** hat + LiPo battery + GSM & GNSS antennas
- **SIM card** with PIN lock disabled (SMS + voice enabled; mobile data is **not** required)
- Optional: SWD debug probe (e.g. Raspberry Pi Debug Probe) for `probe-rs` flashing & RTT logging

---

## Pico Firmware (`pico/`)

### Prerequisites

- **Rust toolchain:** Managed automatically by [rust-toolchain.toml](../rust-toolchain.toml) (Rust edition 2024, `rustfmt`, targets `thumbv6m-none-eabi` for RP2040 and `thumbv8m.main-none-eabihf` for RP2350).
- **`protoc` (Protocol Buffers compiler):** Required by `prost-build` to compile [proto/tata.proto](../proto/tata.proto).
- **`probe-rs`:** For flashing/erasing over SWD (`cargo install probe-rs-tools`).
- **`defmt-print`** *(optional, for reading USB CDC logs without a debug probe)*: `cargo install defmt-print`.

### Building & Flashing

#### Raspberry Pi Pico 1 (RP2040 — default)

```shell
cd pico/app

# Build debug firmware
cargo build

# Flash and attach RTT logs via probe-rs (default runner in pico/app/.cargo/config.toml)
cargo run

# Full flash erase (wipes firmware + stored config/status; resets to defaults on next boot)
# Note: power-cycle the Pico while holding BOOTSEL first so the 6 s hardware watchdog stays off during erase
probe-rs erase --chip RP2040
cargo run
```

#### Raspberry Pi Pico 2 (RP2350)

```shell
cd pico/app

# Build debug firmware
cargo build --target thumbv8m.main-none-eabihf --no-default-features --features rp2350

# Flash and attach RTT logs via probe-rs
cargo run --target thumbv8m.main-none-eabihf --no-default-features --features rp2350

# Full flash erase (hold BOOTSEL while power-cycling first)
probe-rs erase --chip RP2350
cargo run --target thumbv8m.main-none-eabihf --no-default-features --features rp2350
```

### Reading Firmware Logs (RTT + USB CDC)

The firmware mirrors all `defmt` log frames simultaneously to **SEGGER RTT** and a **USB CDC-ACM** serial port (`/dev/ttyACM0` on Linux), so both work out of the box without rebuilding:

- **Via debug probe (SWD / RTT):**

  ```shell
  cd pico/app
  # Pico 1 (RP2040)
  probe-rs attach --chip RP2040 ../target/thumbv6m-none-eabi/debug/tATA-pico

  # Pico 2 (RP2350)
  probe-rs attach --chip RP2350 ../target/thumbv8m.main-none-eabihf/debug/tATA-pico
  ```

- **Via the Pico's own USB port (no debug probe required):**

  Plug the Pico directly into USB and decode `/dev/ttyACM0` against the matching ELF binary:

  ```shell
  cd pico/app
  # Pico 1 (RP2040)
  defmt-print -e ../target/thumbv6m-none-eabi/debug/tATA-pico serial --path /dev/ttyACM0

  # Pico 2 (RP2350)
  defmt-print -e ../target/thumbv8m.main-none-eabihf/debug/tATA-pico serial --path /dev/ttyACM0
  ```

> **Hardware tip — Unshielded debug probe vs. GSM antenna:** GSM 900/1800 MHz transmit bursts (during network registration, SMS, or voice calls) draw high peak currents and radiate strong RF. If the GSM antenna is placed right next to the Pico or unshielded SWD debug probe jumper wires, RF coupling can cause SWD probe disconnects, spurious resets, or `HardFault` crashes. Keep the GSM antenna physically separated from the Pico and debug wiring — or disconnect the debug probe altogether and read live logs over USB CDC (`/dev/ttyACM0`) instead.

### Running Rust Tests & Format Checks

```shell
cd pico/pico-lib

# Run all host unit and async tests
cargo test

# Run a single test with stdout
RUST_BACKTRACE=1 cargo test test_call_number -- --nocapture

# Check formatting across the pico workspace
cd .. && cargo fmt --check
```

### Downloading SIM800/SIM868 Reference Manuals

Fetch the official SIMCom PDF manuals into `docs/` (gitignored via [docs/.gitignore](.gitignore)):

```shell
make init-docs
```

This runs [docs/download-pdfs.sh](download-pdfs.sh) (skipping already-downloaded files). Additional AT notes live in [pico/README.md](../pico/README.md).

---

## Android Companion App (`app/`)

### Prerequisites

- **JDK 17 or 21** (default on `PATH` or set via `JAVA_HOME`)
- **Android SDK** (`compileSdk 36`, `build-tools 36.0.0`), exposed via `ANDROID_HOME` or `app/local.properties` (`sdk.dir=/path/to/Android/Sdk`)

### Building & Testing

```shell
cd app

# Run unit tests (includes shared Protobuf golden-vector tests)
ANDROID_HOME="$HOME/Android/Sdk" ./gradlew testDebugUnitTest

# Build debug APK
ANDROID_HOME="$HOME/Android/Sdk" ./gradlew assembleDebug
# Output: app/app/build/outputs/apk/debug/app-debug.apk
```

### Installing on an Android Phone

#### Option 1: Install via `adb` (Recommended)

Installing via `adb` automatically bypasses Android 13+ restricted settings for SMS permissions:

```shell
adb install -r app/app/build/outputs/apk/debug/app-debug.apk
```

#### Option 2: Sideloading directly on Android 13+

If you copy and install `app-debug.apk` from a browser or file manager:

1. Install `app-debug.apk` (allowing *Install unknown apps* for your file manager/browser).
2. Open **Settings → Apps → tATA → ⋮ (top-right) → Allow restricted settings**.
3. Open **tATA**, tap **+** on the top device bar, and tap **Grant** to allow SMS, location, and notification permissions.

Continue with the [User Guide](user-guide.md#3-setup--usage-via-the-tata-android-app) to pair your tracker and configure its Alert Phone Number.
