# tATA User Guide

This guide explains how to prepare your SIM card and set up, configure, and operate your tATA tracker using either the **tATA Android app** or plain **human-readable SMS** from any phone.

---

## 1. Before You Start (SIM & Hardware Prep)

- **Disable the SIM PIN lock** on the tracker SIM card using a regular phone before inserting it into the Pico-SIM868.
- **No mobile data plan needed:** tATA only uses GSM SMS and voice calls on the tracker SIM (no GPRS or APN configuration). When GPS has no fix, it reads raw GSM cell IDs locally via `AT+CENG` and sends them in the SMS reply.
- **Show Caller ID on your phone:** Auto-answering incoming calls from your phone relies on Caller ID (`+CLIP`). Make sure your phone is not hiding its caller ID when calling the tracker SIM.
- **Antenna placement:** Keep the GSM antenna physically separated from the Pico board (and from any debug wiring) to avoid 900/1800 MHz RF interference during transmit bursts.

---

## 2. Default Configuration (First Boot)

On first boot (blank flash, full-chip erase, or config schema upgrade), the Pico writes these defaults to internal flash:

| SMS key | Description | Default | Valid values |
| :--- | :--- | :--- | :--- |
| `phone` | Paired alert/caller phone number | *(empty)* | Empty (disables outgoing alerts/calls and call auto-answer), or `+` (optional) + digits, max 30 chars |
| `pass` | Password for all SMS commands | `12345` | Non-empty, no `/`, max 30 chars |
| `dbg` | Send machine SMS on park/update/theft events | `on` | `on` / `off` |
| `polls` | Max GPS polling attempts per refresh (~1 s each) | `60` | `1..=300` |
| `checksecs` | Periodic check interval (seconds) | `900` | `60..=86400` (1 min – 24 hours) |
| `bat` | Send low battery SMS alerts (< 25%) | `on` | `on` / `off` |
| `powercall` | Call paired phone on boot or when USB charging starts | `on` | `on` / `off` |
| `keepsms` | Target number of SMS messages to keep on SIM | `20` | `1..=100` |

> **Empty alert phone number:** Leaving `phone` empty is a valid initial state. Outgoing power/boot calls, theft calls, low-battery/debug alerts, and auto-answering incoming calls stay disabled until an alert number is configured, while SMS commands still work and reply to whichever number sent them.

> **Tip — Car ignition-on detection (`powercall`):** If the Pico is powered/charged from a switched 12 V / USB outlet that only supplies power while the ignition is on, turning on the ignition automatically triggers a call to your configured alert phone number—both on a cold boot and when USB charging starts while already running on battery (with a 60-second cooldown to avoid duplicate calls during engine cranking). To avoid getting billed on the tracker SIM when you decline or miss a power call, disable voicemail and on-device auto-answering features on your phone (for example, on Google Pixel: **Phone → Settings → Take a Message → Off**).

Configuration and device status persist across reboots and normal firmware reflashes in the last 64 KiB of flash. Performing a full-chip erase resets everything back to defaults.

---

## 3. Setup & Usage via the tATA Android App

The Android companion app (`app/`) communicates over compact `$Tata/<base64url>` Protobuf SMS messages (defined in [proto/tata.proto](../proto/tata.proto)). See [Install Guide](install-guide.md#android-companion-app) for building and installing the APK.

### Initial Setup

1. Open **tATA** and tap **+** on the top device bar to open the device manager.
2. Tap **Grant** on any pending permissions (SMS, location, notifications). On Android 13+ sideloaded installs, allow restricted settings first (see [Install Guide](install-guide.md#sideloading-directly-on-android-13)).
3. Add a tracker device (up to **5 devices** supported):
   - **Device Name** (required, must be unique, e.g. *My Car*),
   - **Tracker SIM Phone Number** (you can pick it from Contacts via the contacts icon),
   - **SMS Password** (default `12345`).
4. Tap **Configure \<Device\> (SMS)** to open **Device configuration**:
   - Optionally tap **Load current config from device** to fetch the Pico's current settings.
   - Set **Alert Phone Number** (if the tracker has none yet, the app attempts to pre-fill your phone's main SIM number and notes it is not yet saved to the tracker; you can also pick from Contacts).
   - Set a **New SMS password** (recommended!) and adjust polls, interval, SMS retention, and alert toggles as desired.
   - Tap **Send config to device**. All shown fields are pushed in a single SMS (the password is only changed if you entered a new one). When the Pico confirms, the app automatically updates its local saved SMS password to match.

### Using the Map Screen

- **No surprise SMS costs:** Opening the app or switching trackers in the top dropdown never sends an SMS automatically—every SMS-sending button (on both the Map and Device Configuration screens) asks for confirmation in a dialog before sending.
- **Map overlays:**
  - **Blue dot:** your phone's current location (initial view zooms to a ~5 km radius around your phone).
  - **Blue circle + car marker:** the tracker's latest position and accuracy radius. When the Pico had no GPS fix, the app resolves the `AT+CENG` cell towers via [beaconDB](https://beacondb.net/) over the phone's internet and labels the marker and status chip **`(cell)`**.
  - **Green circle + park marker:** the active parking zone radius (minimum 150 m).
- **Top-left toggles:**
  - **Service (`S`):** turns periodic background checks on/off on the Pico (solid accent fill when on, muted when off).
  - **Park (`P`):** manually sets or clears the parking zone (solid accent fill when active, muted when off). To avoid setting a park zone without a real GPS fix, Park is only enabled when a GPS location is known (not cell-only) or a park zone is already active (so you can turn it off).
- **Top-right buttons:**
  - **Light / Dark theme:** switches MapLibre between OpenFreeMap *Liberty* and *Dark* styles.
  - **My Location (GPS crosshair):** centers the map on your phone.
  - **Refresh** *(separated below My Location)*: sends a refresh SMS to the selected tracker after confirmation.
- **Bottom-left action bar:**
  - **Navigate** (opens external maps navigation to the car), **Center on Car**, **Center on Park**, **Request Callback** (sends SMS asking the Pico to call you back for microphone monitoring), and **Direct Call** (calls the tracker SIM directly; the Pico auto-answers after 2 s if your number matches its Alert Phone Number).
- **Background alerts:** Incoming `$Tata/...` status SMS messages from any configured tracker update its cached state and post a per-device notification when the app is in the background; tapping the notification switches directly to that device.

---

## 4. Setup & Usage via Human-Readable SMS API

You can configure and control the Pico from any phone using plain-text `$tATA/...` SMS messages—no Android app required.

### Changing Configuration via SMS

Format (trailing `/` is optional):

```text
$tATA/config/<current_password>/<key>:<value>/<key>:<value>/...
```

- Only include the keys you want to change.
- Updates are **atomic**: if any key is unknown or out of range, nothing changes and the Pico replies with `Config error: <reason>`.
- On success, the Pico saves the configuration to flash and replies with the **full configuration (without the password)**.
- Wrong passwords are ignored silently.

**Recommended first SMS** (set your alert phone number and change the default password):

```text
$tATA/config/12345/phone:+36309998877/pass:54321/
```

**More examples:**

```text
$tATA/config/54321/dbg:off/polls:120/checksecs:3600/bat:off/powercall:off/keepsms:10
$tATA/config/54321/phone:/   # clears the alert phone number
$tATA/config/54321/phone:+36309998877/pass:54321/dbg:on/polls:60/checksecs:900/bat:on/powercall:on/keepsms:20/
```

**Example confirmation reply:**

```text
phone:+36309998877
dbg:on
polls:60
checksecs:900
bat:on
powercall:on
keepsms:20
service:on
```

### Operational SMS Commands

Format: `$tATA/<command>/<password>`

| SMS | Action |
| :--- | :--- |
| `$tATA/location/<password>` | Refreshes battery + location and replies with a Google Maps link, accuracy, battery %, timestamp, and park distance (or `Cells: ...` from `AT+CENG` if GPS has no fix) |
| `$tATA/call/<password>` | Calls the sender back (up to 5 minutes) for microphone monitoring |
| `$tATA/park on/<password>` | Sets the current GPS location as the parked zone (minimum 150 m radius; no-op if no GPS fix yet) |
| `$tATA/park off/<password>` | Clears the parked zone |
| `$tATA/service on/<password>` | Enables periodic background battery/location checks (persisted) |
| `$tATA/service off/<password>` | Disables periodic background checks (manual `$tATA/location` still works; persisted) |

### Resolving Cell-Tower SMS Replies (No GPS Fix)

When GPS cannot get a fix (for example in an underground garage), `$tATA/location/<password>` replies with the serving and strongest neighboring GSM cells in `<mcc>-<mnc>-<lac>-<cellid>@<dbm>` format (plus the last known GPS link if it fits in 160 chars):

```text
No GPS fix
Cells: 216-30-6699-15437@-73,216-30-6699-15438@-81
Bat: 85%, Service: on
Last: https://maps.google.com/?q=46.7624859,18.6304591
```

Paste the `Cells: ...` line (or the entire SMS) into [scripts/cell_locate.py](../scripts/cell_locate.py) (zero external dependencies—Python 3 stdlib only, queries the free no-API-key [beaconDB](https://beacondb.net/) API):

```shell
python3 scripts/cell_locate.py "Cells: 216-30-6699-15437@-73,216-30-6699-15438@-81"

# optional fallback using a free OpenCelliD API key:
python3 scripts/cell_locate.py --opencellid-key YOUR_KEY "Cells: 216-30-6699-15437@-73"
```

---

## 5. Known Limitations

- **Why `AT+CLBS` (SIMCom built-in GSM location) is not used:** SIM868's `AT+CLBS` command speaks a proprietary TCP protocol to SIMCom's free `lbs-simcom.com:3002` backend, which is unreliable outside China and consistently returns backend errors (`+CLBS: 1` *Location Failed* / `+CLBS: 7` *Other Error*) even over a working GPRS bearer. In addition, the SIM868's built-in SSL stack (`AT+HTTPSSL=1`) cannot reliably negotiate modern TLS 1.2/1.3 + SNI handshakes directly with public HTTPS geolocation APIs such as beaconDB or OpenCelliD. Instead, tATA queries raw serving/neighbor cell IDs locally via `AT+CENG` (requiring **no APN or mobile data** on the tracker SIM) and resolves them in the Android app or via [scripts/cell_locate.py](../scripts/cell_locate.py).
- **On-device parking & theft detection:** Because `AT+CENG` cell IDs are resolved off-device, automatic parking/theft detection relies on GPS fixes (complemented by `powercall` for ignition-on alerts).
- **Low-battery alerts require a synced clock:** To prevent SMS spam during brownout reboot loops, low-battery SMS alerts are only sent once the Pico's RTC has synced (from cellular `AT+CCLK?` / NITZ, a GPS fix, or an incoming SMS timestamp).
- **Android 13+ sideloading:** Sideloaded APKs installed via a browser/file manager must enable *Allow restricted settings* in *App info* before granting SMS permissions (installing via `adb install` bypasses this).
