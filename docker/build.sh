#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

IMAGE="tata-build:latest"
BUILD_IMAGE=0
TARGET="all"
BOARD="all"
BUILD_TYPE="Debug"
OUTPUT_DIR="dist"
RUN_TESTS=0
KEYSTORE=""
KEY_ALIAS=""
CARGO_CACHE="${HOME}/.cache/tata-cargo"
GRADLE_CACHE="${HOME}/.cache/tata-gradle"
ANDROID_CACHE="${HOME}/.cache/tata-android"

usage() {
  cat <<EOF
Build tATA Android APK and/or Raspberry Pi Pico UF2 firmware inside Docker.

Usage:
  $(basename "$0") [options]

Options:
  --target <all|apk|uf2>        What to build (default: all)
  --board <all|rp2040|rp2350>   Pico board(s) for UF2 builds (default: all)
  --build-type <Debug|Release>  Build type for APK and Pico firmware (default: Debug)
                                Note: Pico Debug builds already use opt-level="s" with
                                full debug/defmt symbols (see pico/Cargo.toml).
  --output-dir <dir>            Output directory relative to repo root (default: dist)
  --test                        Also run Rust unit tests, cargo fmt --check, and
                                Android unit tests (testDebugUnitTest)
  --keystore <path>             Optional keystore (.jks/.keystore) to sign a Release APK
  --alias <name>                Key alias inside the keystore (required with --keystore)
  --build-image                 Force (re)building the Docker image before compiling
  --image <name>                Docker image tag (default: ${IMAGE})
  -h, --help                    Show this help message

Environment variables (optional; prompted interactively if --keystore is set):
  TATA_KEYSTORE_STORE_PASS
  TATA_KEYSTORE_KEY_PASS

Examples:
  # Build Debug APK + RP2040 and RP2350 UF2 files into dist/:
  $(basename "$0")

  # Build only the Android Debug APK:
  $(basename "$0") --target apk

  # Build only Pico 1 (RP2040) UF2 and run tests:
  $(basename "$0") --target uf2 --board rp2040 --test

  # Build a signed Release APK:
  $(basename "$0") --target apk --build-type Release \\
    --keystore ~/.android-keys/tata-release.jks --alias tata
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)
      TARGET="$2"
      shift 2
      ;;
    --board)
      BOARD="$2"
      shift 2
      ;;
    --build-type)
      BUILD_TYPE="$2"
      shift 2
      ;;
    --output-dir)
      OUTPUT_DIR="$2"
      shift 2
      ;;
    --test)
      RUN_TESTS=1
      shift
      ;;
    --keystore)
      KEYSTORE="$2"
      shift 2
      ;;
    --alias)
      KEY_ALIAS="$2"
      shift 2
      ;;
    --build-image)
      BUILD_IMAGE=1
      shift
      ;;
    --image)
      IMAGE="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ "${TARGET}" != "all" && "${TARGET}" != "apk" && "${TARGET}" != "uf2" ]]; then
  echo "Error: --target must be 'all', 'apk', or 'uf2'." >&2
  exit 2
fi

if [[ "${BOARD}" != "all" && "${BOARD}" != "rp2040" && "${BOARD}" != "rp2350" ]]; then
  echo "Error: --board must be 'all', 'rp2040', or 'rp2350'." >&2
  exit 2
fi

if [[ "${BUILD_TYPE}" != "Debug" && "${BUILD_TYPE}" != "Release" ]]; then
  echo "Error: --build-type must be 'Debug' or 'Release'." >&2
  exit 2
fi

SIGNED=0
if [[ -n "${KEYSTORE}" ]]; then
  if [[ ! -f "${KEYSTORE}" ]]; then
    echo "Error: Keystore file not found: ${KEYSTORE}" >&2
    exit 1
  fi
  if [[ -z "${KEY_ALIAS}" ]]; then
    echo "Error: --alias is required when --keystore is specified." >&2
    exit 2
  fi
  KEYSTORE="$(realpath "${KEYSTORE}")"
  SIGNED=1
fi

if [[ "${BUILD_IMAGE}" -eq 1 ]] || ! docker image inspect "${IMAGE}" >/dev/null 2>&1; then
  echo "==> Building Docker image ${IMAGE}..."
  docker build -f "${REPO_ROOT}/docker/Dockerfile" -t "${IMAGE}" "${REPO_ROOT}/docker"
fi

mkdir -p "${CARGO_CACHE}" "${GRADLE_CACHE}" "${ANDROID_CACHE}" "${REPO_ROOT}/${OUTPUT_DIR}"

TMP_LOCAL_PROPS=""
cleanup() {
  if [[ -n "${TMP_LOCAL_PROPS}" ]]; then
    rm -f "${TMP_LOCAL_PROPS}"
  fi
}
trap cleanup EXIT

DOCKER_ARGS=(
  --rm
  --user "$(id -u):$(id -g)"
  -e HOME=/tmp
  -e CARGO_HOME=/cargo-cache
  -e ANDROID_USER_HOME=/android-user-home
  -e GRADLE_USER_HOME=/gradle-cache
  -e "TATA_TARGET=${TARGET}"
  -e "TATA_BOARD=${BOARD}"
  -e "TATA_BUILD_TYPE=${BUILD_TYPE}"
  -e "TATA_OUTPUT_DIR=${OUTPUT_DIR}"
  -e "TATA_RUN_TESTS=${RUN_TESTS}"
  -e "TATA_SIGNED=${SIGNED}"
  -v "${REPO_ROOT}:/src"
  -v "${CARGO_CACHE}:/cargo-cache"
  -v "${GRADLE_CACHE}:/gradle-cache"
  -v "${ANDROID_CACHE}:/android-user-home"
  -v "${ANDROID_CACHE}:/tmp/.android"
  -w /src
)

# If the host has app/local.properties (pointing to a host SDK path), shadow it inside
# the container with the container's SDK path so Gradle does not fail on a missing path.
if [[ -f "${REPO_ROOT}/app/local.properties" ]]; then
  TMP_LOCAL_PROPS="$(mktemp)"
  printf 'sdk.dir=/opt/android-sdk\n' > "${TMP_LOCAL_PROPS}"
  DOCKER_ARGS+=(-v "${TMP_LOCAL_PROPS}:/src/app/local.properties:ro")
fi

if [[ "${SIGNED}" -eq 1 ]]; then
  if [[ -z "${TATA_KEYSTORE_STORE_PASS:-}" ]]; then
    read -rsp "Keystore store password: " TATA_KEYSTORE_STORE_PASS
    echo
  fi
  if [[ -z "${TATA_KEYSTORE_KEY_PASS:-}" ]]; then
    read -rsp "Keystore key password: " TATA_KEYSTORE_KEY_PASS
    echo
  fi
  export TATA_KEYSTORE_STORE_PASS
  export TATA_KEYSTORE_KEY_PASS

  DOCKER_ARGS+=(
    -v "${KEYSTORE}:/run/keystore/release.jks:ro"
    -e TATA_KEYSTORE_PATH=/run/keystore/release.jks
    -e "TATA_KEYSTORE_ALIAS=${KEY_ALIAS}"
    -e TATA_KEYSTORE_STORE_PASS
    -e TATA_KEYSTORE_KEY_PASS
  )
fi

echo "==> Running tATA Docker build (target=${TARGET}, board=${BOARD}, type=${BUILD_TYPE})..."
docker run "${DOCKER_ARGS[@]}" "${IMAGE}" bash -euo pipefail -c '
  mkdir -p "${TATA_OUTPUT_DIR}"

  if [[ "${TATA_TARGET}" == "all" || "${TATA_TARGET}" == "uf2" ]]; then
    PROFILE_DIR="debug"
    if [[ "${TATA_BUILD_TYPE}" == "Release" ]]; then
      PROFILE_DIR="release"
    fi

    if [[ "${TATA_RUN_TESTS}" -eq 1 ]]; then
      echo "==> Running Rust unit tests and formatting check..."
      (cd pico/pico-lib && cargo test)
      (cd pico && cargo fmt --check)
    fi

    build_board() {
      local board="$1"
      local rust_target="$2"
      local family="$3"
      shift 3
      local cmd=(cargo build --target "${rust_target}" "$@")
      if [[ "${TATA_BUILD_TYPE}" == "Release" ]]; then
        cmd+=(--release)
      fi

      echo "==> Building Pico firmware for ${board} (${TATA_BUILD_TYPE})..."
      (cd pico/app && "${cmd[@]}")

      local elf_src="pico/target/${rust_target}/${PROFILE_DIR}/tATA-pico"
      local elf_dst="${TATA_OUTPUT_DIR}/tATA-pico-${board}.elf"
      local uf2_dst="${TATA_OUTPUT_DIR}/tATA-pico-${board}.uf2"

      cp "${elf_src}" "${elf_dst}"
      picotool uf2 convert "${elf_dst}" "${uf2_dst}" --family "${family}"
      echo "==> Verifying ${uf2_dst}:"
      picotool info "${uf2_dst}"
    }

    if [[ "${TATA_BOARD}" == "all" || "${TATA_BOARD}" == "rp2040" ]]; then
      build_board rp2040 thumbv6m-none-eabi rp2040
    fi

    if [[ "${TATA_BOARD}" == "all" || "${TATA_BOARD}" == "rp2350" ]]; then
      build_board rp2350 thumbv8m.main-none-eabihf rp2350-arm-s --no-default-features --features rp2350
    fi
  fi

  if [[ "${TATA_TARGET}" == "all" || "${TATA_TARGET}" == "apk" ]]; then
    GRADLE_TASKS=()
    if [[ "${TATA_RUN_TESTS}" -eq 1 ]]; then
      GRADLE_TASKS+=(testDebugUnitTest)
    fi
    if [[ "${TATA_BUILD_TYPE}" == "Release" ]]; then
      GRADLE_TASKS+=(assembleRelease)
    else
      GRADLE_TASKS+=(assembleDebug)
    fi

    echo "==> Building Android APK (${GRADLE_TASKS[*]})..."
    (cd app && ./gradlew --no-daemon "${GRADLE_TASKS[@]}")

    if [[ "${TATA_BUILD_TYPE}" == "Release" ]]; then
      UNSIGNED_APK="app/app/build/outputs/apk/release/app-release-unsigned.apk"
      if [[ "${TATA_SIGNED}" -eq 1 ]]; then
        ALIGNED_APK="/tmp/tATA-app-release-aligned.apk"
        SIGNED_APK="${TATA_OUTPUT_DIR}/tATA-app-release-signed.apk"
        echo "==> Aligning and signing Release APK..."
        zipalign -p -f 4 "${UNSIGNED_APK}" "${ALIGNED_APK}"
        apksigner sign \
          --ks "${TATA_KEYSTORE_PATH}" \
          --ks-key-alias "${TATA_KEYSTORE_ALIAS}" \
          --ks-pass env:TATA_KEYSTORE_STORE_PASS \
          --key-pass env:TATA_KEYSTORE_KEY_PASS \
          --out "${SIGNED_APK}" \
          "${ALIGNED_APK}"
        rm -f "${ALIGNED_APK}"
        echo "==> Verifying signed APK..."
        apksigner verify --print-certs "${SIGNED_APK}"
      else
        cp "${UNSIGNED_APK}" "${TATA_OUTPUT_DIR}/tATA-app-release-unsigned.apk"
      fi
    else
      cp "app/app/build/outputs/apk/debug/app-debug.apk" "${TATA_OUTPUT_DIR}/tATA-app-debug.apk"
    fi
  fi

  echo "==> Output artifacts in ${TATA_OUTPUT_DIR}/:"
  ls -lh "${TATA_OUTPUT_DIR}"
'
