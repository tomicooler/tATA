use defmt::Format;

use atat::AtatCmd;
use atat::atat_derive::AtatCmd;
use atat::atat_derive::AtatEnum;
use atat::atat_derive::AtatResp;
use atat::heapless::String;
use defmt::info;

use crate::at::NoResponse;
use crate::hexstr::UCS2HexString;
use crate::hexstr::encode_utf16_hex_string;
use crate::utils::send_command_logged;

// 4.2.1 AT+CMGD Delete SMS Message
// AT+CMGD=<index>[,<delflag>]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGD", NoResponse, timeout_ms = 5000)]
pub struct AtDeleteSmsWrite {
    pub index: u32,
    pub delflag: Option<DeleteSmsFlag>,
}

#[derive(Debug, Default, Format, Clone, PartialEq, AtatEnum)]
pub enum DeleteSmsFlag {
    #[default]
    SpecifiedIndex = 0,
    AllRead = 1,
    AllReadAndSent = 2,
    AllReadSentAndUnsent = 3,
    All = 4,
}

// 4.2.9 AT+CPMS? Preferred SMS Message Storage
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CPMS?", PreferredSmsStorageResponse, timeout_ms = 5000)]
pub struct AtPreferredSmsStorageRead;

// +CPMS: <mem1>,<used1>,<total1>,<mem2>,<used2>,<total2>,<mem3>,<used3>,<total3>
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct PreferredSmsStorageResponse {
    #[at_arg(position = 0)]
    pub mem1: String<8>,
    #[at_arg(position = 1)]
    pub used1: u32,
    #[at_arg(position = 2)]
    pub total1: u32,
    #[at_arg(position = 3)]
    pub mem2: String<8>,
    #[at_arg(position = 4)]
    pub used2: u32,
    #[at_arg(position = 5)]
    pub total2: u32,
    #[at_arg(position = 6)]
    pub mem3: String<8>,
    #[at_arg(position = 7)]
    pub used3: u32,
    #[at_arg(position = 8)]
    pub total3: u32,
}

// 4.2.2 AT+CMGF Select SMS Message Format
// AT+CMGF=[<mode>]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGF", NoResponse)]
pub struct AtSelectSMSMessageFormatWrite {
    pub mode: MessageMode,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum MessageMode {
    PDU = 0,
    Text = 1,
}

// 4.2.5 AT+CMGS Send SMS Message
// AT+CMGS=<da>[,[<toda>]]<CR>text is entered[ctrl-Z/ESC]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGS", NoResponse, timeout_ms = 5000)] // NoResponse == waiting for prompt ">"
pub struct AtSMSSend {
    pub number: UCS2HexString<30>,
}
#[derive(Clone, Debug)]
pub struct AtSMSData {
    pub message: UCS2HexString<160>,
}

impl<'a> AtatCmd for AtSMSData {
    type Response = SMSDataResponse;

    const MAX_TIMEOUT_MS: u32 = 60000;

    fn write(&self, buf: &mut [u8]) -> usize {
        // TODO: UCS2HexString could be enchanted with append ctrl+z then AtSMSData would not need custom write/parse.
        let Ok(v) = encode_utf16_hex_string::<640>(self.message.text.as_bytes()) else {
            return 0;
        };
        let bytes = v.as_bytes();
        let ctrl_z = b"\x1a";
        let total = bytes.len() + ctrl_z.len();
        if buf.len() < total {
            return 0;
        }
        buf[..bytes.len()].copy_from_slice(bytes);
        buf[bytes.len()..total].copy_from_slice(ctrl_z);
        total
    }

    fn parse(
        &self,
        resp: Result<&[u8], atat::InternalError>,
    ) -> Result<Self::Response, atat::Error> {
        match resp {
            Ok(v) => {
                let s = v.strip_prefix(b"+CMGS: ").ok_or(atat::Error::Parse)?;
                let s = core::str::from_utf8(s).map_err(|_| atat::Error::Parse)?;
                let mr: i32 = s.parse().map_err(|_| atat::Error::Parse)?;
                Ok(SMSDataResponse { mr })
            }
            Err(_) => Err(atat::Error::Parse),
        }
    }
}

// +CMGS: <mr>
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct SMSDataResponse {
    mr: i32, // GSM 03.40 TP-Message-Reference in integer format
}

// 4.2.3 AT+CMGL List SMS Messages from Preferred Store
// AT+CMGL=<stat>[,<mode>]
// Not Implemented, Read SMS one by one will be enough for this project

// 4.2.4 AT+CMGR Read SMS Message
// AT+CMGR=<index>[,<mode>]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGR", SMSMessageResponse, timeout_ms = 5000)]
pub struct AtReadSMSMessagesWrite {
    pub index: u32,
    pub mode: Option<ReadSMSMode>,
}

#[derive(Debug, Default, Format, Clone, PartialEq, AtatEnum)]
pub enum ReadSMSMode {
    #[default]
    Normal = 0,
    NotChangeStatusOfSMSRecord = 1,
}

// for CBM storage:
// +CMGR: <stat>,<sn>,<mid>,<dcs>,<page>,<pages><CR><LF><data>
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct SMSMessageResponse {
    stat: String<30>,
    sn: UCS2HexString<64>,
    mid: Option<String<30>>,
    date_time: String<30>,
    // Text mode + UCS2 charset is assumed
    message: UCS2HexString<1024>,
}

#[derive(Debug, PartialEq)]
pub struct Sms {
    pub stat: SmsStat,
    pub phone_number: String<64>,
    pub unix_timestamp_millis: i64,
    pub message: String<1024>,
}

#[derive(Debug, PartialEq)]
pub enum SmsStat {
    ReceivedUnread,
    ReceivedRead,
    StoredUnsent,
    StoredSent,
    All,
}

impl SmsStat {
    #[allow(dead_code)]
    fn as_str(&self) -> &'static str {
        match self {
            SmsStat::ReceivedUnread => "REC UNREAD",
            SmsStat::ReceivedRead => "REC READ",
            SmsStat::StoredUnsent => "STO UNSENT",
            SmsStat::StoredSent => "STO SENT",
            SmsStat::All => "ALL",
        }
    }
}

impl core::str::FromStr for SmsStat {
    type Err = &'static str;

    fn from_str(input: &str) -> Result<SmsStat, Self::Err> {
        match input {
            "REC UNREAD" => Ok(SmsStat::ReceivedUnread),
            "REC READ" => Ok(SmsStat::ReceivedRead),
            "STO UNSENT" => Ok(SmsStat::StoredUnsent),
            "STO SENT" => Ok(SmsStat::StoredSent),
            "ALL" => Ok(SmsStat::All),
            _ => Err("invalid SMS stat"),
        }
    }
}

// 4.2.8 AT+CNMI New SMS Message Indications
// AT+CNMI=<mode>[,<mt>[,<bm>[,<ds>[,<bfr>]]]]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CNMI", NoResponse)]
pub struct AtNewSMSMessageIndicationsWrite {
    pub mode: SMSIndicationsMode,
    pub mt: Option<MtMode>,
    pub bm: Option<CBMMode>,
    pub ds: Option<DSMode>,
    pub bfr: Option<BFRMode>,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum SMSIndicationsMode {
    BufferUCRinTA = 0,
    DiscardIndicationRejectNewUCR = 1,
    BufferUCRInTA = 2,
    ForwardUCRDirectlyToTE = 3,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum MtMode {
    NoSMSDeliverIndicationsToTE = 0,
    SMSStoredInMETAToTE = 1, // +CMTI: <mem>,<index>
    SMSDirectlyToTE = 2,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum CBMMode {
    NoCBMToTE = 0,
    CBMDirectlyToTE = 2,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum DSMode {
    NoDSToTE = 0,
    DSirectlyToTE = 1,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum BFRMode {
    TAFlushedToTE = 0,
    TACleared = 1,
}
// +CMTI: <mem3>,<index>
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct NewMessageIndicationUrc {
    pub mem: String<30>,
    pub index: i32,
}

// 3.2.12 AT+CSCS Select TE Character Set
// AT+CSCS=<chset>
// The character set affects transmission and reception of SMS and SMS Cell Broadcast messages,
// the entry and display of phone book entries text field and SIM Application Toolkit alpha strings.
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CSCS", NoResponse)]
pub struct AtSelectTECharsetWrite {
    pub chset: String<30>, // "GSM" 7-bit, "UCS2", "IRA", "HEX", "PCCP", "PCDN", "8859-1"
}

pub async fn init<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
) {
    // PDU mode might make more sense, currently UCS2 + Text mod is assumed.
    // http://rfc.nop.hu/sms/default.htm
    // https://en.wikipedia.org/wiki/GSM_03.40
    send_command_logged(
        client,
        &AtSelectSMSMessageFormatWrite {
            mode: MessageMode::Text,
        },
        "AtSelectSMSMessageFormatWrite",
    )
    .await
    .ok();

    send_command_logged(
        client,
        &AtSelectTECharsetWrite {
            chset: String::try_from("UCS2").unwrap(),
        },
        "AtSelectTECharsetWrite",
    )
    .await
    .ok();

    send_command_logged(
        client,
        &AtNewSMSMessageIndicationsWrite {
            mode: SMSIndicationsMode::BufferUCRInTA,
            mt: Some(MtMode::SMSStoredInMETAToTE),
            bm: Some(CBMMode::NoCBMToTE),
            ds: Some(DSMode::NoDSToTE),
            bfr: Some(BFRMode::TAFlushedToTE),
        },
        "AtNewSMSMessageIndicationsWrite",
    )
    .await
    .ok();
}

pub async fn send_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
    number: &String<30>,
    message: &String<160>,
) {
    send_command_logged(
        client,
        &AtSMSSend {
            number: UCS2HexString {
                text: number.clone(),
                quoted: true,
            },
        },
        "AtSMSSend",
    )
    .await
    .ok();
    send_command_logged(
        client,
        &AtSMSData {
            message: UCS2HexString {
                text: message.clone(),
                quoted: false,
            },
        },
        "AtSMSData",
    )
    .await
    .ok();
}

// TODO, this is just a temporary helper function.
pub async fn receive_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
) {
    for i in 1..100 {
        pico.sleep(100).await;
        match send_command_logged(
            client,
            &AtReadSMSMessagesWrite {
                index: i,
                mode: None,
            },
            "AtReadSMSMessagesWrite",
        )
        .await
        {
            Ok(v) => {
                info!(
                    "SMS RESP state={} date={} sender={} message={}",
                    v.stat, v.date_time, v.sn, v.message
                );
            }
            Err(_) => break,
        }
    }
}

pub async fn read_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
    index: u32,
) -> Result<Sms, &'static str> {
    read_sms_with_mode(client, pico, index, None).await
}

pub async fn read_sms_with_mode<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
    index: u32,
    mode: Option<ReadSMSMode>,
) -> Result<Sms, &'static str> {
    match send_command_logged(
        client,
        &AtReadSMSMessagesWrite { index, mode },
        "AtReadSMSMessagesWrite",
    )
    .await
    {
        Ok(v) => {
            info!(
                "SMS RESP state={} date={} sender={} message={}",
                v.stat, v.date_time, v.sn, v.message
            );
            // Time zone is given in quarters of an hour.
            // Hungary is UTC+1 in Winter == 04
            // Hungary is UTC+2 in Summer == 08
            // 23/08/06,15:42:16+08
            // 26/01/10,17:25:32+04
            let datetime = v.date_time.as_str();
            let offset_date_time =
                if datetime.is_ascii() && datetime.len() == "26/01/10,17:25:32+04".len() {
                    let (year, rest) = datetime.split_at(2);
                    let (_, rest) = rest.split_at(1); // /
                    let (month, rest) = rest.split_at(2);
                    let (_, rest) = rest.split_at(1); // /
                    let (day, rest) = rest.split_at(2);
                    let (_, rest) = rest.split_at(1); // ,
                    let (hour, rest) = rest.split_at(2);
                    let (_, rest) = rest.split_at(1); // :
                    let (minute, rest) = rest.split_at(2);
                    let (_, rest) = rest.split_at(1); // :
                    let (second, rest) = rest.split_at(2);
                    let (sign, time_zone) = rest.split_at(1); // +/-

                    let mut utc_offset_seconds: i32 = time_zone.parse().unwrap_or_default();
                    utc_offset_seconds *= 15; // quarter of an hour
                    utc_offset_seconds *= 60; // to second
                    if sign == "-" {
                        utc_offset_seconds *= -1;
                    }

                    let utc_offset = fasttime::UtcOffset::from_seconds(utc_offset_seconds)
                        .unwrap_or(fasttime::UtcOffset::from_seconds(0).unwrap());

                    fasttime::OffsetDateTime {
                        utc: fasttime::DateTime {
                            date: fasttime::Date {
                                year: 2000 + year.parse::<i32>().unwrap_or_default(),
                                month: month.parse().unwrap_or_default(),
                                day: day.parse().unwrap_or_default(),
                            },
                            time: fasttime::Time {
                                hour: hour.parse().unwrap_or_default(),
                                minute: minute.parse().unwrap_or_default(),
                                second: second.parse().unwrap_or_default(),
                                nanosecond: 0,
                            },
                        },
                        offset: utc_offset,
                    }
                } else {
                    fasttime::OffsetDateTime {
                        utc: fasttime::DateTime {
                            date: fasttime::Date {
                                year: 2000,
                                month: 1,
                                day: 1,
                            },
                            time: fasttime::Time {
                                hour: 0,
                                minute: 0,
                                second: 0,
                                nanosecond: 0,
                            },
                        },
                        offset: fasttime::UtcOffset::from_seconds(0).unwrap(),
                    }
                };

            Ok(Sms {
                stat: v.stat.as_str().parse()?,
                phone_number: v.sn.text,
                unix_timestamp_millis: (offset_date_time.unix_timestamp_nanos() / 1_000_000) as i64,
                message: v.message.text,
            })
        }
        Err(_) => Err("could not read SMS"),
    }
}

pub async fn delete_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
    index: u32,
) -> Result<(), atat::Error> {
    send_command_logged(
        client,
        &AtDeleteSmsWrite {
            index,
            delflag: Some(DeleteSmsFlag::SpecifiedIndex),
        },
        "AtDeleteSmsWrite",
    )
    .await
    .map(|_| ())
}

const MAX_SMS_SCAN_SLOTS: u32 = 200;

/// Deletes the oldest SMS messages until at most `keep_n` remain in `<mem1>`.
/// Returns the number of deleted messages.
pub async fn prune_old_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
    keep_n: u32,
) -> u32 {
    let Ok(storage) = send_command_logged(
        client,
        &AtPreferredSmsStorageRead,
        "AtPreferredSmsStorageRead",
    )
    .await
    else {
        return 0;
    };

    if storage.used1 <= keep_n {
        return 0;
    }

    let scan_limit = storage.total1.min(MAX_SMS_SCAN_SLOTS);
    let mut entries: alloc::vec::Vec<(u32, i64)> = alloc::vec::Vec::new();

    for index in 1..=scan_limit {
        if entries.len() as u32 >= storage.used1 {
            break;
        }
        if let Ok(sms) = read_sms_with_mode(
            client,
            pico,
            index,
            Some(ReadSMSMode::NotChangeStatusOfSMSRecord),
        )
        .await
        {
            entries.push((index, sms.unix_timestamp_millis));
        }
    }

    if entries.len() <= keep_n as usize {
        return 0;
    }

    // Oldest first; tie-break by lower slot index.
    entries.sort_unstable_by_key(|&(index, ts)| (ts, index));
    let to_delete = entries.len() - keep_n as usize;
    let mut deleted = 0u32;

    for (index, _) in entries.into_iter().take(to_delete) {
        if delete_sms(client, pico, index).await.is_ok() {
            deleted += 1;
        }
    }

    info!("Pruned {} old SMS message(s)", deleted);
    deleted
}

#[cfg(test)]
mod tests {
    use crate::cmd_serialization_tests;

    use super::*;
    use atat::AtatCmd;

    cmd_serialization_tests! {
        test_at_select_sms_message_format_write: (
            AtSelectSMSMessageFormatWrite {
                mode: MessageMode::Text,
            },
            "AT+CMGF=1\r",
        ),
        test_at_send_sms_1: (
            AtSMSSend {
                number: UCS2HexString { text: String::try_from("+36301234567").unwrap(), quoted: true },
            },
            "AT+CMGS=\"002B00330036003300300031003200330034003500360037\"\r",
        ),
        test_at_send_sms_2: (
            AtSMSData {
                message: UCS2HexString { text: String::try_from("this is the text message").unwrap(), quoted: false },
            },
            "00740068006900730020006900730020007400680065002000740065007800740020006D006500730073006100670065\x1a",
        ),
        test_at_new_sms_message_indications_write: (
            AtNewSMSMessageIndicationsWrite {
                mode: SMSIndicationsMode::BufferUCRInTA,
                mt: Some(MtMode::SMSStoredInMETAToTE),
                bm: Some(CBMMode::NoCBMToTE),
                ds: Some(DSMode::NoDSToTE),
                bfr: Some(BFRMode::TAFlushedToTE),
            },
            "AT+CNMI=2,1,0,0,0\r",
        ),
        test_at_read_sms_messages_write: (
            AtReadSMSMessagesWrite {
                index: 42,
                mode: None,
            },
            "AT+CMGR=42\r",
        ),
        test_at_delete_sms_write: (
            AtDeleteSmsWrite {
                index: 3,
                delflag: Some(DeleteSmsFlag::SpecifiedIndex),
            },
            "AT+CMGD=3,0\r",
        ),
        test_at_preferred_sms_storage_read: (
            AtPreferredSmsStorageRead,
            "AT+CPMS?\r",
        ),
    }

    #[test]
    fn test_clip_response() {
        #[derive(Clone, Debug, Format, AtatCmd)]
        #[at_cmd("+CMTI", NewMessageIndicationUrc, timeout_ms = 15000)]
        struct AtUrcHack;

        let cmd = AtUrcHack;
        assert_eq!(
            NewMessageIndicationUrc {
                mem: String::try_from("SM").unwrap(),
                index: 1
            },
            cmd.parse(Ok(b"+CMTI: \"SM\",1\r\n")).unwrap()
        );
    }

    #[test]
    fn test_send_sms_response() {
        let cmd = AtSMSData {
            message: UCS2HexString {
                text: String::try_from("data").unwrap(),
                quoted: false,
            },
        };

        assert_eq!(
            SMSDataResponse { mr: 13 },
            cmd.parse(Ok(b"+CMGS: 13")).unwrap(),
        );
    }

    #[test]
    fn test_sms_response() {
        let cmd = AtReadSMSMessagesWrite {
            index: 0,
            mode: None,
        };

        assert_eq!(
            SMSMessageResponse {
                stat: String::try_from("REC READ").unwrap(),
                sn: UCS2HexString { text: String::try_from("+36301234567").unwrap(), quoted: true },
                mid: Some(String::new()),
                date_time: String::try_from("25/04/25,10:37:39+08").unwrap(),
                message: UCS2HexString { text: String::try_from("$tATA/location/12345").unwrap(), quoted: false },
            },
            cmd.parse(Ok(b"+CMGR: \"REC READ\",\"002B00330036003300300031003200330034003500360037\",\"\",\"25/04/25,10:37:39+08\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035\r\n"))
                .unwrap(),
        );

        assert_eq!(
            SMSMessageResponse {
                stat: String::try_from("REC READ").unwrap(),
                sn: UCS2HexString { text: String::try_from("+36301234567").unwrap(), quoted: true },
                mid: Some(String::new()),
                date_time: String::try_from("25/04/25,10:37:39+08").unwrap(),
                message: UCS2HexString { text: String::try_from("Köszönjük.\nÜdvözlettel Yettel.").unwrap(), quoted: false },
            },
            cmd.parse(Ok(b"+CMGR: \"REC READ\",\"002B00330036003300300031003200330034003500360037\",\"\",\"25/04/25,10:37:39+08\"\r\n004B00F60073007A00F6006E006A00FC006B002E000A00DC0064007600F6007A006C0065007400740065006C002000590065007400740065006C002E\r\n"))
                .unwrap(),
        );

        assert_eq!(
            SMSMessageResponse {
                stat: String::try_from("REC READ").unwrap(),
                sn: UCS2HexString { text: String::try_from("+36301234567").unwrap(), quoted: true },
                mid: Some(String::new()),
                date_time: String::try_from("25/04/25,10:37:39+08").unwrap(),
                message: UCS2HexString { text: String::try_from("Tamás Dömők 😎").unwrap(), quoted: false },
            },
            cmd.parse(Ok(b"+CMGR: \"REC READ\",\"002B00330036003300300031003200330034003500360037\",\"\",\"25/04/25,10:37:39+08\"\r\n00540061006D00E100730020004400F6006D0151006B0020D83DDE0E\r\n"))
                .unwrap(),
        );
    }

    #[tokio::test]
    async fn test_sms_init() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok("".as_bytes()));
        client.results.push_back(Ok("".as_bytes()));
        client.results.push_back(Ok("".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;
        assert_eq!(3, client.sent_commands.len());
        assert_eq!("AT+CMGF=1\r", client.sent_commands.get(0).unwrap());
        assert_eq!("AT+CSCS=\"UCS2\"\r", client.sent_commands.get(1).unwrap());
        assert_eq!("AT+CNMI=2,1,0,0,0\r", client.sent_commands.get(2).unwrap());
    }

    #[tokio::test]
    async fn test_send_sms() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(">".as_bytes()));
        client.results.push_back(Ok("+CMGS: 1".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        send_sms(
            &mut client,
            &mut pico,
            &String::try_from("+36301234567").unwrap(),
            &String::try_from("this is the text message").unwrap(),
        )
        .await;
        assert_eq!(2, client.sent_commands.len());
        assert_eq!(
            "AT+CMGS=\"002B00330036003300300031003200330034003500360037\"\r",
            client.sent_commands.get(0).unwrap()
        );
        assert_eq!(
            "00740068006900730020006900730020007400680065002000740065007800740020006D006500730073006100670065\x1a",
            client.sent_commands.get(1).unwrap()
        );
    }

    #[tokio::test]
    async fn test_receive_sms() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok("+CMGR: \"REC READ\",\"002B00330036003300300031003200330034003500360037\",\"\",\"26/01/10,17:25:32+04\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));
        client.results.push_back(Err(atat::InternalError::Timeout));

        let mut pico = crate::at::tests::PicoMock::default();
        receive_sms(&mut client, &mut pico).await;
        assert_eq!(2, client.sent_commands.len());
        assert_eq!("AT+CMGR=1\r", client.sent_commands.get(0).unwrap());
        assert_eq!("AT+CMGR=2\r", client.sent_commands.get(1).unwrap());
    }

    #[tokio::test]
    async fn test_read_sms() {
        let mut client = crate::at::tests::ClientMock::default();

        // winter time UTC+1 (CET)
        client.results.push_back(Ok("+CMGR: \"REC READ\",\"002B00330036003300300031003200330034003500360037\",\"\",\"26/01/10,17:25:32+04\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));

        // summer time UTC+2 (CEST)
        client.results.push_back(Ok("+CMGR: \"REC UNREAD\",\"002B00330036003300300031003200330034003500360037\",\"\",\"23/08/06,15:42:16+08\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));

        // error
        client.results.push_back(Err(atat::InternalError::Timeout));

        // wrong date
        client.results.push_back(Ok("+CMGR: \"STO UNSENT\",\"002B00330036003300300031003200330034003500360037\",\"\",\"23/08/abc:16+08\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));

        // wrong date
        client.results.push_back(Ok("+CMGR: \"STO UNSENT\",\"002B00330036003300300031003200330034003500360037\",\"\",\"23/08/06,xx:42:16+08\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        let sms = read_sms(&mut client, &mut pico, 5).await.unwrap();
        assert_eq!(
            Sms {
                stat: SmsStat::ReceivedRead,
                phone_number: String::try_from("+36301234567").unwrap(),
                unix_timestamp_millis: 1768065932000, // todo off with 1 hour?
                message: String::try_from("$tATA/location/12345").unwrap(),
            },
            sms
        );

        assert_eq!(1, client.sent_commands.len());
        assert_eq!("AT+CMGR=5\r", client.sent_commands.get(0).unwrap());

        let sms = read_sms(&mut client, &mut pico, 12).await.unwrap();
        assert_eq!(
            Sms {
                stat: SmsStat::ReceivedUnread,
                phone_number: String::try_from("+36301234567").unwrap(),
                unix_timestamp_millis: 1691336536000, // todo off with 2 hour?
                message: String::try_from("$tATA/location/12345").unwrap(),
            },
            sms
        );

        assert_eq!(2, client.sent_commands.len());
        assert_eq!("AT+CMGR=12\r", client.sent_commands.get(1).unwrap());

        assert_eq!(true, read_sms(&mut client, &mut pico, 20).await.is_err());
        assert_eq!(3, client.sent_commands.len());
        assert_eq!("AT+CMGR=20\r", client.sent_commands.get(2).unwrap());

        let sms = read_sms(&mut client, &mut pico, 3).await.unwrap();
        assert_eq!(
            Sms {
                stat: SmsStat::StoredUnsent,
                phone_number: String::try_from("+36301234567").unwrap(),
                unix_timestamp_millis: 946684800000, // defaults to 2000.01.01 00:00+00
                message: String::try_from("$tATA/location/12345").unwrap(),
            },
            sms
        );

        assert_eq!(4, client.sent_commands.len());
        assert_eq!("AT+CMGR=3\r", client.sent_commands.get(3).unwrap());

        let sms = read_sms(&mut client, &mut pico, 9).await.unwrap();
        assert_eq!(
            Sms {
                stat: SmsStat::StoredUnsent,
                phone_number: String::try_from("+36301234567").unwrap(),
                unix_timestamp_millis: 1691282536000, // fallbacks to August 6, 2023 12:42:16 AM
                message: String::try_from("$tATA/location/12345").unwrap(),
            },
            sms
        );

        assert_eq!(5, client.sent_commands.len());
        assert_eq!("AT+CMGR=9\r", client.sent_commands.get(4).unwrap());
    }

    #[test]
    fn test_preferred_sms_storage_response() {
        let cmd = AtPreferredSmsStorageRead;
        assert_eq!(
            PreferredSmsStorageResponse {
                mem1: String::try_from("SM").unwrap(),
                used1: 5,
                total1: 20,
                mem2: String::try_from("SM").unwrap(),
                used2: 5,
                total2: 20,
                mem3: String::try_from("SM").unwrap(),
                used3: 5,
                total3: 20,
            },
            cmd.parse(Ok(b"+CPMS: \"SM\",5,20,\"SM\",5,20,\"SM\",5,20\r\n"))
                .unwrap()
        );
    }

    #[tokio::test]
    async fn test_prune_old_sms_noop_when_under_limit() {
        let mut client = crate::at::tests::ClientMock::default();
        client
            .results
            .push_back(Ok(b"+CPMS: \"SM\",2,20,\"SM\",2,20,\"SM\",2,20\r\n"));
        let mut pico = crate::at::tests::PicoMock::default();

        assert_eq!(0, prune_old_sms(&mut client, &mut pico, 5).await);
        assert_eq!(1, client.sent_commands.len());
        assert_eq!("AT+CPMS?\r", client.sent_commands[0]);
    }

    #[tokio::test]
    async fn test_prune_old_sms_deletes_oldest_first() {
        let mut client = crate::at::tests::ClientMock::default();
        // 4 messages stored across slots 1..=5 (slot 2 empty), keep newest 2.
        client
            .results
            .push_back(Ok(b"+CPMS: \"SM\",4,20,\"SM\",4,20,\"SM\",4,20\r\n"));
        // Slot 1: 2026-01-03 (newest)
        client.results.push_back(Ok(
            b"+CMGR: \"REC READ\",\"002B0031\",\"\",\"26/01/03,10:00:00+00\"\r\n0061\r\n",
        ));
        // Slot 2: empty
        client.results.push_back(Err(atat::InternalError::Error));
        // Slot 3: 2026-01-01 (oldest -> delete)
        client.results.push_back(Ok(
            b"+CMGR: \"REC READ\",\"002B0031\",\"\",\"26/01/01,10:00:00+00\"\r\n0062\r\n",
        ));
        // Slot 4: 2026-01-04 (newest)
        client.results.push_back(Ok(
            b"+CMGR: \"REC UNREAD\",\"002B0031\",\"\",\"26/01/04,10:00:00+00\"\r\n0063\r\n",
        ));
        // Slot 5: 2026-01-02 (second oldest -> delete)
        client.results.push_back(Ok(
            b"+CMGR: \"REC READ\",\"002B0031\",\"\",\"26/01/02,10:00:00+00\"\r\n0064\r\n",
        ));
        // Deletes for slots 3 and 5
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(b""));
        let mut pico = crate::at::tests::PicoMock::default();

        assert_eq!(2, prune_old_sms(&mut client, &mut pico, 2).await);
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec![
                "AT+CPMS?\r",
                "AT+CMGR=1,1\r",
                "AT+CMGR=2,1\r",
                "AT+CMGR=3,1\r",
                "AT+CMGR=4,1\r",
                "AT+CMGR=5,1\r",
                "AT+CMGD=3,0\r",
                "AT+CMGD=5,0\r",
            ]
        );
    }
}
