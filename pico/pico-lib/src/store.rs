use serde::{Deserialize, Serialize};

use crate::service::{Configuration, DeviceStatus};

pub const CONFIG_SCHEMA_VERSION: u8 = 1;
pub const STATUS_SCHEMA_VERSION: u8 = 1;

pub const KEY_CONFIG: u8 = 0;
pub const KEY_STATUS: u8 = 1;

/// Maximum serialized byte size for a versioned `Configuration` or `DeviceStatus`.
pub const MAX_RECORD_SIZE: usize = 256;

#[derive(Debug, Clone, PartialEq, Serialize)]
struct VersionedConfig<'a> {
    version: u8,
    config: &'a Configuration,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct VersionedConfigOwned {
    version: u8,
    config: Configuration,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct VersionedStatus<'a> {
    version: u8,
    status: &'a DeviceStatus,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct VersionedStatusOwned {
    version: u8,
    status: DeviceStatus,
}

pub fn encode_config<'a>(
    cfg: &Configuration,
    buf: &'a mut [u8],
) -> Result<&'a [u8], postcard::Error> {
    postcard::to_slice(
        &VersionedConfig {
            version: CONFIG_SCHEMA_VERSION,
            config: cfg,
        },
        buf,
    )
    .map(|s| &*s)
}

pub fn decode_config(bytes: &[u8]) -> Option<Configuration> {
    let parsed: VersionedConfigOwned = postcard::from_bytes(bytes).ok()?;
    if parsed.version != CONFIG_SCHEMA_VERSION {
        return None;
    }
    Some(parsed.config)
}

pub fn encode_status<'a>(
    status: &DeviceStatus,
    buf: &'a mut [u8],
) -> Result<&'a [u8], postcard::Error> {
    postcard::to_slice(
        &VersionedStatus {
            version: STATUS_SCHEMA_VERSION,
            status,
        },
        buf,
    )
    .map(|s| &*s)
}

pub fn decode_status(bytes: &[u8]) -> Option<DeviceStatus> {
    let parsed: VersionedStatusOwned = postcard::from_bytes(bytes).ok()?;
    if parsed.version != STATUS_SCHEMA_VERSION {
        return None;
    }
    Some(parsed.status)
}

pub trait Store {
    fn save_config(&mut self, cfg: &Configuration)
    -> impl core::future::Future<Output = ()> + Send;
    fn save_status(
        &mut self,
        status: &DeviceStatus,
    ) -> impl core::future::Future<Output = ()> + Send;
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
pub mod tests {
    use super::*;
    use atat::heapless::String;

    #[derive(Default)]
    pub struct StoreMock {
        pub saved_configs: alloc::vec::Vec<Configuration>,
        pub saved_statuses: alloc::vec::Vec<DeviceStatus>,
    }

    impl Store for StoreMock {
        async fn save_config(&mut self, cfg: &Configuration) {
            self.saved_configs.push(cfg.clone());
        }

        async fn save_status(&mut self, status: &DeviceStatus) {
            self.saved_statuses.push(status.clone());
        }
    }

    fn sample_config() -> Configuration {
        Configuration {
            phone_number: String::try_from("+36301234567").unwrap(),
            sms_password: String::try_from("12345").unwrap(),
            apn: String::try_from("online").unwrap(),
            service_enabled: true,
            locator_poll_count: 10,
            check_period_seconds: 900,
            call_after_boot: true,
            debug_alerts: true,
            battery_alerts: true,
            detect_parking: true,
            keep_n_sms: 20,
        }
    }

    fn sample_status() -> DeviceStatus {
        DeviceStatus {
            last_big_location_change: 1_767_271_200_000,
            location: Some(crate::location::Location {
                latitude: 47.0,
                longitude: 19.0,
                accuracy: 25.5,
                unix_timestamp_millis: 1_767_271_200_000,
            }),
            park_location: None,
            battery: 0.75,
            last_battery_alert: 1_767_260_000_000,
        }
    }

    #[test]
    fn test_config_roundtrip_and_version_mismatch() {
        let cfg = sample_config();
        let mut buf = [0u8; MAX_RECORD_SIZE];
        let encoded = encode_config(&cfg, &mut buf).unwrap();
        let len = encoded.len();
        let decoded = decode_config(encoded).unwrap();
        assert_eq!(decoded, cfg);

        // Tamper with schema version byte (first byte in postcard).
        let mut bad = buf;
        bad[0] = CONFIG_SCHEMA_VERSION + 1;
        assert!(decode_config(&bad[..len]).is_none());

        // Truncated/corrupt payload returns None instead of panicking.
        assert!(decode_config(&buf[..3]).is_none());
        assert!(decode_config(&[]).is_none());
    }

    #[test]
    fn test_status_roundtrip_and_version_mismatch() {
        let status = sample_status();
        let mut buf = [0u8; MAX_RECORD_SIZE];
        let encoded = encode_status(&status, &mut buf).unwrap();
        let len = encoded.len();
        let decoded = decode_status(encoded).unwrap();
        assert_eq!(decoded, status);

        let mut bad = buf;
        bad[0] = STATUS_SCHEMA_VERSION + 1;
        assert!(decode_status(&bad[..len]).is_none());
        assert!(decode_status(&[]).is_none());
    }
}
