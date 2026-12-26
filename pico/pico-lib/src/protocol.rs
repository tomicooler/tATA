use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use fasttime::DateTime;
use prost::Message;

use crate::utils;

pub const PROTOCOL_PREFIX: &str = "$Tata";
pub const PROTOCOL_VERSION: u32 = 1;

pub mod proto {
    include!(concat!(env!("OUT_DIR"), "/tata.v2.rs"));
}

pub use proto::protector_event::Payload;
pub use proto::tata_command::Action;
pub use proto::{
    CarLocation, CellTower, ConfigUpdate, DeviceConfig, EventType, ParkLocation, Position,
    ProtectorEvent, StatusUpdate, TataCommand,
};

/// Encodes a `ProtectorEvent` as `"$Tata/<base64url_nopad>"`.
pub fn encode_event(event: &ProtectorEvent) -> String {
    let mut buf = Vec::with_capacity(event.encoded_len());
    event.encode(&mut buf).expect("protobuf encode into Vec");
    let encoded = URL_SAFE_NO_PAD.encode(buf);
    format!("{PROTOCOL_PREFIX}/{encoded}")
}

/// Encodes a `TataCommand` as `"$Tata/<base64url_nopad>"`.
pub fn encode_command(cmd: &TataCommand) -> String {
    let mut buf = Vec::with_capacity(cmd.encoded_len());
    cmd.encode(&mut buf).expect("protobuf encode into Vec");
    let encoded = URL_SAFE_NO_PAD.encode(buf);
    format!("{PROTOCOL_PREFIX}/{encoded}")
}

/// Decodes a Base64URL-encoded `TataCommand` payload (without the `"$Tata/"` prefix).
pub fn decode_command_payload(payload_b64: &str) -> Result<TataCommand, &'static str> {
    let bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| "invalid base64url")?;
    let cmd = TataCommand::decode(bytes.as_slice()).map_err(|_| "invalid protobuf")?;
    if cmd.version != PROTOCOL_VERSION {
        return Err("unsupported protocol version");
    }
    Ok(cmd)
}

/// Decodes a full `"$Tata/<base64url_nopad>"` `ProtectorEvent` SMS body.
pub fn decode_event(sms_body: &str) -> Result<ProtectorEvent, &'static str> {
    let payload_b64 = sms_body
        .strip_prefix(PROTOCOL_PREFIX)
        .and_then(|s| s.strip_prefix('/'))
        .ok_or("missing $Tata/ prefix")?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| "invalid base64url")?;
    let event = ProtectorEvent::decode(bytes.as_slice()).map_err(|_| "invalid protobuf")?;
    if event.version != PROTOCOL_VERSION {
        return Err("unsupported protocol version");
    }
    Ok(event)
}

/// Human-readable SMS commands sent with the `"$tATA/<command>/<password>"` prefix.
#[derive(Debug, PartialEq, Eq)]
pub enum HumanCommand {
    Location,
    Call,
    Park(bool),
    Service(bool),
}

pub fn parse_human_command(command: &str) -> Result<HumanCommand, &'static str> {
    match command {
        "location" => Ok(HumanCommand::Location),
        "call" => Ok(HumanCommand::Call),
        "park on" => Ok(HumanCommand::Park(true)),
        "park off" => Ok(HumanCommand::Park(false)),
        "service on" => Ok(HumanCommand::Service(true)),
        "service off" => Ok(HumanCommand::Service(false)),
        _ => Err("invalid command"),
    }
}

fn format_unix_timestamp_ms(timestamp_ms: i64) -> String {
    let secs = timestamp_ms.div_euclid(1000);
    let nanos = (timestamp_ms.rem_euclid(1000)) as i32 * 1_000_000;
    match DateTime::from_unix_timestamp(secs, nanos) {
        Ok(dt) => format!("{dt}"),
        Err(_) => format!("{timestamp_ms}millis"),
    }
}

fn create_maps_link(pos: &Position) -> String {
    format!(
        "https://maps.google.com/?q={},{}",
        pos.latitude, pos.longitude
    )
}

/// Formats a `StatusUpdate` as a human-readable SMS reply.
pub fn format_human_status(status: &StatusUpdate) -> String {
    if !status.cell_towers.is_empty() {
        let mut ret = String::from("No GPS fix\nCells: ");
        for (i, cell) in status.cell_towers.iter().take(3).enumerate() {
            if i > 0 {
                ret.push(',');
            }
            ret.push_str(
                format!(
                    "{}-{}-{}-{}@{}",
                    cell.mcc, cell.mnc, cell.lac, cell.cell_id, cell.signal_dbm
                )
                .as_str(),
            );
        }
        ret.push('\n');

        let battery = status
            .battery
            .or_else(|| status.car_location.as_ref().map(|c| c.battery));
        if let Some(bat) = battery {
            ret.push_str(format!("Bat: {:.0}%", bat * 100.0f32).as_str());
            if let Some(enabled) = status.service_enabled {
                let state = if enabled { "on" } else { "off" };
                ret.push_str(format!(", Service: {state}").as_str());
            }
            ret.push('\n');
        } else if let Some(enabled) = status.service_enabled {
            let state = if enabled { "on" } else { "off" };
            ret.push_str(format!("Service: {state}\n").as_str());
        }

        if let Some(c) = status.car_location.as_ref()
            && let Some(pos) = c.position.as_ref()
        {
            let last_line = format!("Last: {}", create_maps_link(pos));
            if ret.len() + last_line.len() <= 160 {
                ret.push_str(&last_line);
            }
        }
        return ret;
    }

    let mut ret = String::new();

    if let Some(c) = status.car_location.as_ref()
        && let Some(pos) = c.position.as_ref()
    {
        ret.push_str(
            format!(
                "{maps_link}\n\n{accuracy:.2} meters, {battery:.2} %, {timestamp}\n\n",
                maps_link = create_maps_link(pos),
                accuracy = c.accuracy,
                battery = c.battery * 100.0f32,
                timestamp = format_unix_timestamp_ms(c.timestamp_ms),
            )
            .as_str(),
        );
    }

    if let Some(enabled) = status.service_enabled {
        let state = if enabled { "on" } else { "off" };
        ret.push_str(format!("Service {state}\n\n").as_str());
    }

    if let Some(p) = status.park_location.as_ref()
        && let Some(p_pos) = p.position.as_ref()
    {
        if let Some(c) = status.car_location.as_ref()
            && let Some(c_pos) = c.position.as_ref()
        {
            ret.push_str(
                format!(
                    "Park distance {distance:.2} meters\n\n",
                    distance = utils::get_distance_in_meters(
                        c_pos.latitude,
                        c_pos.longitude,
                        p_pos.latitude,
                        p_pos.longitude,
                    ),
                )
                .as_str(),
            );
        } else {
            ret.push_str(
                format!(
                    "Last park location\n\n{maps_link}\n\n{accuracy:.2} meters\n\n",
                    maps_link = create_maps_link(p_pos),
                    accuracy = p.accuracy,
                )
                .as_str(),
            );
        }
    }

    ret
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_status() -> StatusUpdate {
        StatusUpdate {
            car_location: Some(CarLocation {
                position: Some(Position {
                    latitude: 46.7624859,
                    longitude: 18.6304591,
                }),
                accuracy: 250.25,
                battery: 0.8912,
                timestamp_ms: 1_670_077_542_109,
            }),
            park_location: Some(ParkLocation {
                position: Some(Position {
                    latitude: 47.1258945,
                    longitude: 17.8372091,
                }),
                accuracy: 500.5,
            }),
            event_type: EventType::ParkingDetected as i32,
            service_enabled: Some(true),
            cell_towers: Vec::new(),
            battery: Some(0.8912),
        }
    }

    #[test]
    fn test_command_roundtrip_and_version_check() {
        let cmd = TataCommand {
            version: PROTOCOL_VERSION,
            password: String::from("12345"),
            action: Some(Action::SetConfig(ConfigUpdate {
                phone_number: Some(String::from("+36307654321")),
                locator_poll_count: Some(15),
                check_period_seconds: Some(300),
                debug_alerts: Some(false),
                battery_alerts: Some(true),
                call_after_boot: Some(false),
                detect_parking: Some(true),
                keep_n_sms: Some(10),
                sms_password: None,
            })),
        };
        let encoded = encode_command(&cmd);
        assert!(encoded.starts_with("$Tata/"));
        let payload = encoded.strip_prefix("$Tata/").unwrap();
        assert!(!payload.contains('/'));
        assert!(!payload.contains('+'));
        assert!(!payload.contains('='));
        assert_eq!(decode_command_payload(payload).unwrap(), cmd);

        // Wrong version must be rejected.
        let bad_ver = TataCommand {
            version: PROTOCOL_VERSION + 1,
            password: String::from("12345"),
            action: Some(Action::Refresh(true)),
        };
        let bad_enc = encode_command(&bad_ver);
        assert!(decode_command_payload(bad_enc.strip_prefix("$Tata/").unwrap()).is_err());
        assert!(decode_command_payload("%%%not-base64%%%").is_err());
    }

    #[test]
    fn test_event_roundtrip_fits_single_sms() {
        let event = ProtectorEvent {
            version: PROTOCOL_VERSION,
            payload: Some(Payload::Status(sample_status())),
        };
        let encoded = encode_event(&event);
        assert!(encoded.starts_with("$Tata/"));
        assert!(
            encoded.len() <= 160,
            "encoded length {} exceeds 160",
            encoded.len()
        );
        std::println!("GOLDEN_STATUS_EVENT={encoded}");
        assert_eq!(decode_event(&encoded).unwrap(), event);

        let cfg_event = ProtectorEvent {
            version: PROTOCOL_VERSION,
            payload: Some(Payload::Config(DeviceConfig {
                phone_number: String::from("+36301234567"),
                service_enabled: true,
                locator_poll_count: 10,
                check_period_seconds: 900,
                call_after_boot: true,
                debug_alerts: true,
                battery_alerts: true,
                detect_parking: true,
                keep_n_sms: 20,
            })),
        };
        let cfg_encoded = encode_event(&cfg_event);
        assert!(
            cfg_encoded.len() <= 160,
            "encoded config length {} exceeds 160",
            cfg_encoded.len()
        );
        std::println!("GOLDEN_CONFIG_EVENT={cfg_encoded}");
        assert_eq!(decode_event(&cfg_encoded).unwrap(), cfg_event);

        let cell_event = ProtectorEvent {
            version: PROTOCOL_VERSION,
            payload: Some(Payload::Status(StatusUpdate {
                car_location: None,
                park_location: None,
                event_type: EventType::Unspecified as i32,
                service_enabled: Some(true),
                cell_towers: alloc::vec![
                    CellTower {
                        mcc: 216,
                        mnc: 30,
                        lac: 6699,
                        cell_id: 15437,
                        signal_dbm: -73,
                    },
                    CellTower {
                        mcc: 216,
                        mnc: 30,
                        lac: 6699,
                        cell_id: 15438,
                        signal_dbm: -81,
                    },
                ],
                battery: Some(0.85),
            })),
        };
        let cell_encoded = encode_event(&cell_event);
        assert!(
            cell_encoded.len() <= 160,
            "encoded cell status length {} exceeds 160",
            cell_encoded.len()
        );
        std::println!("GOLDEN_CELL_EVENT={cell_encoded}");
        assert_eq!(decode_event(&cell_encoded).unwrap(), cell_event);
    }

    #[test]
    fn test_human_status_formatting() {
        let status = sample_status();
        let text = format_human_status(&status);
        assert_eq!(
            text,
            "https://maps.google.com/?q=46.7624859,18.6304591\n\n250.25 meters, 89.12 %, 2022-12-03T14:25:42.109Z\n\nService on\n\nPark distance 72519.74 meters\n\n"
        );

        let off_status = StatusUpdate {
            car_location: None,
            park_location: None,
            event_type: EventType::Unspecified as i32,
            service_enabled: Some(false),
            cell_towers: Vec::new(),
            battery: None,
        };
        assert_eq!(format_human_status(&off_status), "Service off\n\n");

        let cell_status = StatusUpdate {
            car_location: Some(CarLocation {
                position: Some(Position {
                    latitude: 46.7624859,
                    longitude: 18.6304591,
                }),
                accuracy: 25.0,
                battery: 0.85,
                timestamp_ms: 1_670_077_542_109,
            }),
            park_location: None,
            event_type: EventType::Unspecified as i32,
            service_enabled: Some(true),
            cell_towers: alloc::vec![
                CellTower {
                    mcc: 216,
                    mnc: 30,
                    lac: 6699,
                    cell_id: 15437,
                    signal_dbm: -73,
                },
                CellTower {
                    mcc: 216,
                    mnc: 30,
                    lac: 6699,
                    cell_id: 15438,
                    signal_dbm: -81,
                },
            ],
            battery: Some(0.85),
        };
        let cell_text = format_human_status(&cell_status);
        assert!(cell_text.len() <= 160, "cell_text too long: {}", cell_text);
        assert_eq!(
            cell_text,
            "No GPS fix\nCells: 216-30-6699-15437@-73,216-30-6699-15438@-81\nBat: 85%, Service: on\nLast: https://maps.google.com/?q=46.7624859,18.6304591"
        );
    }

    #[test]
    fn test_parse_human_commands() {
        assert_eq!(parse_human_command("location"), Ok(HumanCommand::Location));
        assert_eq!(parse_human_command("call"), Ok(HumanCommand::Call));
        assert_eq!(parse_human_command("park on"), Ok(HumanCommand::Park(true)));
        assert_eq!(
            parse_human_command("park off"),
            Ok(HumanCommand::Park(false))
        );
        assert_eq!(
            parse_human_command("service on"),
            Ok(HumanCommand::Service(true))
        );
        assert_eq!(
            parse_human_command("service off"),
            Ok(HumanCommand::Service(false))
        );
        assert!(parse_human_command("unknown").is_err());
    }
}
