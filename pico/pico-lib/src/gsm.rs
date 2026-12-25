use defmt::Format;

use atat::atat_derive::AtatCmd;
use atat::atat_derive::AtatEnum;
use atat::atat_derive::AtatResp;
use atat::heapless::String;
use atat::heapless_bytes::Bytes;
use defmt::info;
use fasttime::Date;
use fasttime::DateTime;

use crate::at::NoResponse;
use crate::location;
use crate::utils::bytes_to_string;
use crate::utils::send_command_logged;

// 7.2.1 AT+CGATT Attach or Detach from GPRS Service
// AT+CGATT=[<state>]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CGATT", NoResponse, timeout_ms = 7500)]
pub struct AtAttachGPRS {
    pub state: AttachState,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum AttachState {
    Detach = 0,
    Attach = 1,
}

// 8.2.9 AT+CSTT Start Task and Set APN, USER NAME, PASSWORD
// AT+CSTT=<apn>[,<user name>[,<password>]]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CSTT", NoResponse)]
pub struct AtSetApnWrite {
    pub apn: String<50>,
    pub user_name: Option<String<50>>,
    pub password: Option<String<50>>,
}

// 8.2.10 AT+CIICR Bring up Wireless Connection with GPRS or CSD
// AT+CIICR
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CIICR", NoResponse, timeout_ms = 85000)]
pub struct AtBringUpWirelessConnectionExecute;

// 8.2.11 AT+CIFSR Get Local IP Address
// AT+CIFSR
// NOTE: Returns only `<IP address>\r\n` without trailing `OK`, so `atat::DefaultDigester`
// times out on this command. Prefer `AT+SAPBR=2,1` (`AtQueryBearerWrite`) for bearer IP.
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CIFSR", GetLocalIPAddressResponse)]
pub struct AtGetLocalIPAddressExecute;

#[derive(Debug, Format, Clone, AtatResp, PartialEq, Default)]
pub struct GetLocalIPAddressResponse {
    pub address: String<50>,
}

// 9.2.1 AT+SAPBR Bearer Settings for Applications Based on IP
// AT+SAPBR=<cmd_type>,<cid>[,<ConParamTag>,<ConParamValue>]
// if <cmd_type> == 2 (QueryBearer)
//   +SAPBR: <cid>,<Status>,<IP_Addr>
// if <cmd_type> == 4 (GetBearerParameters)
//   +SAPBR: <ConParamTag>,<ConParamValue>
// Only type 1 (OpenBearer), type 0 (CloseBearer) and type 3 (SetBearerParameter) is used, so ok with NoResponse
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+SAPBR", NoResponse, timeout_ms = 85000)] // 85 sec for 1 (OpenBearer), 65 sec for 0 (CloseBearer)
#[rustfmt::skip]
pub struct AtSetBearerWrite {
    pub cmd_type: CmdType,
    pub cid: u8,                             // connection id
    pub con_param_tag: Option<String<50>>,   // CONTYPE,  APN,     USER,    PWD,     PHONENUM,  RATE
    pub con_param_value: Option<String<64>>, // CSD/GPRS  len(64)  len(32)  len(32)  for CSD    for CSD (2400, 4800, 9600, 14400)
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum CmdType {
    CloseBearer = 0,
    OpenBearer = 1,
    QueryBearer = 2,
    SetBearerParameters = 3,
    GetBearerParameters = 4,
}

// 9.2.1 AT+SAPBR=2,<cid> Query Bearer
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+SAPBR", QueryBearerResponse, timeout_ms = 5000)]
pub struct AtQueryBearerWrite {
    pub cmd_type: CmdType,
    pub cid: u8,
}

// +SAPBR: <cid>,<Status>,<IP_Addr>
// Status: 0 = Connecting, 1 = Connected, 2 = Closing, 3 = Closed
#[derive(Debug, Format, Clone, AtatResp, PartialEq, Default)]
pub struct QueryBearerResponse {
    #[at_arg(position = 0)]
    pub cid: u8,
    #[at_arg(position = 1)]
    pub status: u8,
    #[at_arg(position = 2)]
    pub ip_addr: Option<String<32>>,
}

// SIM800_Series_GSM_Location_Application_Note_V1.03.pdf

// 2.2 AT+CLBSCFG Base station Location Configuration
// AT+CLBSCFG=<operate>,<para>[,<value>]
// NoResponse for Operate 1 (Set)
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CLBSCFG", NoResponse)]
pub struct AtBaseStationLocationConfWrite {
    pub operate: Operate,
    pub para: Para,
    pub value: Option<String<50>>,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum Operate {
    Read = 0,
    Set = 1,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum Para {
    #[default]
    CustomerID = 0,
    TimesHaveUsedPositioningCommand = 1,
    ServerAddress = 3, // lbs-simcom.com:3001 lbs-simcom.com:3000 lbs-simcom.com:3002 (default, free)
}

// 2.1 AT+CLBS Base station Location
// AT+CLBS=<type>,<cid>,[[<longitude>,<latitude>],[<lon_type>]]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CLBS", BaseStationLocationResponseType4, timeout_ms = 20000)] // NOTE: only type 4 response is implemented
pub struct AtBaseStationLocationWrite {
    pub type_: LocationType,
    pub cid: u8,
    pub longitude: Option<f64>,
    pub latitude: Option<f64>,
    pub lon_type: Option<LonType>,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum LocationType {
    #[default]
    Use3Cell = 1,
    GetAccessTimes = 3,
    GetLongLatDateTime = 4,
    ReportPositionError = 9,
}

#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
// +CLBS: <locationcode>[,<longitude>,<latitude>,<acc>,<date>,<time>]
#[rustfmt::skip]
pub struct BaseStationLocationResponseType4 {
    #[at_arg(position = 0)]
    pub location_code: LocationCode,
    #[at_arg(position = 1)]
    pub longitude: Option<f64>,      // [-180.000000,180.000000]
    #[at_arg(position = 2)]
    pub latitude: Option<f64>,       // [-90.000000,90.000000]
    #[at_arg(position = 3)]
    pub accuracy: Option<f64>,
    #[at_arg(position = 4)]
    pub date: Option<Bytes<8>>,   // YY/MM/DD (per SIM800 GSM Location App Note §3.2)
    #[at_arg(position = 5)]
    pub time: Option<Bytes<8>>,   // HH:MM:SS
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum LocationCode {
    #[default]
    Success = 0,
    Failed = 1,
    Timeout = 2,
    NetError = 3,
    DNSError = 4,
    ServiceOverdue = 5,
    AuthenticationFailed = 6,
    OtherError = 7,
    ReportLbsToServerSuccess = 80,
    ReportLbsToServerParameter = 81,
    ReportLbsToServerFAiled = 82,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum LonType {
    #[default]
    WGS84 = 0,
    GCJ02 = 1, // no plan to launch my car to Mars or China
}

pub async fn get_gsm_location<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
    max_retries: u8,
    apn: &str,
) -> Option<location::Location> {
    let Ok(apn_64) = String::<64>::try_from(apn) else {
        return None;
    };

    if send_command_logged(
        client,
        &AtAttachGPRS {
            state: AttachState::Attach,
        },
        "AtAttachGPRS ON",
    )
    .await
    .is_err()
    {
        return None;
    }

    let mut bearer_opened = false;
    let mut loc: Option<location::Location> = None;

    // Per SIM800 GSM Location App Note §3.1-3.2, AT+CLBS uses the AT+SAPBR bearer
    // (not the AT+CSTT / AT+CIICR / AT+CIFSR TCP/IP stack).
    let setup_ok = async {
        send_command_logged(
            client,
            &AtSetBearerWrite {
                cmd_type: CmdType::SetBearerParameters,
                cid: 1,
                con_param_tag: Some(String::<50>::try_from("Contype").unwrap()),
                con_param_value: Some(String::<64>::try_from("GPRS").unwrap()),
            },
            "AtSetBearerWrite GPRS",
        )
        .await
        .ok()?;

        send_command_logged(
            client,
            &AtSetBearerWrite {
                cmd_type: CmdType::SetBearerParameters,
                cid: 1,
                con_param_tag: Some(String::<50>::try_from("APN").unwrap()),
                con_param_value: Some(apn_64),
            },
            "AtSetBearerWrite APN",
        )
        .await
        .ok()?;

        send_command_logged(
            client,
            &AtSetBearerWrite {
                cmd_type: CmdType::OpenBearer,
                cid: 1,
                con_param_tag: None,
                con_param_value: None,
            },
            "AtSetBearerWrite ACTIVATE",
        )
        .await
        .ok()?;
        bearer_opened = true;

        match send_command_logged(
            client,
            &AtQueryBearerWrite {
                cmd_type: CmdType::QueryBearer,
                cid: 1,
            },
            "AtQueryBearerWrite",
        )
        .await
        {
            Ok(v) if v.status == 1 => info!("   Bearer connected: {:?}", v),
            Ok(v) => {
                info!("   Bearer not connected: {:?}", v);
                return None;
            }
            Err(_) => return None,
        }

        send_command_logged(
            client,
            &AtBaseStationLocationConfWrite {
                operate: Operate::Set,
                para: Para::ServerAddress,
                value: Some(String::<50>::try_from("lbs-simcom.com:3002").unwrap()),
            },
            "AtBaseStationLocationConfWrite",
        )
        .await
        .ok()?;

        Some(())
    }
    .await
    .is_some();

    if setup_ok {
        for i in 0..max_retries {
            pico.sleep(1000).await;
            info!("GSM location attempt {}", i);
            if let Ok(resp) = send_command_logged(
                client,
                &AtBaseStationLocationWrite {
                    type_: LocationType::GetLongLatDateTime,
                    cid: 1,
                    longitude: None,
                    latitude: None,
                    lon_type: None,
                },
                "AtBaseStationLocationWrite",
            )
            .await
            {
                if resp.location_code != LocationCode::Success {
                    continue;
                }
                let (Some(latitude), Some(longitude)) = (resp.latitude, resp.longitude) else {
                    continue;
                };

                let unix_timestamp_millis = match (resp.date.as_ref(), resp.time.as_ref()) {
                    (Some(date_bytes), Some(time_bytes)) => {
                        let date = bytes_to_string(date_bytes);
                        let time = bytes_to_string(time_bytes);
                        let date_str = date.as_str();
                        let time_str = time.as_str();
                        if date_str.is_ascii()
                            && date_str.len() >= 8
                            && time_str.is_ascii()
                            && time_str.len() >= 8
                        {
                            // SIM800/SIM868 AT+CLBS=4,1 returns YY/MM/DD (e.g. "14/11/03" = 2014-11-03).
                            let yy = &date_str[0..2];
                            let month = &date_str[3..5];
                            let day = &date_str[6..8];
                            let hour = &time_str[0..2];
                            let minute = &time_str[3..5];
                            let second = &time_str[6..8];

                            let datetime = DateTime {
                                date: Date {
                                    year: 2000 + yy.parse::<i32>().unwrap_or_default(),
                                    month: month.parse().unwrap_or_default(),
                                    day: day.parse().unwrap_or_default(),
                                },
                                time: fasttime::Time {
                                    hour: hour.parse().unwrap_or_default(),
                                    minute: minute.parse().unwrap_or_default(),
                                    second: second.parse().unwrap_or_default(),
                                    nanosecond: 0,
                                },
                            };
                            (datetime.unix_timestamp_nanos() / 1_000_000) as i64
                        } else {
                            0
                        }
                    }
                    _ => 0,
                };

                loc = Some(location::Location {
                    latitude,
                    longitude,
                    accuracy: resp.accuracy.unwrap_or_default(),
                    unix_timestamp_millis,
                });
                break;
            }
        }
    }

    if bearer_opened {
        send_command_logged(
            client,
            &AtSetBearerWrite {
                cmd_type: CmdType::CloseBearer,
                cid: 1,
                con_param_tag: None,
                con_param_value: None,
            },
            "AtSetBearerWrite DEACTIVATE",
        )
        .await
        .ok();
    }
    send_command_logged(
        client,
        &AtAttachGPRS {
            state: AttachState::Detach,
        },
        "AtAttachGPRS OFF",
    )
    .await
    .ok();

    loc
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use crate::cmd_serialization_tests;

    use super::*;
    use atat::AtatCmd;
    use atat::serde_at;

    cmd_serialization_tests! {
        test_at_attach_gprs_on: (
            AtAttachGPRS {
                state: AttachState::Attach,
            },
            "AT+CGATT=1\r",
        ),
        test_at_attach_gprs_off: (
            AtAttachGPRS {
                state: AttachState::Detach,
            },
            "AT+CGATT=0\r",
        ),
        test_at_set_apn_write: (
            AtSetApnWrite {
                apn: String::<50>::try_from("online").unwrap(),
                user_name: None,
                password: None,
            },
            "AT+CSTT=\"online\"\r",
        ),
        test_at_bring_up_wireless_connection_execute: (
            AtBringUpWirelessConnectionExecute,
            "AT+CIICR\r",
        ),
        test_at_get_local_ip_address_execute: (
            AtGetLocalIPAddressExecute,
            "AT+CIFSR\r",
        ),
        test_at_set_bearer_write_apn: (
            AtSetBearerWrite {
                cmd_type: CmdType::SetBearerParameters,
                cid: 1,
                con_param_tag: Some(String::<50>::try_from("APN").unwrap()),
                con_param_value: Some(String::<64>::try_from("online").unwrap()),
            },
            "AT+SAPBR=3,1,\"APN\",\"online\"\r",
        ),
        test_at_set_bearer_write_gprs: (
            AtSetBearerWrite {
                cmd_type: CmdType::SetBearerParameters,
                cid: 1,
                con_param_tag: Some(String::<50>::try_from("Contype").unwrap()),
                con_param_value: Some(String::<64>::try_from("GPRS").unwrap()),
            },
            "AT+SAPBR=3,1,\"Contype\",\"GPRS\"\r",
        ),
        test_at_set_bearer_write_activate: (
            AtSetBearerWrite {
                cmd_type: CmdType::OpenBearer,
                cid: 1,
                con_param_tag: None,
                con_param_value: None,
            },
            "AT+SAPBR=1,1\r",
        ),
        test_at_set_bearer_write_deactivate: (
            AtSetBearerWrite {
                cmd_type: CmdType::CloseBearer,
                cid: 1,
                con_param_tag: None,
                con_param_value: None,
            },
            "AT+SAPBR=0,1\r",
        ),
        test_at_query_bearer_write: (
            AtQueryBearerWrite {
                cmd_type: CmdType::QueryBearer,
                cid: 1,
            },
            "AT+SAPBR=2,1\r",
        ),
        test_at_base_station_conf_write: (
            AtBaseStationLocationConfWrite {
                operate: Operate::Set,
                para: Para::ServerAddress,
                value: Some(String::<50>::try_from("lbs-simcom.com:3002").unwrap()),
            },
            "AT+CLBSCFG=1,3,\"lbs-simcom.com:3002\"\r",
        ),
        test_at_base_station_write: (
            AtBaseStationLocationWrite {
                type_: LocationType::GetLongLatDateTime,
                cid: 1,
                longitude: None,
                latitude: None,
                lon_type: None,
            },
            "AT+CLBS=4,1\r",
        ),
    }

    #[test]
    fn test_at_get_local_ip_address_response() {
        let cmd = AtGetLocalIPAddressExecute;

        assert_eq!(
            GetLocalIPAddressResponse {
                address: String::<50>::try_from("100.95.173.97").unwrap(),
            },
            cmd.parse(Ok(b"100.95.173.97\r\n")).unwrap()
        );
    }

    #[test]
    fn test_at_a() {
        let cmd = AtBaseStationLocationWrite {
            type_: LocationType::GetLongLatDateTime,
            cid: 1,
            longitude: None,
            latitude: None,
            lon_type: None,
        };

        let date: Bytes<8> = serde_at::from_slice(b"12/12/22").unwrap();
        let time: Bytes<8> = serde_at::from_slice(b"12:02:21").unwrap();
        assert_eq!(
            BaseStationLocationResponseType4 {
                location_code: LocationCode::Success,
                longitude: Some(18.6304591),
                latitude: Some(46.7624859),
                accuracy: Some(550.0),
                date: Some(date),
                time: Some(time),
            },
            cmd.parse(Ok(
                b"+CLBS: 0,18.6304591,46.7624859,550,12/12/22,12:02:21\r\n"
            ))
            .unwrap()
        );

        assert_eq!(
            BaseStationLocationResponseType4 {
                location_code: LocationCode::Failed,
                longitude: None,
                latitude: None,
                accuracy: None,
                date: None,
                time: None,
            },
            cmd.parse(Ok(b"+CLBS: 1\r\n")).unwrap()
        );
    }

    #[test]
    fn test_query_bearer_response() {
        let cmd = AtQueryBearerWrite {
            cmd_type: CmdType::QueryBearer,
            cid: 1,
        };
        assert_eq!(
            QueryBearerResponse {
                cid: 1,
                status: 1,
                ip_addr: Some(String::try_from("10.89.193.1").unwrap()),
            },
            cmd.parse(Ok(b"+SAPBR: 1,1,\"10.89.193.1\"\r\n")).unwrap()
        );
    }

    #[tokio::test]
    async fn test_get_gsm_location() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok("".as_bytes())); // GPRS On
        client.results.push_back(Ok("".as_bytes())); // Set Bearer GPRS
        client.results.push_back(Ok("".as_bytes())); // Set Bearer APN
        client.results.push_back(Ok("".as_bytes())); // Activate Bearer
        client.results.push_back(Ok(b"+SAPBR: 1,1,\"10.89.193.1\"")); // Query Bearer
        client.results.push_back(Ok("".as_bytes())); // Set LBS Address (free version)
        client.results.push_back(Ok("+CLBS: 1".as_bytes())); // Failed -> retry
        client.results.push_back(Ok("".as_bytes())); // Parse error -> retry
        client.results.push_back(Ok(
            "+CLBS: 0,18.6304591,46.7624859,550,22/12/13,12:02:21".as_bytes()
        )); // location
        client.results.push_back(Ok("".as_bytes())); // Deactivate Bearer
        client.results.push_back(Ok("".as_bytes())); // GPRS off

        let mut pico = crate::at::tests::PicoMock::default();
        let loc1 = get_gsm_location(&mut client, &mut pico, 5, "online").await;
        assert_eq!(11, client.sent_commands.len());
        assert_eq!("AT+CGATT=1\r", client.sent_commands.get(0).unwrap());
        assert_eq!(
            "AT+SAPBR=3,1,\"Contype\",\"GPRS\"\r",
            client.sent_commands.get(1).unwrap()
        );
        assert_eq!(
            "AT+SAPBR=3,1,\"APN\",\"online\"\r",
            client.sent_commands.get(2).unwrap()
        );
        assert_eq!("AT+SAPBR=1,1\r", client.sent_commands.get(3).unwrap());
        assert_eq!("AT+SAPBR=2,1\r", client.sent_commands.get(4).unwrap());
        assert_eq!(
            "AT+CLBSCFG=1,3,\"lbs-simcom.com:3002\"\r",
            client.sent_commands.get(5).unwrap()
        );
        assert_eq!("AT+CLBS=4,1\r", client.sent_commands.get(6).unwrap());
        assert_eq!("AT+CLBS=4,1\r", client.sent_commands.get(7).unwrap());
        assert_eq!("AT+CLBS=4,1\r", client.sent_commands.get(8).unwrap());
        assert_eq!("AT+SAPBR=0,1\r", client.sent_commands.get(9).unwrap());
        assert_eq!("AT+CGATT=0\r", client.sent_commands.get(10).unwrap());
        assert_eq!(
            location::Location {
                latitude: 46.7624859,
                longitude: 18.6304591,
                accuracy: 550.0,
                unix_timestamp_millis: 1_670_932_941_000,
            },
            loc1.unwrap()
        );

        assert_eq!(3, pico.sleep_calls.len());
        assert_eq!(1000, *pico.sleep_calls.get(0).unwrap());
        assert_eq!(1000, *pico.sleep_calls.get(1).unwrap());
        assert_eq!(1000, *pico.sleep_calls.get(2).unwrap());
    }

    #[tokio::test]
    async fn test_get_gsm_location_bearer_not_connected_cleans_up() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CGATT=1
        client.results.push_back(Ok(b"")); // AT+SAPBR Contype
        client.results.push_back(Ok(b"")); // AT+SAPBR APN
        client.results.push_back(Ok(b"")); // AT+SAPBR open
        client.results.push_back(Ok(b"+SAPBR: 1,3,\"0.0.0.0\"")); // closed
        client.results.push_back(Ok(b"")); // AT+SAPBR close
        client.results.push_back(Ok(b"")); // AT+CGATT=0
        let mut pico = crate::at::tests::PicoMock::default();

        assert!(
            get_gsm_location(&mut client, &mut pico, 3, "online")
                .await
                .is_none()
        );
        assert_eq!(client.sent_commands.len(), 7);
        assert_eq!(client.sent_commands[5], "AT+SAPBR=0,1\r");
        assert_eq!(client.sent_commands[6], "AT+CGATT=0\r");
    }
}
