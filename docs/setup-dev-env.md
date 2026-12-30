# tATA Development & Build Environment Setup

This guide explains how to set up a development environment from scratch on **Arch Linux** (for both the `#![no_std]` Rust **Raspberry Pi Pico / Pico 2** firmware and the **Kotlin / Jetpack Compose** Android companion app) and how to build reproducible **Android `.apk`** and **Pico `.uf2`** artifacts using **Docker**.

For flashing, USB CDC / RTT logging, and sideloading instructions once your tools are installed, see the [Install & Build Guide](install-guide.md).

---

## 1. Docker Build Environment (Recommended — APK + UF2)

Using [docker/Dockerfile](../docker/Dockerfile) and [docker/build.sh](../docker/build.sh) gives you a pinned, reproducible toolchain (Ubuntu 24.04 + JDK 21 + Android SDK 36 + Build-Tools 35.0.0 & 36.0.0 + Rust `stable` with RP2040/RP2350 targets + `protoc` + official Raspberry Pi `picotool` 2.2.0) without having to install the Android SDK, `rustup`, or `picotool` on your host.

### 1.1 Prerequisites (Arch Linux)

```bash
sudo pacman -S --needed docker android-tools android-udev
sudo systemctl enable --now docker
sudo usermod -aG docker "$USER"   # re-login required
```

### 1.2 Build APK and UF2 Files with One Command

The helper script builds the Docker image on first run, caches Cargo/Gradle downloads on your host (`~/.cache/tata-cargo`, `~/.cache/tata-gradle`, `~/.cache/tata-android`), runs as your host UID/GID so output files have normal permissions, shadows any host `app/local.properties` automatically, verifies generated `.uf2` files with `picotool info`, and copies all artifacts into `dist/`:

```bash
# Build Android Debug APK + Pico 1 (RP2040) and Pico 2 (RP2350) UF2 & ELF files into dist/
./docker/build.sh

# Same, plus run Rust unit tests, cargo fmt --check, and Android unit tests
./docker/build.sh --test
```

Generated artifacts in `dist/` (gitignored):

| File | Description |
| :--- | :--- |
| `dist/tATA-app-debug.apk` | Sideload-ready Android debug APK |
| `dist/tATA-pico-rp2040.uf2` | Raspberry Pi Pico 1 (RP2040) BOOTSEL UF2 (`family: rp2040`) |
| `dist/tATA-pico-rp2040.elf` | Matching RP2040 ELF with `defmt` symbols (for `probe-rs` / `defmt-print`) |
| `dist/tATA-pico-rp2350.uf2` | Raspberry Pi Pico 2 (RP2350) BOOTSEL UF2 (`family: rp2350-arm-s`) |
| `dist/tATA-pico-rp2350.elf` | Matching RP2350 ELF with `defmt` symbols (for `probe-rs` / `defmt-print`) |

### 1.3 Common `build.sh` Options

```bash
# Build only the Android Debug APK
./docker/build.sh --target apk

# Build only Pico 1 (RP2040) or Pico 2 (RP2350) UF2 firmware
./docker/build.sh --target uf2 --board rp2040
./docker/build.sh --target uf2 --board rp2350

# Build a Release profile (Pico --release + Android assembleRelease)
./docker/build.sh --build-type Release

# Build and sign a Release Android APK (passwords prompted securely via read -s)
./docker/build.sh --target apk --build-type Release \
  --keystore "$HOME/.android-keys/tata-release.jks" \
  --alias tata

# Force-rebuild the Docker image (e.g. after updating Dockerfile or Rust toolchain)
./docker/build.sh --build-image
```

To override pinned toolchain versions when building the image manually:

```bash
docker build -f docker/Dockerfile \
  --build-arg ANDROID_API=36 \
  --build-arg PICOTOOL_VERSION=2.2.0 \
  --build-arg RUST_TOOLCHAIN=stable \
  -t tata-build:latest docker
```

### 1.4 Installing the Built Artifacts

- **Pico / Pico 2 (`.uf2`):** Hold the **BOOTSEL** button while plugging the Pico into USB so it mounts as a mass-storage drive (`RPI-RP2` for Pico 1, `RP2350` for Pico 2), then copy the matching `dist/tATA-pico-*.uf2` onto the drive. The Pico flashes and reboots automatically. *(Normal UF2 flashes preserve stored configuration and status in the last 64 KiB of flash.)*
- **Android (`.apk`):**
  ```bash
  adb install -r dist/tATA-app-debug.apk
  ```
  *(See [Install & Build Guide](install-guide.md#installing-on-an-android-phone) for direct sideloading on Android 13+.)*

---

## 2. Native Pico Firmware Setup (Arch Linux)

Follow this section if you want to build, test, flash via SWD (`probe-rs`), or read live USB CDC logs (`defmt-print`) directly on your Arch Linux host.

### 2.1 Install System Packages

```bash
sudo pacman -S --needed \
  base-devel git protobuf rustup \
  cmake ninja pkgconf libusb hidapi
```

- `protobuf` provides `protoc`, required by `prost-build` to compile [proto/tata.proto](../proto/tata.proto).
- `libusb` and `hidapi` are required by `probe-rs-tools` and `picotool`.
- `cmake`, `ninja`, and `pkgconf` are only needed if building `picotool` from source.

### 2.2 Configure the Rust Toolchain

Initialize `rustup` with the `stable` toolchain. Entering the repository automatically picks up [rust-toolchain.toml](../rust-toolchain.toml) (`rustfmt`, `rustc-dev`, `thumbv6m-none-eabi`, `thumbv8m.main-none-eabihf`), or you can install them explicitly:

```bash
rustup default stable
rustup component add rustfmt rustc-dev
rustup target add thumbv6m-none-eabi thumbv8m.main-none-eabihf
```

### 2.3 Install Flashing, Logging & UF2 Tools

Install `probe-rs` (SWD flashing & RTT logs) and `defmt-print` (USB CDC `/dev/ttyACM0` log decoder):

```bash
cargo install --locked probe-rs-tools defmt-print
```

To generate `.uf2` images locally for **both** Pico 1 (RP2040) and Pico 2 (RP2350), install Raspberry Pi's official **`picotool`** (recommended — `elf2uf2-rs` writes the RP2040 family ID `0xe48bff56` even for RP2350 binaries, whereas `picotool` supports both `rp2040` and `rp2350-arm-s` and handles RP2350-E10 errata):

```bash
# Option A: Install from AUR (e.g. with yay or paru)
yay -S picotool

# Option B: Build picotool 2.2.0 from source
git clone --depth 1 --branch 2.2.0 https://github.com/raspberrypi/pico-sdk.git /tmp/pico-sdk
git clone --depth 1 --branch 2.2.0 https://github.com/raspberrypi/picotool.git /tmp/picotool
cmake -S /tmp/picotool -B /tmp/picotool/build -G Ninja \
  -DPICO_SDK_PATH=/tmp/pico-sdk \
  -DCMAKE_INSTALL_PREFIX=/usr/local
cmake --build /tmp/picotool/build
sudo cmake --install /tmp/picotool/build
sudo cp /tmp/picotool/udev/99-picotool.rules /etc/udev/rules.d/
rm -rf /tmp/pico-sdk /tmp/picotool
```

*(If you only ever target Pico 1 / RP2040, `cargo install elf2uf2-rs` also works for RP2040 UF2 conversion.)*

### 2.4 Serial & Debug Probe Permissions (udev)

Add your user to the `uucp` group (re-login required) to read `/dev/ttyACM0` USB CDC logs without `sudo`:

```bash
sudo usermod -aG uucp "$USER"
```

For SWD debug probes (e.g. Raspberry Pi Debug Probe / CMSIS-DAP / ST-Link / J-Link), install the `probe-rs` udev rules:

```bash
sudo curl -fsSL https://probe.rs/files/69-probe-rs.rules -o /etc/udev/rules.d/69-probe-rs.rules
sudo udevadm control --reload-rules
sudo udevadm trigger
```

### 2.5 Verify Local Pico Build, Tests & UF2 Conversion

```bash
# Run host unit/async tests and formatting check
(cd pico/pico-lib && cargo test)
(cd pico && cargo fmt --check)

# Build Pico 1 (RP2040) ELF and convert to UF2
(cd pico/app && cargo build)
picotool uf2 convert pico/target/thumbv6m-none-eabi/debug/tATA-pico tATA-pico-rp2040.uf2 --family rp2040

# Build Pico 2 (RP2350) ELF and convert to UF2
(cd pico/app && cargo build --target thumbv8m.main-none-eabihf --no-default-features --features rp2350)
picotool uf2 convert pico/target/thumbv8m.main-none-eabihf/debug/tATA-pico tATA-pico-rp2350.uf2 --family rp2350-arm-s
```

---

## 3. Native Android App Setup (Arch Linux)

Follow this section if you prefer building the Android companion app (`app/`) directly on your Arch Linux host or inside Android Studio.

### 3.1 Install JDK 21 & Android Host Tools

The Android Gradle build supports **JDK 17 or 21** (CI and Docker use JDK 21):

```bash
sudo pacman -S --needed jdk21-openjdk android-tools android-udev unzip curl
```

Verify JDK 21 is active (or export `JAVA_HOME=/usr/lib/jvm/java-21-openjdk` per shell):

```bash
sudo archlinux-java set java-21-openjdk
java -version
```

### 3.2 Install Android SDK Command-Line Tools, Platform 36 & Build-Tools

If you do not already have Android Studio / `~/Android/Sdk`, bootstrap the SDK purely from the CLI:

```bash
mkdir -p "$HOME/Android/Sdk/cmdline-tools"
curl -fsSL https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip \
  -o /tmp/cmdline-tools.zip
unzip -q /tmp/cmdline-tools.zip -d "$HOME/Android/Sdk/cmdline-tools"
mv "$HOME/Android/Sdk/cmdline-tools/cmdline-tools" "$HOME/Android/Sdk/cmdline-tools/latest"
rm -f /tmp/cmdline-tools.zip
```

Accept licenses and install Platform 36 and Build-Tools (`35.0.0` is used by AGP 8.10.1 by default; `36.0.0` matches API 36):

```bash
export ANDROID_HOME="$HOME/Android/Sdk"
export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH"

yes | sdkmanager --licenses >/dev/null
sdkmanager \
  "platform-tools" \
  "platforms;android-36" \
  "build-tools;35.0.0" \
  "build-tools;36.0.0"
```

Add `ANDROID_HOME` to your `~/.bashrc` / `~/.zshrc`, or point Gradle at it via `app/local.properties` (gitignored):

```properties
sdk.dir=/home/<your-user>/Android/Sdk
```

### 3.3 Verify Local Android Build & Tests

```bash
cd app
ANDROID_HOME="$HOME/Android/Sdk" ./gradlew testDebugUnitTest assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

---

## 4. Optional: Signing a Release Android APK

For normal sideloading, the debug APK (`tATA-app-debug.apk`) works out of the box. If you want to sign a Release APK with your own key:

1. Create a keystore outside the repository (never commit `.jks` files or passwords):
   ```bash
   mkdir -p "$HOME/.android-keys"
   chmod 700 "$HOME/.android-keys"
   keytool -genkeypair -v \
     -keystore "$HOME/.android-keys/tata-release.jks" \
     -alias tata \
     -keyalg RSA -keysize 4096 -validity 10000
   ```
2. Build, zipalign, sign, and verify the Release APK via Docker:
   ```bash
   ./docker/build.sh --target apk --build-type Release \
     --keystore "$HOME/.android-keys/tata-release.jks" \
     --alias tata
   ```
   Output: `dist/tATA-app-release-signed.apk`.

---

## 5. Optional Helpers & Reference Manuals

- **Python 3** (`sudo pacman -S --needed python`) — required only if running [scripts/cell_locate.py](../scripts/cell_locate.py) (zero external pip dependencies).
- **SIM800/SIM868 Reference Manuals** — download the official PDFs into `docs/` (gitignored):
  ```bash
  make init-docs
  ```
