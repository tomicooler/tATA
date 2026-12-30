# Reproducible Rust (RP2040/RP2350) + Android SDK build image for tATA
# Builds both the Pico firmware (.uf2 / .elf via picotool) and the Android companion APK.
#
# Build:
#   docker build -f docker/Dockerfile -t tata-build docker
# Or use the helper script:
#   ./docker/build.sh --help

FROM ubuntu:24.04

ARG ANDROID_API=36
ARG ANDROID_BUILD_TOOLS=35.0.0
ARG ANDROID_BUILD_TOOLS_EXTRA=36.0.0
ARG CMDLINE_TOOLS_REV=13114758
ARG RUST_TOOLCHAIN=stable
ARG PICO_SDK_VERSION=2.2.0
ARG PICOTOOL_VERSION=2.2.0

ENV DEBIAN_FRONTEND=noninteractive \
    JAVA_HOME=/opt/java \
    ANDROID_SDK_ROOT=/opt/android-sdk \
    ANDROID_HOME=/opt/android-sdk \
    GRADLE_USER_HOME=/gradle-cache \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo

ENV PATH="${JAVA_HOME}/bin:${ANDROID_SDK_ROOT}/cmdline-tools/latest/bin:${ANDROID_SDK_ROOT}/build-tools/${ANDROID_BUILD_TOOLS}:${ANDROID_SDK_ROOT}/platform-tools:${CARGO_HOME}/bin:${PATH}"

# 1. System build tools, JDK 21, protoc (for prost-build), and CMake/libusb (for picotool)
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    ca-certificates \
    cmake \
    curl \
    git \
    libusb-1.0-0-dev \
    ninja-build \
    openjdk-21-jdk-headless \
    pkg-config \
    protobuf-compiler \
    unzip \
    && ln -s /usr/lib/jvm/java-21-openjdk-* "${JAVA_HOME}" \
    && rm -rf /var/lib/apt/lists/*

# 2. Android SDK command-line tools, Platform 36, and Build-Tools 36
RUN mkdir -p "${ANDROID_SDK_ROOT}/cmdline-tools" \
    && curl -fsSL "https://dl.google.com/android/repository/commandlinetools-linux-${CMDLINE_TOOLS_REV}_latest.zip" \
         -o /tmp/cmdline-tools.zip \
    && unzip -q /tmp/cmdline-tools.zip -d "${ANDROID_SDK_ROOT}/cmdline-tools" \
    && mv "${ANDROID_SDK_ROOT}/cmdline-tools/cmdline-tools" "${ANDROID_SDK_ROOT}/cmdline-tools/latest" \
    && rm -f /tmp/cmdline-tools.zip \
    && yes | sdkmanager --sdk_root="${ANDROID_SDK_ROOT}" --licenses >/dev/null \
    && sdkmanager --sdk_root="${ANDROID_SDK_ROOT}" \
         "platform-tools" \
         "platforms;android-${ANDROID_API}" \
         "build-tools;${ANDROID_BUILD_TOOLS}" \
         "build-tools;${ANDROID_BUILD_TOOLS_EXTRA}"

# 3. Rust toolchain matching rust-toolchain.toml (RP2040 + RP2350 targets, rustfmt, rustc-dev)
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --no-modify-path --profile minimal --default-toolchain "${RUST_TOOLCHAIN}" \
    && rustup component add rustfmt rustc-dev \
    && rustup target add thumbv6m-none-eabi thumbv8m.main-none-eabihf \
    && chmod -R a+rX "${RUSTUP_HOME}" "${CARGO_HOME}"

# 4. Official Raspberry Pi picotool (converts both RP2040 and RP2350 ELFs to UF2)
RUN git clone --depth 1 --branch "${PICO_SDK_VERSION}" https://github.com/raspberrypi/pico-sdk.git /tmp/pico-sdk \
    && git clone --depth 1 --branch "${PICOTOOL_VERSION}" https://github.com/raspberrypi/picotool.git /tmp/picotool \
    && cmake -S /tmp/picotool -B /tmp/picotool/build -G Ninja \
         -DPICO_SDK_PATH=/tmp/pico-sdk \
         -DCMAKE_INSTALL_PREFIX=/usr/local \
    && cmake --build /tmp/picotool/build \
    && cmake --install /tmp/picotool/build \
    && picotool version \
    && rm -rf /tmp/pico-sdk /tmp/picotool

WORKDIR /src
