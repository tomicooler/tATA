# Pico Firmware Architecture (`pico/`)

The tATA Protector firmware is a `#![no_std]` (with `alloc`) async Rust application targeting **Raspberry Pi Pico (RP2040, default)** and **Raspberry Pi Pico 2 (RP2350)** paired with a **Waveshare Pico-SIM868 GSM/GPRS/GNSS** module.

## Crate & Module Layout

```text
pico/
├── Cargo.toml                 # Workspace (Rust edition 2024, resolver = "3")
├── app/                       # Binary crate (`tATA-pico`, target-only, test = false)
│   ├── build.rs               # Selects memory-rp2040.x or memory-rp2350.x + linker args
│   ├── memory-rp2040.x        # 2 MiB flash; last 64 KiB reserved as STORAGE
│   ├── memory-rp2350.x        # 4 MiB flash; last 64 KiB reserved as STORAGE
│   └── src/
│       ├── main.rs            # Hardware init, Embassy tasks, FlashStore, BoardClock, HardFault
│       └── logger.rs          # Dual defmt global logger (SEGGER RTT + USB CDC-ACM)
└── pico-lib/                  # Host-testable `#![no_std]` library crate
    ├── build.rs               # Compiles ../proto/tata.proto via prost-build
    └── src/
        ├── at.rs              # PicoHW trait, NoResponse, test mocks (ClientMock, PicoMock)
        ├── urc.rs             # All SIM868 Unsolicited Result Codes (atat::AtatUrc)
        ├── network.rs         # AT sync, baud lock, SIM/CREG wait, AT+CLTS/AT+CCLK/AT&W
        ├── call.rs            # Audio routing, mic gain/bias, +CLIP, dial/answer/hangup
        ├── sms.rs             # UCS2 text-mode SMS init, read, send, delete, pruning
        ├── gps.rs             # GNSS power + AT+CGNSINF polling & UTC parsing
        ├── gsm.rs             # AT+CENG (mode 3) serving/neighbor GSM cell tower query
        ├── battery.rs         # AT+CBC battery charge level
        ├── location.rs        # Location struct (lat/lon/accuracy/timestamp)
        ├── hexstr.rs          # UTF-8 <-> UTF-16BE (UCS2) hex conversion
        ├── protocol.rs        # Protobuf + base64url ($Tata/...) & human ($tATA/...) codec
        ├── service.rs         # Service business logic, Configuration, DeviceStatus
        ├── store.rs           # Store trait & versioned postcard encode/decode helpers
        └── utils.rs           # Haversine distance, GSM timestamps, accuracy, logging wrapper
```

## Hardware Interface & Memory Map

| Resource | RP2040 (Pico 1) | RP2350 (Pico 2) | Purpose |
| :--- | :--- | :--- | :--- |
| `PIN_0` / `PIN_1` | `UART0` TX / RX (`115200` baud) | `UART0` TX / RX (`115200` baud) | SIM868 AT command & URC link |
| `PIN_14` | GPIO Output | GPIO Output | SIM868 `PWRKEY` power toggle |
| `PIN_24` | GPIO Input (`VBUS` sense) | GPIO Input (`VBUS` sense) | Detects USB power to gate `PLL_USB` and USB CDC-ACM |
| `PIN_25` | GPIO Output | GPIO Output | Status LED (boot flashes, active event indicator) |
| `PIN_26` + `ADC_TEMP_SENSOR` | `ADC` (on-demand blocking) | `ADC` (on-demand blocking) | Diagnostic pin & die temperature logging (powered off when idle) |
| `USB` (`USBCTRL_IRQ`) | USB FS Device (VBUS-gated) | USB FS Device (VBUS-gated) | USB CDC-ACM `defmt` log streaming (`/dev/ttyACM0`, off on battery) |
| Board Clock | `RTC` (`RTC_IRQ`) | `POWMAN` `AonTimer` (`POWMAN_IRQ_TIMER`) | Wall-clock UTC time & periodic wake-up alarms |
| Watchdog | `WATCHDOG` (6 s timeout) | `WATCHDOG` (6 s timeout) | Fed every 2 s by `watchdog_task` |
| Persistent Flash (`STORAGE`) | `0x101F0000..0x10200000` (64 KiB) | `0x103F0000..0x10400000` (64 KiB) | `sequential-storage` `MapStorage` for config & status |
| Heap (`embedded-alloc`) | 4 KiB `LlffHeap` | 4 KiB `LlffHeap` | Small dynamic buffers (`prost` / `alloc::string::String`) |

## Runtime Task Architecture

All tasks run cooperatively on a single `embassy-executor` thread-mode executor:

```mermaid
flowchart TB
    subgraph Logging["Dual defmt Logger (logger.rs)"]
        RTT["SEGGER RTT (_SEGGER_RTT, 4 KiB)"]
        USBRing["Frame-atomic Ring (4 KiB)"]
        USBPwr["usb_power_task (VBUS GP24 gated)"]
        USBRing --> USBPwr
    end

    subgraph Modem["SIM868 UART0 + atat"]
        UART_RX["BufferedUartRx (1 KiB, P0 IRQ)"]
        UART_TX["WakingAtatClient + ReliableUartTx (1 KiB TX_BUF)"]
        Ingress["ingress_task (atat::Ingress)"]
        URCChan["URC_CHANNEL (PubSub, cap 16)"]
        Filter["urc_filter_task"]
        ActionQ["URC_EVENTS (Channel, cap 8)"]
        UART_RX --> Ingress
        Ingress --> URCChan --> Filter --> ActionQ
    end

    WD["watchdog_task (feeds every 2 s)"]
    Main["main task (select4: alarm | URC_EVENTS | call_timeout | charge_started)"]
    Flash["FlashStore (64 KiB MapStorage)"]

    ActionQ --> Main
    Main --> UART_TX
    Main --> Flash
```

### Key Reliability Mechanisms

1. **`ReliableUartTx` (`pico/app/src/main.rs`):** Wraps `embassy_rp::uart::BufferedUartTx` with two protections: (a) a 10 ms `with_timeout` loop that re-pends `UART0_IRQ` via `NVIC::pend` if `write` or `flush` stalls (working around an `embassy-rp` 0.10 PL011 TX ring-buffer wrap-around stall when the tail slice before wrap is `< 16` bytes), and (b) 16-byte TX chunk pacing with a 3 ms inter-chunk gap on writes `> 16` bytes (zero overhead on short AT commands; prevents SIM868 no-flow-control UART RX FIFO overruns during 74–161 B SMS payloads at 115200 baud). `TX_BUF` is 1024 bytes.
2. **`urc_filter_task` & post-init subscription:** `URC_CHANNEL` is subscribed **after** `service.init()` completes, and `urc_filter_task` continuously drains `URC_CHANNEL` and forwards only actionable URCs (`+CLIP`, `+CMTI`, `NO CARRIER`, `BUSY`, `NO ANSWER`, `NO DIALTONE`) into bounded `URC_EVENTS` via `try_send`. This prevents a burst of `RING`s during a long GPS poll from filling `URC_CHANNEL` and deadlocking `ingress_task`.
3. **Strict URC vs. response separation (`urc.rs`):** Every modem URC is declared in `urc::Urc`, including `AT+CLTS=1` NITZ URCs (`*PSNWID`, `*PSUTTZ`, `+CTZV`, `DST`, `+CIEV`). Commands whose reply prefix would collide with `atat`'s URC-first matching (`+CPIN`, `+CENG`) are intentionally **not** registered in `Urc`.
4. **Reset diagnostics & HardFault handler:** At boot, `log_reset_reason` logs the hardware watchdog and chip-reset register flags (`VREG_AND_CHIP_RESET` on RP2040, `POWMAN` on RP2350). A custom `#[exception] unsafe fn HardFault` logs `pc`, `lr`, `xpsr`, `msp`, and `r0..r3, r12` via `defmt::error!`.

## Dual `defmt` Logger (`pico/app/src/logger.rs`)

Instead of `defmt-rtt`, the binary provides its own `#[defmt::global_logger]` that mirrors every `rzcobs`-encoded `defmt` frame to two outputs simultaneously:

- **SEGGER RTT:** Exports `_SEGGER_RTT` in SRAM with `.data.defmt-rtt.NAME` (`"defmt\0"`, kept in RAM so it remains readable while XIP flash is disabled during flash writes) and `.uninit.defmt-rtt.BUFFER` (4 KiB). Always non-blocking inside `write_all` (trimming on full when a probe is attached, rather than spin-waiting inside `defmt`'s global critical section) so a slow SWD poll can never lock out `UART0_IRQ` and overflow the 32-byte PL011 RX FIFO. (`flush()` still drains on explicit flushes such as panics.)
- **USB CDC-ACM (`/dev/ttyACM0`):** Stages each `defmt` frame into a 4 KiB power-of-two ring buffer (only while `USB_ACTIVE` is true) and commits atomically on `end_frame` (dropping whole frames on overflow so `rzcobs` framing never corrupts). `usb_power_task` monitors `PIN_24` (VBUS sense) and runs `logger::run_usb_cdc` only while USB power is connected—draining frames with Zero-Length Packet (ZLP) termination on 64-byte boundaries and discarding host-to-device RX packets (e.g. Linux `ModemManager` probes). `embassy-usb` is built with `default-features = false` and without the `defmt` feature to prevent log feedback loops.

## Battery & Low-Power Optimizations

1. **SIM868 automatic slow-clock sleep (`AT+CSCLK=2`):** Enabled at the end of `Service::init` (after `call::init`, `sms::init`, `prune_old_sms`, `AT+CCLK?`, and `powercall` finish—and after `115200` baud and `AT+CLTS=1` via `AT&W` are locked—so `AT+CSCLK=2` stays session-local and never swallows setup commands like `AT+CLIP=1`). After 5 s of UART inactivity with no active call or GNSS session, the SIM868 drops from ~14 mA GSM idle to ~1 mA sleep while still receiving incoming calls (`RING` / `+CLIP`) and SMS (`+CMTI`).
2. **`WakingAtatClient` (`pico/app/src/main.rs`):** Wraps `atat::asynch::Client` and tracks `last_tx` (the timestamp when the previous command was transmitted, not when its response arrived). Whenever >= 4 s has elapsed since `last_tx`, it writes an ESC + wake pulse (`\x1bAT\r`), waits 150 ms (> 100 ms per SIM800 AT Manual §6.2.20), and confirms synchronization with a short `AtWake` (`AT`, 250 ms timeout) before issuing the real command. Chained commands like `AT+CMGW`/`AT+CMGS` -> SMS data run < 50 ms apart and never inject wake bytes, while commands following a 15 s `+CMSS`/`+CMGS` cellular wait properly wake SIM868 first.
3. **Low-power RP2040 / RP2350 clock tree & VBUS-gated USB:** `PLL_SYS` stays powered off (cutting MCU draw vs. stock 125/150 MHz), while `PLL_USB` runs at 48 MHz and feeds `clk_sys` / `clk_peri` (fixed 48 MHz on both USB and battery — no runtime PLL or `clk_sys` switching, 0.02% UART0 error at 115200 baud), `clk_adc` (48 MHz spec), and `clk_rtc` (RP2040 `46875 Hz`). `clk_ref` runs directly from 12 MHz `XOSC`. `ROSC` stays enabled so RP2040 watchdog/PSM resets (which leave `ROSC` untouched) always boot cleanly. When `PIN_24` (VBUS) is low, `usb_power_task` holds `USBCTRL` in reset and gates `clk_usb`; when VBUS is high, it enables `clk_usb` and USB CDC-ACM logging.
4. **Unused peripheral reset & on-demand ADC:** Unused peripherals (`I2C0/1`, `SPI0/1`, `PWM`, `PIO0/1[/2]`, `UART1`, `JTAG`, `HSTX`) are held in reset while `embassy-executor` idles in standard `WFE` sleep (without `SCR.SLEEPDEEP` / `SLEEP_EN` clock gating, avoiding SWD/battery lockups). Diagnostic ADC / temperature readings are performed on demand in blocking mode (`read_diagnostics`) and dropped immediately so the ADC and temperature sensor bias stay powered off while idle.

### Estimated Power Budget (Battery Mode, Default 15 min / 60 s GPS Poll)

| Component / Mode | Current Draw | Why |
| :--- | ---: | :--- |
| **Raspberry Pi Pico** (RP2040 / RP2350, idle) | ~2–4 mA | Runs directly off 12 MHz `XOSC` (`PLL_SYS`, `PLL_USB`, `ROSC`, and `USBCTRL` off), unused peripherals held in reset, standard `WFE` idle, ADC & temp sensor powered off between reads. *(Before optimization: ~18–25 mA at 125/150 MHz with PLLs + USB + ADC active.)* |
| **SIM868 GSM** (sleep, registered) | ~1.0–1.5 mA | `AT+CSCLK=2` automatic slow-clock sleep engages after 5 s of UART inactivity (SIM868 datasheet Table 41: 0.86–1.42 mA depending on carrier `BS-PA-MFRMS` paging cycle) while still receiving calls and SMS. *(Before optimization: ~14–20 mA in awake GSM idle.)* |
| **Waveshare Pico-SIM868 board** | ~1–2 mA | Onboard power-path/charger quiescent current, level shifters, and periodic `NET` LED blinks. |
| **GNSS + active GPS antenna** (15 min duty-cycled) | +~1–3 mA avg<br>*(+~40–50 mA during poll)* | `AT+CGNSPWR=1` draws ~25–31 mA (SIM868 GNSS) + ~10–15 mA (active 2.7–5.0 V GPS puck LNA) + ~5 mA (active MCU + status LED) until first live fix (~15–25 s outdoors -> ~1 mA avg; 60 s max timeout indoors/garage -> ~3 mA avg over 900 s). |
| **SMS / Voice call** (occasional) | ~0.3 mAh / SMS<br>*(~160–235 mA call, 2 A Tx peak)* | Brief GSM transmit bursts during alert SMS or 5-minute monitoring calls; negligible on idle standby. |
| **Total average (battery idle + 15 min service)** | **~6–9 mA** | **~2.5–3.5 days** on the stock 600 mAh LiPo (~500–540 mAh usable before SIM868 3.0 V burst-sag cutoff), or **~8–12 days** on a 2000–2100 mAh cell. |

## Persistent Storage (`store.rs` & `FlashStore`)

- Uses `sequential-storage` `MapStorage` over the last 64 KiB of internal flash (`KEY_CONFIG = 0`, `KEY_STATUS = 1`).
- Each record is serialized with `postcard` wrapped in a `version: u8` header (`CONFIG_SCHEMA_VERSION = 3`, `STATUS_SCHEMA_VERSION = 1`).
- On blank flash, corrupt data, or schema version mismatch, defaults are loaded and persisted automatically (normal reflashes preserve stored config/status; a full-chip erase resets everything).

## Boot Sequence & Clock Synchronization

1. **Low-Power Clocks, VBUS-Gated USB & Watchdog:** Initializes `embassy-rp` at 48 MHz (`PLL_USB`, with `PLL_SYS` off and `ROSC` kept enabled), puts unused peripherals into reset, spawns `usb_power_task` on `PIN_24` (waiting 2 s for USB enumeration only when booted with VBUS present), logs reset reason, and starts the 6 s watchdog.
2. **Modem network init (`network::init`):**
   - Probes `AT` (calling `GP14` `PWRKEY` power-on only if unresponsive — keeping an already-running SIM868 alive across warm Pico reboots).
   - Disables echo (`ATE0`), locks `115200` baud (`AT+IPR=115200`), and ensures full RF (`AT+CFUN=1`).
   - Checks `AT+CLTS?`; if `0`, enables `AT+CLTS=1` and persists it to SIM868 NVRAM once via `AT&W` so future cold boots sync the modem RTC from GSM NITZ broadcasts on registration.
   - Waits for `AT+CPIN?` (`READY`) and voice/SMS registration (`AT+CREG?` = `1` home or `5` roaming).
3. **Call & SMS init:** Configures `AT+CLIP=1`, audio channel/mic gain/bias (`call::init`), text-mode SMS (`AT+CMGF=1`, `AT+CSMP=17,167,0,0` for GSM 7-bit DCS, `AT+CSCS="IRA"` default TE charset, `AT+CPMS="MT","MT","MT"` for combined SIM + phone storage, `AT+CNMI=...`), and prunes old SMS messages above `keep_n_sms` (clamped below total storage capacity so storage never wedges full).
4. **Instant RTC sync (`Service::init`):** Reads `AT+CCLK?` from the SIM868 (~10 ms). If valid (`>= 2024-01-01T00:00:00Z`), sets `BoardClock`. Otherwise RTC sync is deferred without blocking boot — keeping `powercall` latency low indoors — and automatically syncs on the first subsequent GPS fix (which also writes back to `AT+CCLK` for warm-reboot persistence) or incoming unread SMS (using the carrier SMSC timestamp).
5. **Optional `powercall`, `AT+CSCLK=2` & initial unread SMS sweep:** If `call_on_power` is enabled and `phone_number` is non-empty, dials the paired number (with a 5-minute active-call timeout), then enables `AT+CSCLK=2` automatic slow-clock sleep (`network::enable_auto_sleep`). Immediately after `Service::init`, runs `process_unread_sms()` to pick up any SMS received while powered off or booting.

## Main Event Loop & Business Logic (`service.rs`)

The main loop uses `select5(clock.wait_for_alarm(), URC_EVENTS.receive(), call_timeout, CHARGE_STARTED.wait(), SMS_SCAN_NEEDED.wait())`:

- **Charge-start alert (`handle_charging_started`):** Whenever `PIN_24` (VBUS) rises from LOW to HIGH (50 ms debounced) while running on battery, `usb_power_task` signals `CHARGE_STARTED`. If `call_on_power` is enabled, `phone_number` is non-empty, no call is already active, and the 60-second cooldown has elapsed, the Pico calls the paired phone (covering car ignition-on without needing a reboot).
- **Resilient URC parsing & missed-SMS recovery (`ResilientDigester`, `MonitoringUartRx`, `process_unread_sms`):**
  - `ResilientDigester` (in `urc.rs`) wraps `atat::DefaultDigester<Urc>` so bare URC lines whose leading `\r\n` was consumed by a preceding glitch (e.g. `+CMTI: "ME",21\r\n`) are still parsed as URCs instead of discarded as AT echo (safe because `ATE0` is active), and truncated `+CMTI:` fragments containing non-ASCII/NUL garbage are discarded immediately before they can poison the next line.
  - Any UART RX framing/read error (`MonitoringUartRx`) or failed URC parse signals `SMS_SCAN_NEEDED`. After a 500 ms debounce (rate-limited to at most once per 5 s), the main loop calls `process_unread_sms()`, which explicitly selects `IRA`, lists unread indices chronologically (oldest→newest) via `AT+CMGL="REC UNREAD",1` (falling back to explicit `UCS2` + per-slot `AT+CMGR=<idx>,1` scanning if `AT+CMGL` fails), and feeds them through `handle_sms_inner` + a single `prune_old_sms`.

- **Periodic alarm (`BoardClock`):** Both RP2040 (`Rtc` with full `DateTimeFilter`) and RP2350 (`AonTimer`) track `alarm_target_ms`, support intervals from `60` s up to `86400` s (24 h), and shift pending alarms cleanly whenever `set_time_millis` adjusts the clock.
  - Always calls `process_unread_sms()` first (even when `service_enabled` is `false`, so commands like `service on` cannot be stranded), then if `service_enabled` is `true`, calls `update_battery()` and `refresh()`.
- **Battery monitoring (`update_battery`):** Reads `AT+CBC`. If `< 25%`, `battery_alerts` is `true`, and `phone_number` is non-empty, sends a rate-limited SMS (at most once every 24 hours) **only when `is_valid_unix_millis(rtc_now_millis())` is true** — preventing SMS spam during brownout reboot loops when the RTC is unsynced.
- **Location refresh (`refresh`):**
  1. Powers GNSS on (`AT+CGNSPWR=1`), polls `AT+CGNSINF` up to `locator_poll_count` times (default `60`, range `1..=300`, ~1 s each), filters out stale cached `+CGNSINF` fixes left over from earlier power cycles (requiring `utc_date_time` to advance past the previous fix — and past poll 0 if poll 0 immediately reports a fix), settles for up to `5` consecutive live advancing fixes (resetting if lock is lost to discard brief indoor flickers, and returning the latest settled fix if `locator_poll_count` is reached first), and powers GNSS off (`AT+CGNSPWR=0`).
  2. **If GPS gets a fix:** clears `last_cells`, syncs `BoardClock` + SIM868 `AT+CCLK` if drift > 60 s, estimates accuracy (`2.5 * pdop`) and widens it via `(acc / 0.68)^1.15` to reduce false theft alarms, then updates parking/theft state:
     - **Parked (`park_location` set):** If distance to park zone exceeds `new.accuracy + park.accuracy` → **Car Theft Detected**: sends Protobuf theft alert (if `debug_alerts`), clears park zone, and calls `phone_number`. Otherwise, if accuracy significantly improved (`max(new.accuracy * 2, 500 m) < park.accuracy`), refines `park_location`.
     - **Not parked (`detect_parking` enabled):** Tracks `last_big_location_change`; once stationary within accuracy bounds for `>= 25` minutes, sets `park_location` (minimum 500 m radius) and sends `ParkingDetected`.
  3. **If GPS has no fix:** queries raw serving + strongest neighboring GSM cell towers locally via `AT+CENG=3` → `AT+CENG?` → `AT+CENG=0` (`gsm::get_cell_towers`, **zero GPRS/mobile data required**). Stores up to 6 cells in memory (`last_cells`) to include in status SMS replies.
- **SMS handling (`handle_sms`):**
  - Every SMS operation explicitly sets its required TE charset with retries before running (eliminating stale-charset bugs after UART timeouts): `read_sms` and `prune_old_sms` select `AT+CSCS="UCS2"`, while `send_sms` and `AT+CMGL` select `AT+CSCS="IRA"`.
  - Decodes UCS2 incoming SMS via `AT+CMGR=<idx>,1` (with up to 3 retries so a transient UART framing error cannot flip a message to `REC READ` before decoding, then marks it read via `AT+CMGR=<idx>`), syncs unsynced RTC from the SMSC timestamp, routes `$Tata/<base64url>` (`TataCommand`), `$tATA/config/<pw>/...` (atomic key-value update), or `$tATA/<cmd>/<pw>` (human commands), then prunes old messages via `prune_old_sms`.
  - Outgoing `$Tata/...` status SMS uses GSM 7-bit (`IRA`, up to 160 chars), caps `cell_towers` to at most 3 towers, and trims trailing neighbors if needed to stay `<= 160` chars. `send_sms` logs the outgoing payload at `debug` level and verifies drafts locally before cellular transmission: it writes to storage via `AT+CMGW`, reads back the stored body via `AT+CMGR=<idx>` to verify exact match (catching any UART TX corruption/drop before sending over GSM and retrying up to 3 times after deleting the bad slot), transmits via `AT+CMSS=<idx>`, and deletes the temporary slot via `AT+CMGD=<idx>,0` (with up to 3 retries). If `AT+CMGW` fails (e.g. storage full), it falls back to direct `AT+CMGS` (aborting `AtSMSData` if `AT+CMGS` fails to return the `> ` prompt).
- **Incoming calls (`RING` / `+CLIP` / `AT+CLCC`):** `ClipUrc.type_` is parsed as `u8` (supporting withheld `128` and non-standard carrier address types). When `RING` arrives and `+CLIP` does not follow within 200 ms (e.g. lost to a GSM RF framing error), `handle_ring_without_clip()` queries `AT+CLCC` (with retries) to recover the incoming caller number. If `phone_number` is non-empty and matches the caller, waits 2 s, answers (`ATA`), and starts the 5-minute call timer; otherwise hangs up immediately (`ATH`).

## Host Testing Architecture

Because `pico/app` is Cortex-M target-only (`test = false`), all modem drivers, protocol codecs, storage serialization, and `Service` business logic live in `pico-lib` generic over `T: atat::asynch::AtatClient`, `U: PicoHW`, and `S: Store`. Host tests (`cd pico/pico-lib && cargo test`) use `ClientMock`, `PicoMock`, `StoreMock`, and `tokio::test` to exercise full async flows deterministically without hardware.
