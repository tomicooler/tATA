use defmt::Format;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Format, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
    pub unix_timestamp_millis: i64,
}
