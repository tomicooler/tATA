# tATA 3D-Printable Enclosure Blueprint

A compact, serviceable, automotive-ready 3D-printable enclosure for the **tATA** tracker (Raspberry Pi Pico + Waveshare Pico-SIM868 GSM/GPRS/GNSS module, internal LiPo battery, speaker, Bluetooth antenna, glued Micro-USB-to-USB-C adapter, and external GSM/GPS SMA antennas).

---

## 1. Design Goals & Requirements

1. **Compact & Clean** — Small footprint (`127.0 × 82.0 × 39.5 mm` assembled) with the tATA Android app logo (`tATA` + eye + sedan) cleanly engraved `0.60 mm` deep into the top face of the lid.
2. **Only 3 Exterior Openings** — Exactly **1** rectangular opening for the glued Micro-USB-to-USB-C adapter and **2** circular Ø 7.3 mm bulkhead holes for the GSM and GPS SMA pigtails. **No** acoustic vents for the speaker or microphone.
3. **Zero-Stress Cable Routing** — Clear sideways exit zones on both long edges of the SIM868 end for the GSM, BT, and GNSS u.FL coax cables, plus an unobstructed central channel underneath the SIM868 (between the untrimmed header pins) for the speaker and battery wires.
4. **Full Serviceability Without Unplugging** — Removing the top lid gives direct access to:
   - **BOOTSEL** button (facing straight up on the Pico)
   - **VBAT / USB** slide switch (in an open `18.0 mm` front service bay directly below the USB-C adapter)
   - **Nano-SIM slot** (slide the Pico+SIM868 stack `~8 mm` rearward along its guide posts to unplug from the glued Micro-USB adapter and lift straight out)
5. **90° GSM Antenna Alignment** — GSM SMA bulkhead is placed near the rear of the `-Y` long side wall so the external GSM antenna folds 90° flat along the side of the case without colliding with the GPS SMA jack, the USB-C plug, or the removable lid.
6. **Future-Proof Battery Bay** — Dedicated `68.4 × 36.4 × 33.5 mm` battery bay fits the current `52 × 15 × 8 mm` (600 mAh) LiPo with a removable drop-in spacer, and lays a **103450** (`~52–54 × 34.5 × 10.5 mm`, 2000–2100 mAh) LiPo pouch flat with clearance (as well as up to ~3000 mAh pouches or a single 18650 cell).
7. **100% Support-Free FDM Printing** — Every wall, gusset, clip, boss, and countersink prints flat with zero support material.

---

## 2. Component & Cable Inventory

Dimensions verified against the hardware photos (`case/pico-sim868-dimensions.jpg`, `case/no-case-1.jpg`, and `case/no-case-2.jpg`) and manual caliper/ruler measurements.

### Internal Components

| Component | Dimensions (L × W × H) | Cable Length | Placement & Notes |
|---|---|---|---|
| **Raspberry Pi Pico + Waveshare Pico-SIM868** | `76.15 × 24.00 × 30.0 mm` | — | Official Waveshare PCB is `76.15 × 24.00 mm` (measured `~7.4 × 2.4 × 3.0 cm` with untrimmed long header pins). Header row pitch `17.76 mm` (`~14 mm` clear under-board cable tunnel). |
| **Micro-USB (M) → USB-C (F) Adapter** | `27.0 × 11.0 × 6.0 mm` | — | `~6 mm` male tip plugs into Pico; `~21 mm` body extends forward through `-X` wall (`0.5 mm` proud outside) and is glued into a gusseted internal cradle. |
| **LiPo Battery (current)** | `52.0 × 15.0 × 8.0 mm` | `65 mm` | 600 mAh cell. Short cable exits SIM868 Battery JST (`-Y` edge), runs down between pins, and enters the `+Y` battery bay. Held snugly by optional drop-in spacer. |
| **LiPo / Li-Ion Battery (upgrade space)** | up to `68 × 36 × 31 mm` | `≥ 50 mm` | Remove drop-in spacer to fit a **103450** (2000–2100 mAh, `~52–54 × 34.5 × 10.5 mm`) flat, other 1000–3000 mAh pouch cells, or an 18650 cell. Short `50 mm` cables route directly behind the rear alignment post (`x_in ≈ 70–80 mm`). |
| **Enclosed Speaker** | `30.0 × 20.0 × 7.0 mm` | `160 mm` | Placed flat in the front-right pocket (`21.0 × 36.4 mm`), rotated so `30 mm` spans Y. Excess cable tucks above speaker or under SIM868. |
| **Bluetooth Antenna** | `Ø 5.0 × 59.0 mm` | `135 mm` | Cylindrical heat-shrink body + thin wire whip. Clips into dedicated floor channel along `-Y` plastic wall for clean RF separation from battery and SIM868 shield. |
| **GSM SMA Female Bulkhead Pigtail** | `Ø 7.0 mm` barrel (`1/4"-36` SMA) | `140 mm` | Mounts in `-Y` side wall near `+X` corner (`2.5 mm` wall thickness for full nut engagement). |
| **GPS SMA Female Bulkhead Pigtail** | `Ø 7.0 mm` barrel (`1/4"-36` SMA) | `140 mm` | Mounts in `+X` rear wall near `+Y` side (`2.5 mm` wall thickness for full nut engagement). |

### External Components

| Component | Dimensions | Notes |
|---|---|---|
| **External GSM Antenna** | Straight: `170 × 18 × 5 mm`<br>**90° bent**: `38 mm` base × `150 mm` blade | Mounts on `-Y` GSM SMA jack; folds 90° parallel along the `-Y` side of the case toward `-X`. |
| **External GPS Antenna** | `46 × 39 × 13 mm` puck + long coax | Screws onto `+X` rear GPS SMA jack. |

---

## 3. Coordinate System & Envelope

Origin `(0, 0, 0)` is at the **outer bottom-front-left** corner of the assembled enclosure:

- **`X` (Length, `0 .. 127.0 mm`)**: `-X` (`x = 0`) is the **USB-C end**; `+X` (`x = 127.0`) is the **SIM868 / GPS SMA end**.
- **`Y` (Width, `0 .. 82.0 mm`)**: `-Y` (`y = 0`) is the **BT / GSM side**; `+Y` (`y = 82.0`) is the **Speaker / Battery / GNSS side**.
- **`Z` (Height, `0 .. 39.5 mm`)**: `z = 0` is the **outer floor bottom**; `z = 36.5` is the **bottom shell rim**; `z = 39.5` is the **lid top face**.

> Internal coordinates `(x_in, y_in, z_in)` are offset by wall/floor thickness `t = 2.5 mm`:
> `x_in = x - 2.5` (`0 .. 122.0`), `y_in = y - 2.5` (`0 .. 77.0`), `z_in = z - 2.5` (`0 .. 34.0`).

### Key Dimensions Summary

| Parameter | Value | Notes |
|---|---|---|
| **External Envelope (L × W × H)** | `127.0 × 82.0 × 39.5 mm` | Bottom shell `36.5 mm` + Lid `3.0 mm` |
| **Internal Cavity (L × W × H)** | `122.0 × 77.0 × 34.0 mm` | Fits `30 mm` Pico+SIM868 stack with `4.0 mm` margin |
| **Wall & Floor Thickness** | `2.5 mm` | Fits standard SMA bulkhead lock washer + nut (`≤ 3.0 mm`) |
| **Lid Top Plate Thickness** | `3.0 mm` | Supports flush 45° M3 countersinks (`1.7 mm` seat) and `0.60 mm` engraved tATA logo (`2.40 mm` solid remaining) |
| **Lid Engraved Logo** | `68.0 × 50.2 mm`, `0.60 mm` deep | Vectorized from `app/tataicons/logo-watcher-sms-512x512.png`, centered at `(63.5, 41.0)` (3 layers @ `0.20 mm`) |
| **Lid Alignment Lip** | `1.8 mm` wide × `2.5 mm` deep | `0.25 mm` per-side clearance; keyed gap over USB-C cradle |
| **Outer Corner Fillet Radius** | `4.0 mm` | Smooth vertical corners |
| **Corner Screw Bosses (×4)** | `7.5 × 7.5 mm`, `Ø 2.8 mm × 14 mm` pilot | Centers at `(6.25, 6.25)`, `(120.75, 6.25)`, `(6.25, 75.75)`, `(120.75, 75.75)` |

---

## 4. Layout Diagrams

### Top-Down Internal Layout (Looking `-Z`, Lid Removed)

```text
                    x_in = 0        18       31.6              68      94.5  100      122 (mm)
                  +-----------------------------------------------------------------------+ y_in = 77
                  |[M3]   |       |                                            |     [M3] |
                  |       |SPEAKER|         EXPANDABLE BATTERY BAY             |          |
                  |  gap  |21x36mm|           68.4 x 36.4 x 33.5 mm            |  GNSS    |
                  |       |flat   |  (103450 flat, or 52x15x8 + drop-in spacer)|  coax   [O] GPS SMA
                  |       |7mm H  |                                            |  loop    |  (y_in=48)
                  +-------+---   -+--------------------------------------------+          | y_in = 40.6
                  |  open  |  P  |          |  P  |                            |          | y_in = 39.0
  USB-C Adapter  [=========]     |          |     |   PICO + SIM868 BAY        |  rear    |
  (y_in=26.5)     | cradle |  PICO (51 mm)  |     |   76.15 x 24.0 x 30 mm     |  slide   |
                  | & VBAT |  BOOTSEL (top) |     |   [SIM868 + u.FLs]         |  & coax  |
                  | switch |  P  |          |  P  |                            |  space   | y_in = 14.0
                  +--------+-----+----------+-----+----------------------------+          | y_in = 12.4
                  |        |                       (GSM & BT u.FL exit -Y)     |          |
                  |[M3]    | [==== BLUETOOTH ANTENNA (Ø5 x 59 mm) ====]        |     [M3] |
                  +--------------------------------------------------------[O]------------+ y_in = 0
                    -X (USB end)                                         GSM SMA          +X (Rear)
                                                                       (x_in=105)
                                                             <=== 90° GSM Antenna folds along -Y
```
*Legend: `[M3]` = corner screw boss, `P` = Pico alignment guide post (`H = 14 mm`), `[O]` = Ø 7.3 mm SMA bulkhead hole.*

### Side Cross-Section Along Pico Centerline (`y_in = 26.5 mm`)

```text
 z_abs (mm)
 39.5 +=======================================================================+  Lid (3.0 mm)
 36.5 +---[ ]----------------------------------------------------------[ ]----+  z_in = 34.0
      |  =====+  <-- USB-C Adapter (6 mm H, z_in=26..32)                      |
      |  [===]+===================[Pico PCB]=============+                    |  BOOTSEL facing UP
      |  \gusset  (18 mm open     | ||  ||  ||  ||  || | |  [SIM868 module]   |
      |   \45°    service bay)    | ||  ||  ||  ||  || | +------------+       |
 20.0 |           VBAT/USB sw -->[=]=========[SIM868 PCB]=============|  (O)  |  SMA holes z_in=17.5
      |                           | ||  ||  ||  ||  || |              |       |
      |             under-board   | ||  long pins   || |   rear coax  |       |
      |             cable tunnel  | ||  (to floor)  || |    (27.5 mm) |       |
  2.5 +---------------------------+--------------------+----------------------+  z_in = 0.0
  0.0 +=======================================================================+  Floor (2.5 mm)
      0  2.5    20.5                                              97.0      124.5 127.0 (x_abs)
```

### Signal & Power Routing Flow

```mermaid
flowchart LR
    USBC["External USB-C Cable"] --> Adapter["Glued Micro-USB/USB-C Adapter (-X wall)"]
    Adapter --> Pico["Raspberry Pi Pico (Micro-USB)"]
    Pico <--> SIM["Waveshare Pico-SIM868"]
    SIM -->|"Under-board pin tunnel (65 mm)"| Bat["LiPo Battery (+Y Bay)"]
    SIM -->|"Under-board pin tunnel (160 mm)"| Spk["Speaker (Front +Y Pocket)"]
    SIM -->|"Sideways -Y exit (135 mm)"| BT["Bluetooth Antenna (-Y Wall Clip)"]
    SIM -->|"Sideways -Y exit (140 mm)"| GSMSMA["GSM SMA Bulkhead (-Y Wall, x_in=105)"]
    GSMSMA --> GSMAnt["External GSM Antenna (90° along -Y)"]
    SIM -->|"Sideways +Y exit (140 mm)"| GPSSMA["GPS SMA Bulkhead (+X Wall, y_in=48)"]
    GPSSMA --> GPSAnt["External GPS Puck Antenna"]
```

---

## 5. Detailed Feature Specifications

### 5.1 External Port Cutouts

| Feature | Wall | Center `(abs / in)` | Cutout Size | Notes |
|---|---|---|---|---|
| **USB-C Adapter** | `-X` (`x = 0..2.5`) | `y = 29.0` (`y_in = 26.5`)<br>`z = 31.5` (`z_in = 29.0`) | `11.6 × 6.6 mm` | Fits `11 × 6 mm` adapter with `0.3 mm` clearance per side for glue. |
| **GSM SMA Bulkhead** | `-Y` (`y = 0..2.5`) | `x = 107.5` (`x_in = 105.0`)<br>`z = 20.0` (`z_in = 17.5`) | `Ø 7.3 mm` | `Ø 12 mm` flat clearance zone inside & outside for SMA nut/washer; clears rear boss by `3.5 mm`. |
| **GPS SMA Bulkhead** | `+X` (`x = 124.5..127.0`) | `y = 50.5` (`y_in = 48.0`)<br>`z = 20.0` (`z_in = 17.5`) | `Ø 7.3 mm` | `22.0 mm` clear internal depth behind battery bay divider. |

### 5.2 USB-C Gluing Cradle & Switch Service Bay

- **Shelf**: Projects `9.0 mm` inward from `-X` inner wall (`x_in = 0 .. 9.0 mm`), top surface at `z_in = 25.7 mm` (flush with the bottom edge of the `11.6 × 6.6 mm` cutout), width `14.8 mm` (`y_in = 19.1 .. 33.9 mm`).
- **Retaining Cheeks**: Two `1.6 mm` thick × `4.0 mm` tall side walls (`z_in = 25.7 .. 29.7 mm`) flank the adapter at `y_in = 19.1 .. 20.7` and `32.3 .. 33.9 mm` to register it accurately while gluing.
- **Support-Free 45° Gusset**: Triangular bracket underneath the shelf tapering from `(x_in = 9.0, z_in = 25.7)` back to `(x_in = 0.0, z_in = 16.7)`.
- **VBAT/USB Switch Clearance**: The SIM868 switch sits at `x_in ≈ 18.0 mm, z_in ≈ 11..14 mm`, leaving `9.0 mm` horizontal and `≥ 3 mm` vertical clear space from the gusset—accessible with a finger or small tool whenever the lid is open.

### 5.3 Internal Bays & Retention

- **Pico + SIM868 Bay (`y_in = 14.0 .. 39.0 mm`, width `25.0 mm`)**:
  - Guided by 4 vertical alignment posts (`10 mm` long × `1.6 mm` thick × `14 mm` tall) at `x_in = 22..32` and `58..68` on both sides (`y_in = 12.4..14.0` and `39.0..40.6`).
  - `26.0 mm` central side gap (`x_in = 32..58`) lets the battery and speaker wires exit from the under-board pin tunnel directly into the `+Y` compartments.
  - Completely open behind `x_in = 68 mm` so all three u.FL plugs have full sideways bend clearance.
- **Bluetooth Antenna Channel (`y_in = 0 .. 12.4 mm`)**:
  - Two floor-mounted retaining walls (`x_in = 22..28` and `56..62`, `y_in = 5.4..7.0`, `H = 7.0 mm`) form a `5.4 mm` wide cradle against the `-Y` wall for the `Ø 5.0 × 59.0 mm` BT antenna (`x_in = 12..71 mm`), leaving a `5.4 mm` parallel coax routing lane.
- **Speaker Pocket (`x_in = 9.1 .. 30.0 mm`, `y_in = 40.6 .. 77.0 mm`)**:
  - Bounded by a front stop rib (`x_in = 7.5..9.1`, `y_in = 46..68`, `H = 8 mm`) and a battery divider wall (`x_in = 30.0..31.6`, `y_in = 46..77`, `H = 14 mm`), with a `5.4 mm` wire notch at `y_in = 40.6..46.0`.
- **Expandable Battery Bay (`x_in = 31.6 .. 100.0 mm`, `y_in = 40.6 .. 77.0 mm`)**:
  - `68.4 × 36.4 × 33.5 mm` usable volume (`68.4 × 34.35 mm` above `z_in = 31.5 mm` inside the `+Y` lid lip).
  - Fits a **103450** LiPo (`~52–54 × 34.0–34.5 × 10.0–10.5 mm`, 2000–2100 mAh) **flat** on the floor with `~2 mm` width clearance, `~14 mm` length clearance for PCM/cable bend, and `> 20 mm` vertical clearance below the lid lip.
  - Rear stop wall at `x_in = 100.0..101.6`, `y_in = 46..77`, `H = 16 mm` prevents the battery from shifting into the GPS SMA bulkhead, while leaving a `5.4 mm` GNSS cable notch at `y_in = 40.6..46.0`.
  - **Drop-In Spacer (`tata_case_battery_spacer.stl`)**: Removable `8.5 mm` tall L-shaped filler (`67.6 × 35.6 × 8.5 mm`) placed against the front-outer walls of the battery bay, narrowing the active pocket to `53.6 × 16.0 mm` at the rear-inner corner (`x_in = 46..100, y_in = 41..57`, right next to the SIM868 Battery JST exit so the short `65 mm` battery cable never crosses the spacer). Lift it out when upgrading to a `103450` or other larger battery.

---

## 6. 3D Printing Guide

### Recommended Material (Important for Vehicles!)

> **Do NOT use standard PLA for permanent car installation.** Parked car cabins easily exceed `65–75 °C` in summer, causing PLA to warp and soften.

- **Best choices**: **PETG** (easy to print, withstands `~80 °C`), **ASA** (best UV/heat resistance, `~100 °C`), or **ABS**.
- **Color**: Matte black or dark grey for discreet automotive placement.

### Recommended Slicer Settings

| Setting | Value |
|---|---|
| **Nozzle** | `0.4 mm` |
| **Layer Height** | `0.20 mm` |
| **Perimeters / Walls** | `3` (or `4` for solid `2.5 mm` walls) |
| **Top / Bottom Layers** | `5` (`1.0 mm` solid shells) |
| **Infill** | `20–25%` Gyroid or Grid |
| **Supports** | **None (0%)** — all parts are pre-oriented support-free |
| **Brim** | Optional (`5 mm` outer brim recommended for ASA/ABS to prevent corner lift) |

### Print Orientations (Already Applied in the STL Files)

- `case/tata_case_bottom.stl` — Flat on outer floor (`Z = 0`), open cavity facing up.
- `case/tata_case_lid.stl` — **Pre-flipped upside-down** (outer top face with the `0.60 mm` engraved tATA logo flat on build plate `Z = 0`, alignment lip pointing up, 45° M3 countersinks widening downward cleanly with zero supports; `0.60 mm` = 3 layers at `0.20 mm` bridges cleanly on layer 4).
- `case/tata_case_battery_spacer.stl` — Flat on build plate (`Z = 0`).

---

## 7. Hardware BOM & Assembly Guide

### Additional Hardware Needed

- **2-part epoxy** or **cyanoacrylate (super glue)** (recommended over hot glue for car heat!) for securing the Micro-USB-to-USB-C adapter.
- **4× M3 × 10 mm** (or M3 × 12 mm) flat-head countersunk screws (self-tap directly into the `Ø 2.8 mm` corner pilot holes, or drill to `Ø 4.0 mm` for M3×5 brass heat-set inserts).
- Optional: **3–4 mm adhesive EVA foam pad** (a small square on the inside of the lid above the Pico's middle section—away from BOOTSEL—and/or lining the speaker and battery to eliminate automotive vibration rattle).

### Step-by-Step Assembly

1. **Dry-Fit First (Before Gluing)**
   - Insert your activated Nano-SIM card into the SIM868.
   - Plug the Micro-USB-to-USB-C adapter into the Pico's Micro-USB port.
   - Lower the Pico+SIM868 assembly into the central bay (`y_in = 14..39 mm`) and slide it forward so the USB-C adapter slides through the `-X` rectangular opening and rests on the internal cradle.
   - Verify the USB-C port sits slightly proud (`~0.5 mm`) of the outer wall and that the Pico+SIM868 slides `~8 mm` rearward to unplug cleanly.
2. **Glue the USB-C Adapter**
   - Apply a thin bead of epoxy along the cradle shelf and retaining cheeks (keep glue clear of the Micro-USB mating joint and the USB-C port interior).
   - Seat the adapter flush in the cradle with the Pico plugged in to guarantee exact alignment, and let cure undisturbed.
3. **Mount the SMA Bulkheads**
   - Feed the **GSM** SMA bulkhead pigtail through the `-Y` side wall hole (`x_in = 105 mm`), attach lock washer + hex nut on the outside, and tighten gently.
   - Feed the **GPS** SMA bulkhead pigtail through the `+X` rear wall hole (`y_in = 48 mm`), attach lock washer + hex nut, and tighten.
   - Route the coax cables cleanly in wide, stress-free curves to the `GSM` and `GNSS` u.FL connectors.
4. **Install Bluetooth Antenna, Speaker & Battery**
   - Press the **Bluetooth antenna** (`Ø 5 × 59 mm`) into the `-Y` wall cradle (`x_in = 12..71 mm`), wire whip pointing toward `-X`.
   - Route the **speaker** and **battery** wires through the under-board pin tunnel and out through the central `+Y` gap (`x_in = 32..58 mm`).
   - Place the **speaker** flat in the front-right pocket (`x_in = 9..30 mm`); coil slack cable neatly on top.
   - Drop in `tata_case_battery_spacer.stl` (for the 600 mAh cell) or omit it for a **103450** (laid flat with its cable end toward the rear-inner corner `x_in ≈ 70–85 mm`, routing directly behind the rear alignment post so even a `50 mm` cable reaches the SIM868 Battery JST with slack), and secure with a small piece of double-sided foam tape to stop rattle.
5. **Verify Controls & Close Lid**
   - Confirm you can toggle the **VBAT / USB** switch in the front bay and press **BOOTSEL** on top of the Pico.
   - Optional: stick a small `3 mm` EVA foam bumper on the underside of the lid above the Pico USB/chip area (avoiding BOOTSEL).
   - Seat the lid (keyed lip gap aligns over the USB-C port) and fasten with 4× M3×10 mm countersunk screws.
   - Attach the external **GSM antenna** (bend 90° so it runs neatly along the `-Y` side wall) and **GPS puck antenna**.

---

## 8. Files in `case/`

| File | Description |
|---|---|
| `case/blueprint.md` | This structured enclosure blueprint and assembly manual. |
| `case/tata_case_bottom.stl` | Ready-to-print main enclosure body (watertight binary STL). |
| `case/tata_case_lid.stl` | Ready-to-print lid, pre-flipped upside-down for support-free printing. |
| `case/tata_case_battery_spacer.stl` | Optional removable drop-in spacer for the `52 × 15 × 8 mm` battery. |
| `case/tata_case.scad` | Parametric OpenSCAD source for custom tweaks. |
| `case/generate_case.py` | Reproducible Python 3 + NumPy exact manifold STL generator & validator. |
