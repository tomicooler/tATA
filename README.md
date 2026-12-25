# the Anti Theft Auto

This is tATA on Raspberry [Pico Sim868-GSM/GPRS/GNSS](https://www.waveshare.com/wiki/Pico-SIM868-GSM/GPRS/GNSS).

## What is tATA?

[![tATA video](https://img.youtube.com/vi/vHlMRs05CKg/0.jpg)](https://www.youtube.com/watch?v=vHlMRs05CKg)

^ check the video.

Features:

- retrieve car location
- location based car theft detection
- spy on microphone
- low battery alert

This is a remake of my old android based application ([tATA Watcher SMS on Google Play](https://play.google.com/store/apps/details?id=com.tomicooler.tata.watchersms)). The goal is to re-create tATA Protector on Raspberry Pico.

A pre-built apk can be downloaded from here: [WatcherSMS](https://github.com/tomicooler/tATAPowerDetector/raw/master/releases/watchersms.apk).

NOTE. Work in Progress:

- learning Rust on the way
- the pico app wires up RTC alarms, URC handling, incoming calls, SMS command parsing/replies, watchdog feeding, and the core `Service` business logic stub (still missing persistence for configuration/status, GPS-to-GSM fallback wiring, and real config instead of placeholders)
- cpp version with some Sim868 interfacing can be found on the [cpp-backup](https://github.com/tomicooler/tATA/tree/cpp-backup) branch

## Project structure

- `app/`: the tATA Watcher SMS legacy android application.
- `pico/`: the tATA Protector application for Raspberry RP2040 micro controller written in Rust (`app`, `pico-lib`, and `machine-derive`).
- `docs/`: helper script (`download-pdfs.sh`) to fetch SIM800/SIM868 reference PDFs (ignored by git via `docs/.gitignore`).

## Documentation

Download the SIM800/SIM868 reference manuals and application notes into `docs/` with:

```shell
make init-docs
```

This runs [docs/download-pdfs.sh](docs/download-pdfs.sh), which fetches the AT command manual, GSM location application note, GNSS application note, and hardware design PDFs from Waveshare (skipping files that already exist). The downloaded PDFs are gitignored and can be used both for development and as local reference material for AI coding assistants. See also [pico/README.md](pico/README.md) for direct links and AT command notes.

## SMS commands

```
$tATA/location/12345
$tATA/call/12345
$tATA/park [on/off]/12345
$tATA/service [on/off]/12345
```

TODO: configuration by SMS commands.

## Development

Building and flashing the pico app:

```shell
cd pico/app

# build for thumbv6m-none-eabi
cargo build

# default run is with probe-rs, uf2 can also be generated, see .cargo/config.toml
cargo run

# attach to the app
probe-rs attach --chip RP2040 ../target/thumbv6m-none-eabi/debug/tATA-pico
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
