#!/usr/bin/env sh
set -eu

SCRIPT_DIR="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"

download() {
    url="$1"
    filename="${url##*/}"
    dest="$SCRIPT_DIR/$filename"

    if [ -s "$dest" ]; then
        printf 'Skipping %s (already exists)\n' "$filename"
        return 0
    fi

    printf 'Downloading %s...\n' "$filename"
    tmp="$dest.tmp"
    if ! curl -fSL -o "$tmp" "$url"; then
        rm -f "$tmp"
        return 1
    fi
    mv "$tmp" "$dest"
}

download "https://files.waveshare.com/upload/2/26/SIM800_Series_AT_Command_Manual_V1.11.pdf"
download "https://www.waveshare.com/w/upload/a/a0/SIM800_Series_GSM_Location_Application_Note_V1.03.pdf"
download "https://files.waveshare.com/upload/6/65/SIM868_Series_GNSS_Application_Note_V1.02.pdf"
download "https://www.waveshare.com/w/upload/2/29/SIM868_Series_Hardware_Design_V1.07.pdf"
