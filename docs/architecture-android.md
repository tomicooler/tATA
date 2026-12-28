# Android Companion App Architecture (`app/`)

The tATA Android companion app is a modern **Kotlin / Jetpack Compose / Material 3 / MapLibre** application (`compileSdk 36`, `minSdk 26`, JDK 17+) built as a sideloadable APK. It communicates with one or more Pico trackers over SMS using the shared Protobuf v3 schema in [proto/tata.proto](../proto/tata.proto) and resolves fallback GSM cell-tower observations over HTTPS via [beaconDB](https://beacondb.net/).

## Package & File Layout

```text
app/app/src/main/java/com/tomicooler/tata/app/
├── TataApplication.kt         # Initializes MapLibre SDK and AppContainer singleton
├── AppContainer.kt            # Lightweight manual DI (TataPreferences, SmsSender, CommandDispatcher)
├── MainActivity.kt            # Edge-to-edge host, Compose NavHost, notification deep-linking
├── protocol/
│   └── TataProtocol.kt        # `$Tata/<base64url_nopad>` Protobuf v3 codec & command builders
├── sms/
│   ├── SmsSender.kt           # Android SmsManager wrapper (multipart-safe, permission-checked)
│   ├── CommandDispatcher.kt   # Encodes TataCommand SMS and records per-device pending messages
│   └── SmsReceiver.kt         # BroadcastReceiver: reassembles SMS, routes by device, calls BeaconDbClient
├── data/
│   ├── TataPreferences.kt     # Preferences DataStore (up to 5 devices, map theme, cached state)
│   ├── BeaconDbClient.kt      # Zero-dependency HTTPS client for api.beacondb.net/v1/geolocate
│   ├── NotificationHelper.kt  # Per-device high-priority alert notifications (deep-link to device)
│   ├── PhoneLocationProvider.kt # Phone GPS/network location Flow + 5 km bounding-box helper
│   └── OwnPhoneNumberProvider.kt # Best-effort main SIM phone number lookup (READ_PHONE_NUMBERS)
└── ui/
    ├── MainViewModel.kt       # StateFlow<TataUiState>, Toast SharedFlow, user action handlers
    ├── MapScreen.kt           # MapLibre view, accuracy/phone layers, device selector & action bar
    ├── SettingsScreen.kt      # Multi-device manager (add/edit/delete up to 5) & permission prompts
    ├── DeviceConfigScreen.kt  # Remote SMS config loader/editor with validation & Contacts picker
    ├── ContactPhonePicker.kt  # System ContactsContract phone picker + number sanitization
    └── theme/Theme.kt         # Material 3 light/dark theme
```

## End-to-End Data Flow

```mermaid
flowchart LR
    UI["Compose UI (Map / Settings / Config)"] --> VM["MainViewModel"]
    VM --> Dispatch["CommandDispatcher"]
    Dispatch -->|"SEND_SMS ($Tata/...)"| SmsOut["SmsSender"]
    SmsOut --> Net["GSM SMS"]
    Net -->|"RECEIVE_SMS ($Tata/...)"| Rx["SmsReceiver"]
    Rx -->|"if cell_towers present"| BDB["BeaconDbClient (HTTPS api.beacondb.net)"]
    BDB -->|"lat, lon, accuracy"| Rx
    Rx --> Store["TataPreferences (DataStore)"]
    Rx -->|"when backgrounded"| Notif["NotificationHelper"]
    Store -->|"Flow<TataUiState>"| VM --> UI
```

## Multi-Device State & Persistence (`TataPreferences.kt`)

- Backed by Jetpack **Preferences DataStore** (`name = "tata"`).
- Stores up to **`MAX_DEVICES = 5`** independent tracker devices, each identified by a UUID with namespaced preference keys (`dev_<uuid>_*`):
  - **Identity:** `name` (required, case-insensitively unique), `pairPhoneNumber` (required, normalized-unique tracker SIM number), `smsPassword` (default `"12345"`).
  - **Cached location & status:** `CarState` (`latitude`, `longitude`, `accuracyMeters`, `battery`, `timestampMs`, `isCellEstimate`), `ParkState` (`latitude`, `longitude`, `accuracyMeters`), `serviceEnabled`, `lastUpdateMs`, `lastEventType`, `pendingStatusMessage`.
  - **Cached remote device config:** `DeviceConfigState` (`phoneNumber`, `serviceEnabled`, `locatorPollCount`, `checkPeriodSeconds`, `callAfterBoot`, `debugAlerts`, `batteryAlerts`, `detectParking`, `keepNSms`), `isConfigLoading`, `lastConfigError`, and `PendingConfigChange` (so a confirmed password change automatically updates the local `smsPassword` without locking the user out).
- **Global preferences:** `selected_device_id` and `map_dark_theme` (`Boolean?`; defaults to system dark theme until toggled).
- **Zero automatic SMS cost:** Loading the app or switching devices in the dropdown only reads cached DataStore state and never sends an SMS automatically.

## Wire Protocol & SMS Handling

### Encoding & Decoding (`TataProtocol.kt`)
- Compiles [proto/tata.proto](../proto/tata.proto) via `protobuf-gradle-plugin` (`java` + `kotlin` `lite` builtins).
- Wire format: `"$Tata/" + Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)` with strict `version == 1` validation.
- Shared golden vectors in [TataProtocolTest.kt](../app/app/src/test/java/com/tomicooler/tata/app/TataProtocolTest.kt) verify byte-for-byte interoperability against the Rust firmware's `protocol::tests` output.

### Incoming SMS Pipeline (`SmsReceiver.kt`)
1. Listens for `Telephony.Sms.Intents.SMS_RECEIVED_ACTION` and calls `goAsync()` to process on `Dispatchers.IO`.
2. Reassembles multipart SMS segments grouped by `displayOriginatingAddress`.
3. Matches the sender against all configured devices using `PhoneNumberUtils.areSamePhoneNumber` (API 31+) / `PhoneNumberUtils.compare` (API 26–30).
4. Decodes `ProtectorEvent`:
   - **`STATUS`:** Calls `prefs.applyStatusUpdate(device.id, event.status)`. If `cellTowersList` is non-empty (Pico had no GPS fix), queries `BeaconDbClient.geolocate(cellTowersList)`:
     - On success, calls `prefs.applyCellLocation(...)` setting `isCellEstimate = true` (using `event.status.battery` or fallback `carLocation.battery`).
     - If offline or unmatched, sets `pendingStatusMessage` to `"No GPS fix · Cells: <mcc>-<mnc>-<lac>-<cid>@<dbm>,..."` so the raw cell IDs remain visible.
     - If the app is backgrounded (`ProcessLifecycleOwner`), posts a per-device notification via `NotificationHelper` whose `PendingIntent` passes `EXTRA_DEVICE_ID` back to `MainActivity` (`launchMode="singleTop"`).
   - **`CONFIG`:** Saves `DeviceConfig`, clears loading/error state, and commits any pending SMS password change.
   - **`CONFIG_ERROR`:** Persists the firmware's rejection reason for display on `DeviceConfigScreen`.

## Cell-Tower Geolocation (`BeaconDbClient.kt`)

- Uses standard library `java.net.HttpURLConnection` (3.5 s connect / 4 s read timeout, bounded to 6 s inside `SmsReceiver.goAsync` to stay well under Android's 10 s broadcast limit, with no third-party HTTP dependencies) to `POST` GSM `cellTowers` JSON to `https://api.beacondb.net/v1/geolocate` (MLS/Ichnaea-compatible, free, no API key required).
- Serialization and JSON parsing are implemented in pure Kotlin (not `org.json`) so they run identically in JVM unit tests and on Android.
- Raw `accuracy` from beaconDB is displayed directly without additional widening and labeled `(cell)` in the status card and car marker.

## Map UI & Layers (`MapScreen.kt`)

- **Map tiles:** Uses **MapLibre Android** with OpenFreeMap vector styles (`liberty` for light mode, `dark` for dark mode) — no Google Maps API key required.
- **Layered rendering order (re-attached on style switch):**
  1. **Park accuracy circle** (`PARK_ACCURACY_SOURCE_ID`): green translucent `FillLayer` + 2 px `LineLayer` (`park.accuracyMeters` radius).
  2. **Car accuracy circle** (`CAR_ACCURACY_SOURCE_ID`): blue translucent `FillLayer` + 2 px `LineLayer` (`car.accuracyMeters` radius).
  3. **Phone live location dot** (`PHONE_LOCATION_SOURCE_ID`): Google Maps-style blue halo + white-bordered blue dot (`CircleLayer`) driven by `PhoneLocationProvider.locationUpdates`.
  4. **Car & Park markers:** MapLibre annotations with title, accuracy, and battery snippet.
- **Initial camera:** Zooms to a ~5 km bounding box around the phone's current location on startup (`PhoneLocationProvider.boundingBoxForRadius`), falling back to the selected device if phone location is unavailable.
- **Controls:**
  - Top bar: `DeviceSelectorBar` dropdown + `+` button (opens `SettingsScreen`).
  - Top-left: high-contrast **Service (`S`)** toggle (solid `primary` fill when on) and **Park (`P`)** toggle (solid `secondary` fill when on; `canTogglePark` disables Park unless a real GPS fix `!car.isCellEstimate` is known or a park zone is already active so you can turn it off).
  - Top-right: **Light/Dark map theme**, **My Location** (GPS recenter), extra vertical spacing, and **Refresh location** (SMS).
  - Bottom-left: `StatusCard` (`Battery XX% · ±YYm [(cell)]`, relative update time, pending status) + high-contrast action buttons (**Navigate**, **Center Car**, **Center Park**, **Request Callback SMS**, **Direct Call**).
  - **SMS confirmation dialogs:** Every SMS-sending button on `MapScreen` (`Service`, `Park`, `Refresh`, `Call Me`) and `DeviceConfigScreen` (`Load current config`, `Send config`) asks for confirmation in an `AlertDialog` naming the target device before dispatching an SMS.

## Remote Device Configuration (`DeviceConfigScreen.kt`)

- Lets the user load current settings from the Pico (`GetConfig`) or push settings (`SetConfig`).
- **Always sends all 8 shown fields** (phone, polls `1..300`, check interval `1..1440` min, keep SMS `1..100`, debug/battery/bootcall/parking toggles) while keeping `smsPassword` optional (sent only if non-empty). This avoids stale-cache lockouts after flash erases or human SMS edits while still fitting in a single ~65-character SMS.
- **Alert Phone Number helpers:** Includes a system Contacts picker (`ContactPhonePicker.kt`) and automatically pre-fills the phone's main SIM number via `OwnPhoneNumberProvider` when the tracker's configured alert phone is empty (with a supporting note indicating it is not yet saved to the tracker).

## Permissions & Testing

- **Permissions (`AndroidManifest.xml`):** `RECEIVE_SMS`, `SEND_SMS`, `CALL_PHONE` (falls back to `ACTION_DIAL` if denied), `READ_PHONE_NUMBERS` (optional, for pre-filling own number), `POST_NOTIFICATIONS` (Android 13+), `ACCESS_COARSE_LOCATION` / `ACCESS_FINE_LOCATION` (for phone dot & initial zoom), `INTERNET` / `ACCESS_NETWORK_STATE` (MapLibre tiles & beaconDB).
- **Unit tests (`./gradlew testDebugUnitTest`):**
  - `TataProtocolTest` — golden Protobuf vectors shared with `pico-lib`, Base64URL safety, malformed payload rejection.
  - `TataPreferencesTest` — multi-device CRUD, 5-device cap, uniqueness validation, state isolation, `PhoneLocationProvider` bounding box, contact phone sanitization, dark theme persistence, `buildConfigUpdate`, `BeaconDbClient` JSON serialization/parsing, `isCellEstimate` persistence, and `canTogglePark` gating.
