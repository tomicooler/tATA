#!/usr/bin/env python3
"""Resolve GSM cell tower info from a tATA SMS reply into coordinates.

Accepts either the full SMS text, the `Cells: ...` line, or one or more
`<mcc>-<mnc>-<lac>-<cellid>[@<dbm>]` tokens (decimal or `0x`-prefixed hex for
LAC and Cell ID). Uses the public, zero-API-key beaconDB geolocation API by
default, with an optional OpenCelliD fallback.

Examples:
    python3 scripts/cell_locate.py "Cells: 216-30-6699-15437@-73,216-30-6699-15438@-81"
    python3 scripts/cell_locate.py 216-30-0x1a2b-0x3c4d@-73
    python3 scripts/cell_locate.py --opencellid-key YOUR_KEY "Cells: 216-30-6699-15437@-73"
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
from typing import Any

BEACONDB_URL = "https://api.beacondb.net/v1/geolocate"
OPENCELLID_URL = "https://opencellid.org/cell/get"
USER_AGENT = "tATA-cell-locate/1.0 (https://github.com/tomicooler/tATA)"

CELL_TOKEN_RE = re.compile(
    r"(?P<mcc>\d+)-(?P<mnc>\d+)-(?P<lac>(?:0x)?[0-9a-fA-F]+)-(?P<cid>(?:0x)?[0-9a-fA-F]+)(?:@(?P<dbm>-?\d+))?"
)


def parse_int(value: str) -> int:
    return int(value, 16) if value.lower().startswith("0x") else int(value, 10)


def parse_cells(text: str) -> list[dict[str, Any]]:
    towers: list[dict[str, Any]] = []
    seen: set[tuple[int, int, int, int]] = set()
    for match in CELL_TOKEN_RE.finditer(text):
        mcc = int(match.group("mcc"), 10)
        mnc = int(match.group("mnc"), 10)
        lac = parse_int(match.group("lac"))
        cid = parse_int(match.group("cid"))
        key = (mcc, mnc, lac, cid)
        if key in seen:
            continue
        seen.add(key)

        tower: dict[str, Any] = {
            "radioType": "gsm",
            "mobileCountryCode": mcc,
            "mobileNetworkCode": mnc,
            "locationAreaCode": lac,
            "cellId": cid,
        }
        if match.group("dbm") is not None:
            tower["signalStrength"] = int(match.group("dbm"), 10)
        towers.append(tower)
    return towers


def query_beacondb(towers: list[dict[str, Any]], timeout: float = 10.0) -> dict[str, Any] | None:
    payload = json.dumps({"cellTowers": towers}).encode("utf-8")
    req = urllib.request.Request(
        BEACONDB_URL,
        data=payload,
        method="POST",
        headers={
            "Content-Type": "application/json",
            "User-Agent": USER_AGENT,
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            data = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as err:
        if err.code == 404:
            return None
        raise
    loc = data.get("location")
    if not isinstance(loc, dict) or "lat" not in loc or "lng" not in loc:
        return None
    return {
        "provider": "beaconDB",
        "lat": float(loc["lat"]),
        "lon": float(loc["lng"]),
        "accuracy": float(data.get("accuracy", 1000.0)),
    }


def query_opencellid(
    tower: dict[str, Any], api_key: str, timeout: float = 10.0
) -> dict[str, Any] | None:
    params = urllib.parse.urlencode(
        {
            "key": api_key,
            "mcc": tower["mobileCountryCode"],
            "mnc": tower["mobileNetworkCode"],
            "lac": tower["locationAreaCode"],
            "cellid": tower["cellId"],
            "radio": "GSM",
            "format": "json",
        }
    )
    req = urllib.request.Request(
        f"{OPENCELLID_URL}?{params}",
        headers={"User-Agent": USER_AGENT},
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    if "lat" not in data or "lon" not in data:
        return None
    return {
        "provider": "OpenCelliD",
        "lat": float(data["lat"]),
        "lon": float(data["lon"]),
        "accuracy": float(data.get("range", 1000.0)),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Look up approximate coordinates for tATA GSM cell tower SMS replies."
    )
    parser.add_argument(
        "input",
        nargs="*",
        help="SMS text, 'Cells: ...' line, or mcc-mnc-lac-cid[@dbm] tokens (reads stdin if omitted).",
    )
    parser.add_argument(
        "--provider",
        choices=["beacondb", "opencellid"],
        default="beacondb",
        help="Primary geolocation provider (default: beacondb, no API key required).",
    )
    parser.add_argument(
        "--opencellid-key",
        default=None,
        help="Optional OpenCelliD API key (used as fallback or with --provider opencellid).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the parsed beaconDB JSON request without sending a network request.",
    )
    args = parser.parse_args(argv)

    raw_text = " ".join(args.input) if args.input else sys.stdin.read()
    towers = parse_cells(raw_text)
    if not towers:
        print(
            "Error: no valid cell tower entries found (expected mcc-mnc-lac-cid[@dbm]).",
            file=sys.stderr,
        )
        return 2

    if args.dry_run:
        print(json.dumps({"cellTowers": towers}, indent=2))
        return 0

    result: dict[str, Any] | None = None
    try:
        if args.provider == "beacondb":
            result = query_beacondb(towers)
            if result is None and args.opencellid_key:
                result = query_opencellid(towers[0], args.opencellid_key)
        else:
            if not args.opencellid_key:
                print("Error: --opencellid-key is required with --provider opencellid.", file=sys.stderr)
                return 2
            result = query_opencellid(towers[0], args.opencellid_key)
    except urllib.error.URLError as err:
        print(f"Network error: {err}", file=sys.stderr)
        return 1

    if result is None:
        print("No matching location found for the provided cell tower(s).", file=sys.stderr)
        return 1

    lat = result["lat"]
    lon = result["lon"]
    acc = result["accuracy"]
    print(f"Provider : {result['provider']} ({len(towers)} cell(s))")
    print(f"Location : {lat:.6f}, {lon:.6f} (±{acc:.0f} m)")
    print(f"Google   : https://maps.google.com/?q={lat:.6f},{lon:.6f}")
    print(f"OSM      : https://www.openstreetmap.org/?mlat={lat:.6f}&mlon={lon:.6f}#map=15/{lat:.6f}/{lon:.6f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
