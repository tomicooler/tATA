use defmt::info;

use core::num::ParseFloatError;
use core::num::ParseIntError;
use core::str::Utf8Error;

use alloc::collections::vec_deque::VecDeque;
use alloc::format;
use alloc::string::String;
use fasttime::{Date, DateTime, OffsetDateTime, Time, UtcOffset};
use libm::{asin, cos, pow, sin, sqrt};

use crate::location::Location;

/// Minimum Unix timestamp in milliseconds considered a validly synced RTC clock
/// (`2024-01-01T00:00:00Z`). Unsynced RP2040/RP2350 (year 2000) and SIM868 (year 2004)
/// clocks fall well below this threshold.
pub const MIN_VALID_UNIX_MILLIS: i64 = 1_704_067_200_000;

pub fn is_valid_unix_millis(unix_millis: i64) -> bool {
    unix_millis >= MIN_VALID_UNIX_MILLIS
}

/// Parses a SIM800/SIM868 GSM timestamp (`"yy/MM/dd,hh:mm:ss±zz"`, where `zz` is quarter-hours
/// offset from UTC, e.g. `"26/01/10,17:25:32+04"`) into UTC Unix milliseconds.
pub fn parse_gsm_timestamp_millis(raw: &str) -> Option<i64> {
    let s = raw.trim().trim_matches('"');
    if !s.is_ascii() || s.len() != 20 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[2] != b'/'
        || bytes[5] != b'/'
        || bytes[8] != b','
        || bytes[11] != b':'
        || bytes[14] != b':'
    {
        return None;
    }

    let year: i32 = s[0..2].parse().ok()?;
    let month: u8 = s[3..5].parse().ok()?;
    let day: u8 = s[6..8].parse().ok()?;
    let hour: u8 = s[9..11].parse().ok()?;
    let minute: u8 = s[12..14].parse().ok()?;
    let second: u8 = s[15..17].parse().ok()?;
    let sign = match bytes[17] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let tz_quarters: i32 = s[18..20].parse().ok()?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
        || tz_quarters > 56
    {
        return None;
    }

    let utc_offset_seconds = sign * tz_quarters * 15 * 60;
    let utc_offset = UtcOffset::from_seconds(utc_offset_seconds).ok()?;
    let offset_dt = OffsetDateTime {
        utc: DateTime {
            date: Date {
                year: 2000 + year,
                month,
                day,
            },
            time: Time {
                hour,
                minute,
                second,
                nanosecond: 0,
            },
        },
        offset: utc_offset,
    };

    Some(
        (offset_dt.unix_timestamp_nanos() / 1_000_000) as i64
            - (offset_dt.offset.as_seconds() as i64) * 1_000,
    )
}

/// Formats a UTC Unix millisecond timestamp as a SIM800/SIM868 `AT+CCLK` value
/// (`"yy/MM/dd,hh:mm:ss+00"`). Returns `None` if outside years `2000..=2099`.
pub fn format_gsm_utc_timestamp(unix_millis: i64) -> Option<atat::heapless::String<20>> {
    let secs = unix_millis.div_euclid(1000);
    let dt = DateTime::from_unix_timestamp(secs, 0).ok()?;
    if !(2000..=2099).contains(&dt.date.year) {
        return None;
    }
    let formatted = format!(
        "{:02}/{:02}/{:02},{:02}:{:02}:{:02}+00",
        dt.date.year - 2000,
        dt.date.month,
        dt.date.day,
        dt.time.hour,
        dt.time.minute,
        dt.time.second,
    );
    atat::heapless::String::<20>::try_from(formatted.as_str()).ok()
}

// https://stackoverflow.com/questions/27928/calculate-distance-between-two-latitude-longitude-points-haversine-formula
pub fn get_distance_in_meters(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let earth_radius_in_meters = 6371000f64;

    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let a = pow(sin(d_lat / 2.0f64), 2f64)
        + pow(sin(d_lon / 2.0f64), 2f64) * cos(lat1.to_radians()) * cos(lat2.to_radians());
    let c = 2.0f64 * asin(sqrt(a));
    earth_radius_in_meters * c
}

pub fn is_distance_big_enough(l1: &Location, l2: &Location) -> bool {
    get_distance_in_meters(l1.latitude, l1.longitude, l2.latitude, l2.longitude)
        > (l1.accuracy + l2.accuracy)
}

// https://gis.stackexchange.com/questions/111004/translating-hdop-pdop-and-vdop-to-metric-accuracy-from-given-nmea-strings
pub fn estimate_gps_accuracy(pdop: f64) -> f64 {
    // Accuracy 2.5m CEP (circular error probable)
    2.5 * pdop
}

pub fn as_tokens(input: String, delimiter: &'static str) -> VecDeque<String> {
    let parts = input.split(delimiter);
    let mut tokens = VecDeque::new();
    for part in parts {
        tokens.push_back(String::from(part));
    }
    tokens
}

pub fn bytes_to_string<const N: usize>(
    bytes: &atat::heapless_bytes::Bytes<N>,
) -> atat::heapless::String<N> {
    let mut data = atat::heapless::Vec::<u8, N>::new();
    for c in bytes.into_iter() {
        let _ = data.push(*c);
    }
    atat::heapless::String::<N>::from_utf8(data).unwrap()
}

pub fn truncate_to_heapless<const N: usize>(s: &str) -> atat::heapless::String<N> {
    let mut out = atat::heapless::String::<N>::new();
    for ch in s.chars() {
        if out.push(ch).is_err() {
            break;
        }
    }
    out
}

extern crate atat;

#[allow(dead_code)] // inner error preserved for debugging; converted to atat::Error by callers
pub struct AtatError(atat::Error);

impl From<ParseFloatError> for AtatError {
    fn from(_: ParseFloatError) -> Self {
        AtatError(atat::Error::Parse)
    }
}

impl From<ParseIntError> for AtatError {
    fn from(_: ParseIntError) -> Self {
        AtatError(atat::Error::Parse)
    }
}

impl From<()> for AtatError {
    fn from(_: ()) -> Self {
        AtatError(atat::Error::Parse)
    }
}

impl From<Utf8Error> for AtatError {
    fn from(_: Utf8Error) -> Self {
        AtatError(atat::Error::Parse)
    }
}

impl From<atat::Error> for AtatError {
    fn from(value: atat::Error) -> Self {
        AtatError(value)
    }
}

impl From<atat::serde_at::de::Error> for AtatError {
    fn from(_: atat::serde_at::de::Error) -> Self {
        AtatError(atat::Error::Parse)
    }
}

pub async fn send_command_logged<T: atat::asynch::AtatClient, U: atat::AtatCmd>(
    client: &mut T,
    command: &U,
    context: &str,
) -> Result<<U as atat::AtatCmd>::Response, atat::Error> {
    info!("SENDING COMMAND: {}", context);
    let r = client.send(command).await;
    match r.as_ref() {
        Ok(_) => info!("  OK"),
        Err(e) => info!("  ERROR: {:?}", e),
    }
    r
}

/// Sends an AT command via `send_command_logged`, retrying up to `attempts` total times on error
/// (e.g. a transient UART framing error or timeout during GSM registration bursts).
pub async fn send_command_logged_retry<T: atat::asynch::AtatClient, U: atat::AtatCmd>(
    client: &mut T,
    command: &U,
    context: &str,
    attempts: u8,
) -> Result<<U as atat::AtatCmd>::Response, atat::Error> {
    let total = attempts.max(1);
    let mut last_err = atat::Error::Timeout;
    for _ in 0..total {
        match send_command_logged(client, command, context).await {
            Ok(resp) => return Ok(resp),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_distance_in_meters() {
        assert_eq!(
            72519.74444090424f64,
            get_distance_in_meters(46.7624859f64, 18.6304591f64, 47.1258945f64, 17.8372091f64)
        );
        assert_eq!(
            0f64,
            get_distance_in_meters(46.7624859f64, 18.6304591f64, 46.7624859f64, 18.6304591f64)
        );
    }

    #[test]
    fn test_truncate_to_heapless() {
        assert_eq!(truncate_to_heapless::<5>("abcdef").as_str(), "abcde");
        // 'é' is 2 bytes in UTF-8, so capacity 4 fits "aéb" (4 bytes), capacity 3 fits "aé" (3 bytes), capacity 2 fits "a"
        assert_eq!(truncate_to_heapless::<2>("aéb").as_str(), "a");
        assert_eq!(truncate_to_heapless::<3>("aéb").as_str(), "aé");
        assert_eq!(truncate_to_heapless::<4>("aéb").as_str(), "aéb");
    }

    #[test]
    fn test_parse_and_format_gsm_timestamp() {
        // 2026-01-10T17:25:32+01:00 -> 2026-01-10T16:25:32Z
        let ms = parse_gsm_timestamp_millis("26/01/10,17:25:32+04").unwrap();
        assert_eq!(ms, 1_768_062_332_000);
        assert!(is_valid_unix_millis(ms));
        assert_eq!(
            format_gsm_utc_timestamp(ms).unwrap().as_str(),
            "26/01/10,16:25:32+00"
        );

        // Quoted with negative offset: 2026-01-10T11:25:32-05:00 -> 2026-01-10T16:25:32Z
        assert_eq!(
            parse_gsm_timestamp_millis("\"26/01/10,11:25:32-20\"").unwrap(),
            1_768_062_332_000
        );

        // Unsynced SIM868 default clock (year 2004) parses, but is not a valid synced time.
        let unsynced = parse_gsm_timestamp_millis("04/01/01,00:00:10+00").unwrap();
        assert!(!is_valid_unix_millis(unsynced));

        assert!(parse_gsm_timestamp_millis("").is_none());
        assert!(parse_gsm_timestamp_millis("26/13/01,00:00:00+00").is_none());
    }
}
