# Pico Hardware Manual Test Plan

A step-by-step checklist for verifying the **tATA Pico firmware** (`RP2040` / `RP2350` + Waveshare Pico-SIM868) on real hardware before deploying in a vehicle.

**Test Run Info**

- **Date:** `YYYY-MM-DD`
- **Board:** `[ ] Pico 1 (RP2040)` / `[ ] Pico 2 (RP2350)`
- **Firmware commit:** `_______`
- **Battery:** `_______ mAh`

---

## 0. Preparation

- [ ] **Automated checks pass:** `cd pico/pico-lib && cargo test`, `cd pico && cargo fmt --check`, and target `cargo build` succeed.
- [ ] **SIM card ready:** Active SIM with **PIN lock disabled** (SMS + voice enabled; mobile data not required), inserted cleanly into the SIM868.
- [ ] **Antennas connected:** GSM and GPS antennas attached (keep GSM antenna separated from unshielded SWD probe wires to avoid RF resets).
- [ ] **Battery connected safely:** Polarity verified (`+` Red on outer PCB edge, `-` Black toward SIM slot on Waveshare Pico-SIM868) and `VBAT/USB` switch set as needed.
- [ ] **Log viewer ready** (pick one):
  - USB CDC: `defmt-print -e pico/target/<target>/debug/tATA-pico serial --path /dev/ttyACM0`
  - SWD RTT: `probe-rs attach --chip <RP2040|RP2350> pico/target/<target>/debug/tATA-pico`
- [ ] **Test phones ready:** Primary phone (with **tATA Android app** and/or SMS) + a second phone (or withheld caller ID) for unauthorized-caller testing.

---

## 1. Cold Boot, Logging & Network Init

- [ ] **Flash firmware** (`cd pico/app && cargo run` or target-specific command from [install-guide.md](install-guide.md)).
- [ ] **USB CDC logs stream:** Plug Pico into USB and attach `defmt-print`; confirm `STARTED (usb_vbus=true)` appears.
- [ ] **Boot LED sequence:** Onboard LED blinks **3× long** at start, then **10× short** once modem init completes.
- [ ] **Modem initialization logs clean:**
  - `AT+CPIN?` -> `READY`
  - `AT+CREG?` -> `Registered` (`1`) or `RegisteredRoaming` (`5`)
  - `AT+CLTS=1` enabled (persisted via `AT&W` on first boot)
  - `AT+CSCLK=2` enabled at the end of `network::init`
- [ ] **Clock sync check:** Note whether `init rtc time succeeded (cellular clock)` or `deferred` (if deferred, confirm it syncs in Phase 2 or Phase 4).

---

## 2. Configuration & Flash Persistence

- [ ] **Set config via SMS** (or via tATA Android app **Settings**):
  - Send `$tATA/config/12345/phone:<YOUR_NUMBER>/pass:<NEW_PASS>/powercall:on/dbg:on/bat:on/`
  - Confirm confirmation SMS arrives listing all settings **without** echoing the password.
- [ ] **Invalid config rejected atomically:**
  - Send `$tATA/config/<NEW_PASS>/polls:999/` -> replies `Config error: ...` and existing settings remain unchanged.
- [ ] **Wrong password ignored:**
  - Send `$tATA/location/wrongpass` -> no reply SMS sent.
- [ ] **Persistence across reboot:**
  - Power-cycle the Pico (or reset) and verify logs show stored config loaded (not defaults).
- [ ] **Power / boot call (`powercall:on`):**
  - Confirm the tracker dials `<YOUR_NUMBER>` shortly after init finishes, and also when USB charging starts while running on battery (with 60 s cooldown).
  - Answer or reject and verify the device returns to idle cleanly (`NoCarrier` / `Busy`).

---

## 3. Battery Mode, Sleep (`AT+CSCLK=2`) & Wake-Up

> This phase verifies the low-power optimizations without breaking calls, SMS, or USB logging.

- [ ] **Switch to battery while running (car ignition OFF simulation):**
  - Unplug the USB cable while powered by the LiPo battery (`VBAT` switch ON).
  - Confirm the Pico does **not** reboot (and if watching RTT logs, confirm `USB VBUS disconnected, entered 12 MHz battery clock mode`).
- [ ] **Wait for deep idle:** Leave the device completely untouched on battery for **≥ 20 seconds** (past SIM868's 5 s `AT+CSCLK=2` sleep timer).
- [ ] **Wake on incoming SMS from sleep:**
  - Send `$tATA/location/<NEW_PASS>` (or tap **Refresh** in the tATA app).
  - Confirm the tracker wakes up, reads the SMS, runs location refresh, and sends back a valid status reply.
- [ ] **Wait ≥ 20 seconds idle again**, then **wake on incoming call from sleep (authorized caller):**
  - Call the tracker from `<YOUR_NUMBER>`.
  - Confirm it auto-answers after ~2 s and audio/microphone monitoring works.
  - Hang up from your phone -> confirm tracker logs call ended and returns to sleep.
- [ ] **Wait ≥ 20 seconds idle again**, then **unauthorized / withheld caller rejection:**
  - Call the tracker from another phone number (or with caller ID hidden).
  - Confirm the call is rejected immediately without answering.
- [ ] **USB hot-plug re-enumeration:**
  - Plug the USB cable back into your computer while the Pico is running on battery.
  - Confirm `/dev/ttyACM0` reappears, `USB VBUS connected, CDC logger enabled` logs, and `defmt-print` streams live logs again.
- [ ] *(Optional — if you have a multimeter / USB power meter)* **Measure idle current on battery:**
  - Unplug USB and SWD probe, wait ≥ 15 s idle -> verify average battery draw drops to **~4–7 mA** (spikes to ~80–100 mA during GPS poll).

---

## 4. Location: Indoors (Cell Fallback) & Outdoors (GPS)

### Indoors (No GPS Fix)
- [ ] Trigger refresh indoors (`$tATA/location/<NEW_PASS>` or tATA app **Refresh**).
- [ ] Confirm GNSS runs for `polls` seconds, powers off (`AT+CGNSPWR=0`), and falls back to `AT+CENG`.
- [ ] Confirm reply contains `Cells: <mcc>-<mnc>-<lac>-<cellid>@<dbm>,...` (human SMS) or resolves to a map circle in the tATA app via beaconDB.
- [ ] *(Human SMS)* Confirm `python3 scripts/cell_locate.py "<Cells line>"` resolves an approximate location.

### Outdoors (Clear Sky)
- [ ] Move outdoors with clear sky view and trigger refresh.
- [ ] Confirm GPS gets a live fix and stops polling early (`< 60 s`), then sends `AT+CGNSPWR=0`.
- [ ] Confirm reply contains valid coordinates near your real location, realistic accuracy, battery %, and synced UTC timestamp.
- [ ] Confirm RTC synced (if previously deferred) and `AT+CCLK` updated.

### Stale Cache Rejection
- [ ] After getting an outdoor GPS fix, move indoors (no sky view) and trigger another refresh.
- [ ] Confirm the tracker ignores any frozen cached `+CGNSINF` fix and falls back to `Cells:` rather than falsely reporting a fresh GPS fix.

---

## 5. Periodic Alarm, Parking & Theft Detection

- [ ] **Shorten check interval for testing:**
  - Send `$tATA/config/<NEW_PASS>/checksecs:120/polls:30/` (or update via app).
- [ ] **Verify periodic alarm on battery:**
  - Unplug USB and wait ~2 minutes.
  - Confirm the status LED turns on briefly at the 2-minute mark (or confirm `ALARM TRIGGERED!` in logs), runs `AT+CBC` + `refresh()`, and returns to sleep.
- [ ] **Manual park on / off:**
  - With a valid GPS fix, send `$tATA/park on/<NEW_PASS>` (or toggle **Park** ON in app) -> confirm park zone is active.
  - Send `$tATA/park off/<NEW_PASS>` (or toggle OFF) -> confirm park zone clears.
- [ ] **Theft alert flow (outdoors):**
  - Enable park mode (`park on`), move **> 300 m** away from the parked point, and wait for the periodic alarm (or send refresh).
  - Confirm the tracker sends a theft alert SMS (with `dbg:on`), **calls `<YOUR_NUMBER>`**, and clears the park zone.
- [ ] *(Optional)* **Auto-park detection:**
  - Leave stationary outdoors with `detect_parking` enabled for **≥ 25 minutes** -> confirm `ParkingDetected` event is sent.
- [ ] **Service toggle:**
  - Send `$tATA/service off/<NEW_PASS>` -> confirm periodic checks stop while manual `$tATA/location/<NEW_PASS>` still replies.
  - Re-enable with `$tATA/service on/<NEW_PASS>`.

---

## 6. Callback, SMS Pruning & Battery Soak

- [ ] **On-demand callback:**
  - Send `$tATA/call/<NEW_PASS>` (or tap **Call** in app) -> confirm tracker dials you back and microphone audio works.
- [ ] **5-minute active call timeout** *(optional)*:
  - Stay connected on an answered call for 5 minutes -> confirm tracker hangs up automatically.
- [ ] **SMS storage pruning:**
  - After exchanging several SMS messages (or lowering `keepsms:5`), verify logs show old SIM messages deleted and incoming SMS continue working reliably.
- [ ] **Restore production configuration:**
  - Set `checksecs:900`, `polls:60`, `keepsms:20`, and your preferred `powercall` / `dbg` / `bat` / `service:on` values.
- [ ] **24-hour battery soak test:**
  - Charge battery to 100%, unplug USB, and leave idle with `service:on` (`checksecs:900`, `polls:60`).
  - After 24 h, request location/status -> confirm device is still responsive and battery % matches expected drain (~30–40%/day on 600 mAh, ~10–12%/day on 2000 mAh).
  - *(When battery drops below 25% with synced RTC and `bat:on`)* Confirm low-battery SMS arrives at most once per 24 hours.

---

## Sign-Off

- **Result:** `[ ] PASS` / `[ ] FAIL`
- **Notes / measured idle current / issues found:**
  - _..._
