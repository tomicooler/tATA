use crate::{gps::get_gps_location, gsm::get_gsm_location};
use defmt::Format;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Format, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
    pub unix_timestamp_millis: i64,
}

// TODO how to abstract this in rust, a Locator trait Vec<dyn Locator>
pub async fn get_location<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
    max_retries: u8,
    apn: &str,
) -> Option<Location> {
    match get_gps_location(client, pico, max_retries).await {
        Some(loc) => Some(loc),
        None => get_gsm_location(client, pico, max_retries, apn).await,
    }
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::at::tests::{ClientMock, PicoMock};

    #[tokio::test]
    async fn test_get_location_skips_gsm_when_gps_succeeds() {
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CGNSPWR=1
        client.results.push_back(Ok(b"+CGNSINF: 1,1,20221212120221.123,46.7624859,18.6304591,329.218,2.20,285.8,1,,2.1,2.3,0.9,,7,6,,,51,,"));
        client.results.push_back(Ok(b"")); // AT+CGNSPWR=0
        let mut pico = PicoMock::default();

        let loc = get_location(&mut client, &mut pico, 3, "online")
            .await
            .unwrap();
        assert_eq!(loc.latitude, 46.7624859);
        assert_eq!(client.sent_commands.len(), 3);
        assert!(!client.sent_commands.iter().any(|c| c.contains("CGATT")));
    }

    #[tokio::test]
    async fn test_get_location_falls_back_to_gsm() {
        let mut client = ClientMock::default();
        // GPS fails (no fix)
        client.results.push_back(Ok(b"")); // AT+CGNSPWR=1
        client
            .results
            .push_back(Ok(b"+CGNSINF: 1,0,,,,,,,,,,,,,,,,,,,")); // no fix
        client.results.push_back(Ok(b"")); // AT+CGNSPWR=0
        // GSM succeeds
        client.results.push_back(Ok(b"")); // AT+CGATT=1
        client.results.push_back(Ok(b"")); // AT+CSTT
        client.results.push_back(Ok(b"")); // AT+CIICR
        client.results.push_back(Ok(b"100.95.173.97")); // AT+CIFSR
        client.results.push_back(Ok(b"")); // AT+SAPBR Contype
        client.results.push_back(Ok(b"")); // AT+SAPBR APN
        client.results.push_back(Ok(b"")); // AT+SAPBR open
        client.results.push_back(Ok(b"")); // AT+CLBSCFG
        client
            .results
            .push_back(Ok(b"+CLBS: 0,18.6304591,46.7624859,550,22/12/13,12:02:21"));
        client.results.push_back(Ok(b"")); // AT+SAPBR close
        client.results.push_back(Ok(b"")); // AT+CGATT=0
        let mut pico = PicoMock::default();

        let loc = get_location(&mut client, &mut pico, 1, "online")
            .await
            .unwrap();
        assert_eq!(loc.latitude, 46.7624859);
        assert_eq!(loc.accuracy, 550.0);
        assert_eq!(loc.unix_timestamp_millis, 1_670_932_941_000);
    }
}
