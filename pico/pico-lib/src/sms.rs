use defmt::Format;

use atat::AtatCmd;
use atat::atat_derive::AtatCmd;
use atat::atat_derive::AtatEnum;
use atat::atat_derive::AtatResp;
use atat::heapless::String;
use defmt::{debug, info, warn};

use crate::at::NoResponse;
use crate::hexstr::UCS2HexString;
use crate::utils::{AtatError, send_command_logged, send_command_logged_retry};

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

// 4.2.9 AT+CPMS=<mem1>,<mem2>,<mem3> Preferred SMS Message Storage
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CPMS", PreferredSmsStorageWriteResponse, timeout_ms = 5000)]
pub struct AtPreferredSmsStorageWrite {
    pub mem1: String<8>,
    pub mem2: String<8>,
    pub mem3: String<8>,
}

// +CPMS: <used1>,<total1>,<used2>,<total2>,<used3>,<total3>
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct PreferredSmsStorageWriteResponse {
    #[at_arg(position = 0)]
    pub used1: u32,
    #[at_arg(position = 1)]
    pub total1: u32,
    #[at_arg(position = 2)]
    pub used2: u32,
    #[at_arg(position = 3)]
    pub total2: u32,
    #[at_arg(position = 4)]
    pub used3: u32,
    #[at_arg(position = 5)]
    pub total3: u32,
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
#[at_cmd("+CMGF", NoResponse, timeout_ms = 5000)]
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
// Sent with AT+CSCS="IRA" and GSM 7-bit DCS (AT+CSMP=17,167,0,0) so ASCII payloads fit up to 160 chars.
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGS", NoResponse, timeout_ms = 5000)] // NoResponse == waiting for prompt ">"
pub struct AtSMSSend {
    pub number: String<30>,
}

#[derive(Clone, Debug)]
pub struct AtSMSData {
    pub message: String<160>,
}

impl<'a> AtatCmd for AtSMSData {
    type Response = SMSDataResponse;

    const MAX_TIMEOUT_MS: u32 = 60000;

    fn write(&self, buf: &mut [u8]) -> usize {
        let bytes = self.message.as_bytes();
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
            Err(e) => Err(e.into()),
        }
    }
}

// 4.2.6 AT+CMGW Write SMS Message to Memory
// AT+CMGW=<da>[,<toda>[,<stat>]]<CR>text is entered[ctrl-Z/ESC]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGW", NoResponse, timeout_ms = 5000)] // NoResponse == waiting for prompt ">"
pub struct AtSMSWriteToMemory {
    pub number: String<30>,
}

#[derive(Clone, Debug)]
pub struct AtSMSWriteData {
    pub message: String<160>,
}

// +CMGW: <index>
#[derive(Debug, Clone, AtatResp, PartialEq, Eq, Default)]
pub struct SMSWriteDataResponse {
    pub index: u32,
}

impl AtatCmd for AtSMSWriteData {
    type Response = SMSWriteDataResponse;

    const MAX_TIMEOUT_MS: u32 = 5000;

    fn write(&self, buf: &mut [u8]) -> usize {
        let bytes = self.message.as_bytes();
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
                let s = v.strip_prefix(b"+CMGW:").ok_or(atat::Error::Parse)?;
                let s = core::str::from_utf8(s)
                    .map_err(|_| atat::Error::Parse)?
                    .trim();
                let index: u32 = s.parse().map_err(|_| atat::Error::Parse)?;
                Ok(SMSWriteDataResponse { index })
            }
            Err(e) => Err(e.into()),
        }
    }
}

// 4.2.4 AT+CMGR=<index> (IRA text-mode read-back of a stored SMS-SUBMIT draft for verification)
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGR", StoredSmsBodyResponse, parse = parse_stored_sms_body, timeout_ms = 5000)]
pub struct AtReadStoredSmsBody {
    pub index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StoredSmsBodyResponse {
    pub body: String<160>,
}

impl atat::AtatResp for StoredSmsBodyResponse {}

fn parse_stored_sms_body(response: &[u8]) -> Result<StoredSmsBodyResponse, AtatError> {
    if !response.starts_with(b"+CMGR:") {
        return Err(atat::Error::Parse.into());
    }
    let body_bytes = if let Some(pos) = response.windows(2).position(|w| w == b"\r\n") {
        &response[pos + 2..]
    } else if let Some(pos) = response.iter().position(|&b| b == b'\n') {
        &response[pos + 1..]
    } else {
        return Err(atat::Error::Parse.into());
    };
    let body_str = core::str::from_utf8(body_bytes)?;
    let body = String::<160>::try_from(body_str).map_err(|_| atat::Error::Parse)?;
    Ok(StoredSmsBodyResponse { body })
}

// 4.2.7 AT+CMSS Send SMS Message from Storage
// AT+CMSS=<index>
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMSS", SendStoredSmsResponse, parse = parse_cmss_response, timeout_ms = 60000)]
pub struct AtSendStoredSms {
    pub index: u32,
}

// +CMSS: <mr>
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SendStoredSmsResponse {
    pub mr: i32,
}

impl atat::AtatResp for SendStoredSmsResponse {}

fn parse_cmss_response(response: &[u8]) -> Result<SendStoredSmsResponse, AtatError> {
    let s = response.strip_prefix(b"+CMSS:").ok_or(atat::Error::Parse)?;
    let s = core::str::from_utf8(s)?.trim();
    let mr: i32 = s.parse()?;
    Ok(SendStoredSmsResponse { mr })
}

// 4.2.15 AT+CSMP Set SMS Text Mode Parameters
// AT+CSMP=<fo>,<vp>,<pid>,<dcs>
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CSMP", NoResponse, timeout_ms = 5000)]
pub struct AtSetSmsTextModeParamsWrite {
    pub fo: u8,
    pub vp: u8,
    pub pid: u8,
    pub dcs: u8,
}

// +CMGS: <mr>
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct SMSDataResponse {
    mr: i32, // GSM 03.40 TP-Message-Reference in integer format
}

/// Maximum number of unread SMS indices collected in a single sweep.
pub const MAX_UNREAD_SMS_LIST: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UnreadSmsListResponse {
    pub indices: atat::heapless::Vec<u32, MAX_UNREAD_SMS_LIST>,
}

impl atat::AtatResp for UnreadSmsListResponse {}

// 4.2.3 AT+CMGL List SMS Messages from Preferred Store
// AT+CMGL=<stat>[,<mode>]
// NOTE: Do NOT register `+CMGL` as a URC in `urc.rs`; all `+CMGL:` lines belong to this response.
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMGL", UnreadSmsListResponse, parse = parse_cmgl_unread_indices, timeout_ms = 5000)]
pub struct AtListSmsMessagesWrite {
    pub stat: String<16>,
    pub mode: Option<ReadSMSMode>,
}

const DEFAULT_SMS_EPOCH_MILLIS: i64 = 946_684_800_000;

fn parse_cmgl_timestamp_millis(after_idx: &str) -> i64 {
    // Quoted fields after `<index>,`: `"REC UNREAD"`, `"<oa>"`, `["<alpha>"]`, `"<scts>"`.
    // Scan quoted tokens and pick the first one that parses as a GSM SMSC timestamp.
    let mut rest = after_idx;
    while let Some(open) = rest.find('"') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('"') else {
            break;
        };
        let token = &after_open[..close];
        if let Some(ts) = crate::utils::parse_gsm_timestamp_millis(token) {
            return ts;
        }
        rest = &after_open[close + 1..];
    }
    DEFAULT_SMS_EPOCH_MILLIS
}

fn parse_cmgl_unread_indices(response: &[u8]) -> Result<UnreadSmsListResponse, AtatError> {
    let mut entries: atat::heapless::Vec<(i64, u32), MAX_UNREAD_SMS_LIST> =
        atat::heapless::Vec::new();
    for raw_line in response.split(|&b| b == b'\n') {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        let Some(rest) = line.strip_prefix(b"+CMGL:") else {
            continue;
        };
        let Ok(rest_str) = core::str::from_utf8(rest) else {
            continue;
        };
        let rest_str = rest_str.trim_start();
        let Some((idx_str, after_idx)) = rest_str.split_once(',') else {
            continue;
        };
        if !after_idx.trim_start().starts_with("\"REC UNREAD\"") {
            continue;
        }
        if let Ok(idx) = idx_str.trim().parse::<u32>() {
            let ts = parse_cmgl_timestamp_millis(after_idx);
            let _ = entries.push((ts, idx));
        }
    }
    // Sort chronologically (oldest first, newest last) so newer commands (e.g. SetConfig)
    // always run after older ones regardless of SIM/ME storage slot reuse.
    entries.sort_unstable();
    let mut indices = atat::heapless::Vec::new();
    for (_, idx) in entries {
        let _ = indices.push(idx);
    }
    Ok(UnreadSmsListResponse { indices })
}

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
#[at_cmd("+CNMI", NoResponse, timeout_ms = 5000)]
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
#[at_cmd("+CSCS", NoResponse, timeout_ms = 5000)]
pub struct AtSelectTECharsetWrite {
    pub chset: String<30>, // "GSM" 7-bit, "UCS2", "IRA", "HEX", "PCCP", "PCDN", "8859-1"
}

const SMS_INIT_RETRIES: u8 = 3;
const CHARSET_RETRIES: u8 = 3;

async fn set_te_charset<T: atat::asynch::AtatClient>(
    client: &mut T,
    chset: &str,
    context: &str,
) -> Result<(), atat::Error> {
    send_command_logged_retry(
        client,
        &AtSelectTECharsetWrite {
            chset: String::try_from(chset).unwrap(),
        },
        context,
        CHARSET_RETRIES,
    )
    .await
    .map(|_| ())
}

pub async fn init<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
) {
    // Text mode with IRA as default charset; read_sms / prune_old_sms explicitly switch to
    // UCS2 before AT+CMGR, and send_sms / AT+CMGL explicitly select IRA.
    send_command_logged_retry(
        client,
        &AtSelectSMSMessageFormatWrite {
            mode: MessageMode::Text,
        },
        "AtSelectSMSMessageFormatWrite",
        SMS_INIT_RETRIES,
    )
    .await
    .ok();

    // Ensure default GSM 7-bit Data Coding Scheme (dcs = 0) so outgoing text-mode SMS
    // support the full 160-character single-SMS limit.
    send_command_logged_retry(
        client,
        &AtSetSmsTextModeParamsWrite {
            fo: 17,
            vp: 167,
            pid: 0,
            dcs: 0,
        },
        "AtSetSmsTextModeParamsWrite",
        SMS_INIT_RETRIES,
    )
    .await
    .ok();

    set_te_charset(client, "IRA", "AtSelectTECharsetWrite IRA")
        .await
        .ok();

    // Use combined SIM + phone storage ("MT") so AT+CPMS?, AT+CMGR, and AT+CMGD
    // account for both SM and ME slots instead of leaving ME overflow unpruned.
    send_command_logged_retry(
        client,
        &AtPreferredSmsStorageWrite {
            mem1: String::try_from("MT").unwrap(),
            mem2: String::try_from("MT").unwrap(),
            mem3: String::try_from("MT").unwrap(),
        },
        "AtPreferredSmsStorageWrite",
        SMS_INIT_RETRIES,
    )
    .await
    .ok();

    send_command_logged_retry(
        client,
        &AtNewSMSMessageIndicationsWrite {
            mode: SMSIndicationsMode::BufferUCRInTA,
            mt: Some(MtMode::SMSStoredInMETAToTE),
            bm: Some(CBMMode::NoCBMToTE),
            ds: Some(DSMode::NoDSToTE),
            bfr: Some(BFRMode::TAFlushedToTE),
        },
        "AtNewSMSMessageIndicationsWrite",
        SMS_INIT_RETRIES,
    )
    .await
    .ok();
}

const SEND_SMS_VERIFY_ATTEMPTS: u8 = 3;
const READ_STORED_SMS_RETRIES: u8 = 2;
const DELETE_SMS_RETRIES: u8 = 3;

async fn delete_sms_retry<T: atat::asynch::AtatClient>(client: &mut T, index: u32) {
    let _ = send_command_logged_retry(
        client,
        &AtDeleteSmsWrite {
            index,
            delflag: Some(DeleteSmsFlag::SpecifiedIndex),
        },
        "AtDeleteSmsWrite",
        DELETE_SMS_RETRIES,
    )
    .await;
}

async fn send_sms_direct<T: atat::asynch::AtatClient>(
    client: &mut T,
    number: &String<30>,
    message: &String<160>,
) {
    if send_command_logged(
        client,
        &AtSMSSend {
            number: number.clone(),
        },
        "AtSMSSend",
    )
    .await
    .is_ok()
    {
        send_command_logged(
            client,
            &AtSMSData {
                message: message.clone(),
            },
            "AtSMSData",
        )
        .await
        .ok();
    }
}

/// Sends an ASCII/GSM-7 SMS reliably over a no-flow-control UART link:
/// 1. Explicitly selects `IRA` charset so SIM868 accepts up to 160 chars.
/// 2. Writes a draft to SIM868 storage via `AT+CMGW`, reads it back via `AT+CMGR=<idx>`,
///    and verifies the stored text matches `message` before transmitting via `AT+CMSS=<idx>`
///    and deleting the temporary slot via `AT+CMGD=<idx>,0`. Any UART TX corruption/drop
///    is caught locally and retried (up to 3 attempts) instead of sending a garbled SMS.
/// 3. Falls back to direct `AT+CMGS` if `AT+CMGW` fails (e.g. SIM/ME storage is full).
pub async fn send_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
    number: &String<30>,
    message: &String<160>,
) {
    debug!(
        "SMS SEND len={} message={}",
        message.len(),
        message.as_str()
    );

    // Outgoing SMS are pure ASCII/GSM-7. Explicitly select IRA so SIM868 accepts up to
    // 160 chars (161 B on UART) regardless of whatever charset a previous read used.
    if set_te_charset(client, "IRA", "AtSelectTECharsetWrite IRA")
        .await
        .is_err()
    {
        return;
    }

    let expected = message.as_str().trim_end_matches(['\r', '\n']);

    for _ in 0..SEND_SMS_VERIFY_ATTEMPTS {
        if send_command_logged(
            client,
            &AtSMSWriteToMemory {
                number: number.clone(),
            },
            "AtSMSWriteToMemory",
        )
        .await
        .is_err()
        {
            warn!("AT+CMGW prompt failed; falling back to direct AT+CMGS");
            break;
        }

        let Ok(written) = send_command_logged(
            client,
            &AtSMSWriteData {
                message: message.clone(),
            },
            "AtSMSWriteData",
        )
        .await
        else {
            warn!("AT+CMGW data write failed; falling back to direct AT+CMGS");
            break;
        };

        let verified = match send_command_logged_retry(
            client,
            &AtReadStoredSmsBody {
                index: written.index,
            },
            "AtReadStoredSmsBody",
            READ_STORED_SMS_RETRIES,
        )
        .await
        {
            Ok(stored) => {
                let actual = stored.body.as_str().trim_end_matches(['\r', '\n']);
                if actual == expected {
                    true
                } else {
                    warn!(
                        "SMS draft mismatch in slot {} (expected len={}, got len={}), retrying",
                        written.index,
                        expected.len(),
                        actual.len()
                    );
                    debug!("  expected={}", expected);
                    debug!("  actual={}", actual);
                    false
                }
            }
            Err(_) => {
                warn!(
                    "Could not read back SMS draft in slot {}, retrying",
                    written.index
                );
                false
            }
        };

        if verified {
            let sent = send_command_logged(
                client,
                &AtSendStoredSms {
                    index: written.index,
                },
                "AtSendStoredSms",
            )
            .await;
            delete_sms_retry(client, written.index).await;
            if sent.is_ok() {
                return;
            }
            warn!("AT+CMSS failed for slot {}, retrying", written.index);
        } else {
            delete_sms_retry(client, written.index).await;
        }
    }

    send_sms_direct(client, number, message).await;
}

const READ_SMS_RETRIES: u8 = 3;

fn parse_sms_response(v: SMSMessageResponse) -> Result<Sms, &'static str> {
    info!(
        "SMS RESP state={} date={} sender={} message={}",
        v.stat, v.date_time, v.sn, v.message
    );
    // Time zone is given in quarters of an hour (e.g. Hungary: +04 winter, +08 summer).
    // Fall back to 2000-01-01T00:00:00Z if the SMSC timestamp is absent/unparseable.
    let utc_millis = crate::utils::parse_gsm_timestamp_millis(v.date_time.as_str())
        .unwrap_or(DEFAULT_SMS_EPOCH_MILLIS);

    Ok(Sms {
        stat: v.stat.as_str().parse()?,
        phone_number: v.sn.text,
        unix_timestamp_millis: utc_millis,
        message: v.message.text,
    })
}

/// Reads an SMS for processing without losing it to a transient UART framing/overrun error:
/// 1. Explicitly selects `UCS2` charset (with retries) so `AT+CMGR` always returns UTF-16 hex
///    even if a prior command left the modem in `IRA`.
/// 2. Reads with `AT+CMGR=<index>,1` (`NotChangeStatusOfSMSRecord`) with up to 3 attempts so
///    a glitched response never flips the slot to `REC READ` before we decode it.
/// 3. Once decoded, if its status was `REC UNREAD`, marks it as read via `AT+CMGR=<index>`.
pub async fn read_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
    index: u32,
) -> Result<Sms, &'static str> {
    if set_te_charset(client, "UCS2", "AtSelectTECharsetWrite UCS2")
        .await
        .is_err()
    {
        return Err("could not set UCS2 charset");
    }

    let sms = match send_command_logged_retry(
        client,
        &AtReadSMSMessagesWrite {
            index,
            mode: Some(ReadSMSMode::NotChangeStatusOfSMSRecord),
        },
        "AtReadSMSMessagesWrite",
        READ_SMS_RETRIES,
    )
    .await
    {
        Ok(v) => parse_sms_response(v)?,
        Err(_) => return Err("could not read SMS"),
    };

    if sms.stat == SmsStat::ReceivedUnread {
        let _ = send_command_logged(
            client,
            &AtReadSMSMessagesWrite { index, mode: None },
            "AtReadSMSMessagesWrite mark-read",
        )
        .await;
    }

    Ok(sms)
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
        Ok(v) => parse_sms_response(v),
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

/// Lists the storage indices of all `REC UNREAD` SMS messages in chronological order without
/// changing their read status. Explicitly selects `IRA` for compact `AT+CMGL="REC UNREAD",1`,
/// and if `AT+CMGL` fails (e.g. buffer overflow), explicitly selects `UCS2` before falling
/// back to per-slot `AT+CMGR=<idx>,1` scanning.
pub async fn list_unread_sms_indices<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
) -> atat::heapless::Vec<u32, MAX_UNREAD_SMS_LIST> {
    if set_te_charset(client, "IRA", "AtSelectTECharsetWrite IRA")
        .await
        .is_ok()
        && let Ok(resp) = send_command_logged(
            client,
            &AtListSmsMessagesWrite {
                stat: String::try_from("REC UNREAD").unwrap(),
                mode: Some(ReadSMSMode::NotChangeStatusOfSMSRecord),
            },
            "AtListSmsMessagesWrite",
        )
        .await
    {
        return resp.indices;
    }

    // Fallback: explicitly select UCS2 before scanning occupied slots one-by-one.
    if set_te_charset(client, "UCS2", "AtSelectTECharsetWrite UCS2")
        .await
        .is_err()
    {
        return atat::heapless::Vec::new();
    }

    let mut entries: atat::heapless::Vec<(i64, u32), MAX_UNREAD_SMS_LIST> =
        atat::heapless::Vec::new();
    let Ok(storage) = send_command_logged(
        client,
        &AtPreferredSmsStorageRead,
        "AtPreferredSmsStorageRead",
    )
    .await
    else {
        return atat::heapless::Vec::new();
    };

    let scan_limit = storage.total1.min(MAX_SMS_SCAN_SLOTS);
    let mut seen = 0u32;
    for index in 1..=scan_limit {
        if seen >= storage.used1 {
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
            seen += 1;
            if sms.stat == SmsStat::ReceivedUnread
                && entries.push((sms.unix_timestamp_millis, index)).is_err()
            {
                break;
            }
        }
    }
    entries.sort_unstable();
    let mut indices = atat::heapless::Vec::new();
    for (_, idx) in entries {
        let _ = indices.push(idx);
    }
    indices
}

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

    // Always leave at least one free slot when capacity > 1 so storage cannot wedge at
    // 100% full if keep_n >= total1 (e.g., default keep_n = 20 on a 20-slot SIM).
    let effective_keep = if storage.total1 > 1 {
        keep_n.min(storage.total1 - 1)
    } else {
        keep_n
    };

    if storage.used1 <= effective_keep {
        return 0;
    }

    // Explicitly select UCS2 before reading slots via AT+CMGR.
    if set_te_charset(client, "UCS2", "AtSelectTECharsetWrite UCS2")
        .await
        .is_err()
    {
        return 0;
    }

    let scan_limit = storage.total1.min(MAX_SMS_SCAN_SLOTS);
    let mut entries: alloc::vec::Vec<(bool, i64, u32)> = alloc::vec::Vec::new();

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
            entries.push((
                sms.stat == SmsStat::ReceivedUnread,
                sms.unix_timestamp_millis,
                index,
            ));
        }
    }

    if entries.len() <= effective_keep as usize {
        return 0;
    }

    // Delete already-read messages before unread ones, oldest first, tie-break by lower index.
    entries.sort_unstable();
    let to_delete = entries.len() - effective_keep as usize;
    let mut deleted = 0u32;

    for (_, _, index) in entries.into_iter().take(to_delete) {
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
                number: String::try_from("+36301234567").unwrap(),
            },
            "AT+CMGS=\"+36301234567\"\r",
        ),
        test_at_send_sms_2: (
            AtSMSData {
                message: String::try_from("this is the text message").unwrap(),
            },
            "this is the text message\x1a",
        ),
        test_at_write_sms_to_memory: (
            AtSMSWriteToMemory {
                number: String::try_from("+36301234567").unwrap(),
            },
            "AT+CMGW=\"+36301234567\"\r",
        ),
        test_at_write_sms_data: (
            AtSMSWriteData {
                message: String::try_from("this is the text message").unwrap(),
            },
            "this is the text message\x1a",
        ),
        test_at_read_stored_sms_body: (
            AtReadStoredSmsBody { index: 9 },
            "AT+CMGR=9\r",
        ),
        test_at_send_stored_sms: (
            AtSendStoredSms { index: 9 },
            "AT+CMSS=9\r",
        ),
        test_at_set_sms_text_mode_params_write: (
            AtSetSmsTextModeParamsWrite {
                fo: 17,
                vp: 167,
                pid: 0,
                dcs: 0,
            },
            "AT+CSMP=17,167,0,0\r",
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
        test_at_preferred_sms_storage_write: (
            AtPreferredSmsStorageWrite {
                mem1: String::try_from("MT").unwrap(),
                mem2: String::try_from("MT").unwrap(),
                mem3: String::try_from("MT").unwrap(),
            },
            "AT+CPMS=\"MT\",\"MT\",\"MT\"\r",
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
            message: String::try_from("data").unwrap(),
        };

        assert_eq!(
            SMSDataResponse { mr: 13 },
            cmd.parse(Ok(b"+CMGS: 13")).unwrap(),
        );
        assert_eq!(
            Err(atat::Error::Error),
            cmd.parse(Err(atat::InternalError::Error)),
        );
        assert_eq!(
            Err(atat::Error::Timeout),
            cmd.parse(Err(atat::InternalError::Timeout)),
        );
    }

    #[test]
    fn test_cmgw_readback_and_cmss_responses() {
        let write_cmd = AtSMSWriteData {
            message: String::try_from("$Tata/abc").unwrap(),
        };
        assert_eq!(
            SMSWriteDataResponse { index: 9 },
            write_cmd.parse(Ok(b"+CMGW: 9")).unwrap()
        );
        assert_eq!(
            Err(atat::Error::Error),
            write_cmd.parse(Err(atat::InternalError::Error))
        );

        let read_cmd = AtReadStoredSmsBody { index: 9 };
        assert_eq!(
            StoredSmsBodyResponse {
                body: String::try_from("$Tata/CAESLgol").unwrap(),
            },
            read_cmd
                .parse(Ok(
                    b"+CMGR: \"STO UNSENT\",\"+36301234567\",\"\"\r\n$Tata/CAESLgol"
                ))
                .unwrap()
        );
        assert_eq!(
            Err(atat::Error::Parse),
            read_cmd.parse(Ok(b"NOT_A_CMGR_RESPONSE"))
        );

        let send_cmd = AtSendStoredSms { index: 9 };
        assert_eq!(
            SendStoredSmsResponse { mr: 29 },
            send_cmd.parse(Ok(b"+CMSS: 29")).unwrap()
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
        client.results.push_back(Ok(b"+CPMS: 0,70,0,70,0,70\r\n"));
        client.results.push_back(Ok("".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;
        assert_eq!(5, client.sent_commands.len());
        assert_eq!("AT+CMGF=1\r", client.sent_commands.get(0).unwrap());
        assert_eq!("AT+CSMP=17,167,0,0\r", client.sent_commands.get(1).unwrap());
        assert_eq!("AT+CSCS=\"IRA\"\r", client.sent_commands.get(2).unwrap());
        assert_eq!(
            "AT+CPMS=\"MT\",\"MT\",\"MT\"\r",
            client.sent_commands.get(3).unwrap()
        );
        assert_eq!("AT+CNMI=2,1,0,0,0\r", client.sent_commands.get(4).unwrap());
    }

    #[tokio::test]
    async fn test_sms_init_retries_on_transient_timeout() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CMGF=1
        client.results.push_back(Err(atat::InternalError::Timeout)); // AT+CSMP attempt 1
        client.results.push_back(Ok(b"")); // AT+CSMP attempt 2
        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        client.results.push_back(Ok(b"+CPMS: 0,70,0,70,0,70\r\n")); // AT+CPMS="MT"...
        client.results.push_back(Ok(b"")); // AT+CNMI

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;
        assert_eq!(6, client.sent_commands.len());
        assert_eq!("AT+CSMP=17,167,0,0\r", client.sent_commands[1]);
        assert_eq!("AT+CSMP=17,167,0,0\r", client.sent_commands[2]);
    }

    #[tokio::test]
    async fn test_send_sms_verified_via_cmgw_cmgr_cmss_cmgd() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        client.results.push_back(Ok(b"")); // AT+CMGW prompt
        client.results.push_back(Ok(b"+CMGW: 9")); // AtSMSWriteData
        client.results.push_back(Ok(
            b"+CMGR: \"STO UNSENT\",\"+36301234567\",\"\"\r\nthis is the text message",
        )); // AtReadStoredSmsBody
        client.results.push_back(Ok(b"+CMSS: 29")); // AtSendStoredSms
        client.results.push_back(Ok(b"")); // AT+CMGD=9,0

        let mut pico = crate::at::tests::PicoMock::default();
        send_sms(
            &mut client,
            &mut pico,
            &String::try_from("+36301234567").unwrap(),
            &String::try_from("this is the text message").unwrap(),
        )
        .await;
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec![
                "AT+CSCS=\"IRA\"\r",
                "AT+CMGW=\"+36301234567\"\r",
                "this is the text message\x1a",
                "AT+CMGR=9\r",
                "AT+CMSS=9\r",
                "AT+CMGD=9,0\r",
            ]
        );
    }

    #[tokio::test]
    async fn test_send_sms_retries_when_stored_draft_is_corrupted() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        // Attempt 1: UART TX drops characters mid-payload (like the real `"` glitch).
        client.results.push_back(Ok(b"")); // AT+CMGW prompt
        client.results.push_back(Ok(b"+CMGW: 9")); // AtSMSWriteData
        client.results.push_back(Ok(
            b"+CMGR: \"STO UNSENT\",\"+36301234567\",\"\"\r\n$Tata/corrupt\"body",
        )); // mismatch!
        client.results.push_back(Ok(b"")); // AT+CMGD=9,0 deletes corrupted draft
        // Attempt 2: stored draft matches -> sends via AT+CMSS and deletes slot.
        client.results.push_back(Ok(b"")); // AT+CMGW prompt
        client.results.push_back(Ok(b"+CMGW: 9")); // AtSMSWriteData
        client.results.push_back(Ok(
            b"+CMGR: \"STO UNSENT\",\"+36301234567\",\"\"\r\n$Tata/expected_clean_payload",
        )); // matches!
        client.results.push_back(Ok(b"+CMSS: 30")); // AtSendStoredSms
        client.results.push_back(Ok(b"")); // AT+CMGD=9,0

        let mut pico = crate::at::tests::PicoMock::default();
        send_sms(
            &mut client,
            &mut pico,
            &String::try_from("+36301234567").unwrap(),
            &String::try_from("$Tata/expected_clean_payload").unwrap(),
        )
        .await;
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec![
                "AT+CSCS=\"IRA\"\r",
                "AT+CMGW=\"+36301234567\"\r",
                "$Tata/expected_clean_payload\x1a",
                "AT+CMGR=9\r",
                "AT+CMGD=9,0\r",
                "AT+CMGW=\"+36301234567\"\r",
                "$Tata/expected_clean_payload\x1a",
                "AT+CMGR=9\r",
                "AT+CMSS=9\r",
                "AT+CMGD=9,0\r",
            ]
        );
    }

    #[tokio::test]
    async fn test_send_sms_falls_back_to_cmgs_when_cmgw_storage_fails() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        client.results.push_back(Ok(b"")); // AT+CMGW prompt
        client.results.push_back(Err(atat::InternalError::Error)); // +CMS ERROR: 322 (memory full)
        client.results.push_back(Ok(b"")); // AT+CMGS fallback prompt
        client.results.push_back(Ok(b"+CMGS: 1")); // AtSMSData

        let mut pico = crate::at::tests::PicoMock::default();
        send_sms(
            &mut client,
            &mut pico,
            &String::try_from("+36301234567").unwrap(),
            &String::try_from("this is the text message").unwrap(),
        )
        .await;
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec![
                "AT+CSCS=\"IRA\"\r",
                "AT+CMGW=\"+36301234567\"\r",
                "this is the text message\x1a",
                "AT+CMGS=\"+36301234567\"\r",
                "this is the text message\x1a",
            ]
        );
    }

    #[tokio::test]
    async fn test_send_sms_aborts_data_when_cmgs_prompt_fails() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        client.results.push_back(Err(atat::InternalError::Error)); // AT+CMGW prompt fails -> fallback
        client.results.push_back(Err(atat::InternalError::Timeout)); // AT+CMGS fails
        let mut pico = crate::at::tests::PicoMock::default();

        send_sms(
            &mut client,
            &mut pico,
            &String::<30>::try_from("+36301234567").unwrap(),
            &String::<160>::try_from("$tATA/location/12345").unwrap(),
        )
        .await;
        assert_eq!(3, client.sent_commands.len());
        assert_eq!("AT+CSCS=\"IRA\"\r", client.sent_commands[0]);
        assert!(client.sent_commands[1].starts_with("AT+CMGW="));
        assert!(client.sent_commands[2].starts_with("AT+CMGS="));
    }

    #[tokio::test]
    async fn test_read_sms() {
        let mut client = crate::at::tests::ClientMock::default();

        // winter time UTC+1 (CET), already read -> sets UCS2, reads mode 1, no mark-read call
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        client.results.push_back(Ok("+CMGR: \"REC READ\",\"002B00330036003300300031003200330034003500360037\",\"\",\"26/01/10,17:25:32+04\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));

        // summer time UTC+2 (CEST), unread -> sets UCS2, reads mode 1 then marks read with mode 0
        let unread_raw = "+CMGR: \"REC UNREAD\",\"002B00330036003300300031003200330034003500360037\",\"\",\"23/08/06,15:42:16+08\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes();
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        client.results.push_back(Ok(unread_raw));
        client.results.push_back(Ok(unread_raw)); // mark-read AT+CMGR=12

        // error across all 3 retry attempts
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        client.results.push_back(Err(atat::InternalError::Timeout));
        client.results.push_back(Err(atat::InternalError::Timeout));
        client.results.push_back(Err(atat::InternalError::Timeout));

        // wrong date
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        client.results.push_back(Ok("+CMGR: \"STO UNSENT\",\"002B00330036003300300031003200330034003500360037\",\"\",\"23/08/abc:16+08\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));

        // wrong date
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        client.results.push_back(Ok("+CMGR: \"STO UNSENT\",\"002B00330036003300300031003200330034003500360037\",\"\",\"23/08/06,xx:42:16+08\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        let sms = read_sms(&mut client, &mut pico, 5).await.unwrap();
        assert_eq!(
            Sms {
                stat: SmsStat::ReceivedRead,
                phone_number: String::try_from("+36301234567").unwrap(),
                unix_timestamp_millis: 1_768_062_332_000, // 2026-01-10T17:25:32+01:00 -> 16:25:32Z
                message: String::try_from("$tATA/location/12345").unwrap(),
            },
            sms
        );
        assert_eq!("AT+CSCS=\"UCS2\"\r", client.sent_commands[0]);
        assert_eq!("AT+CMGR=5,1\r", client.sent_commands[1]);

        let sms = read_sms(&mut client, &mut pico, 12).await.unwrap();
        assert_eq!(
            Sms {
                stat: SmsStat::ReceivedUnread,
                phone_number: String::try_from("+36301234567").unwrap(),
                unix_timestamp_millis: 1_691_329_336_000, // 2023-08-06T15:42:16+02:00 -> 13:42:16Z
                message: String::try_from("$tATA/location/12345").unwrap(),
            },
            sms
        );
        assert_eq!("AT+CSCS=\"UCS2\"\r", client.sent_commands[2]);
        assert_eq!("AT+CMGR=12,1\r", client.sent_commands[3]);
        assert_eq!("AT+CMGR=12\r", client.sent_commands[4]);

        assert!(read_sms(&mut client, &mut pico, 20).await.is_err());
        assert_eq!("AT+CSCS=\"UCS2\"\r", client.sent_commands[5]);
        assert_eq!("AT+CMGR=20,1\r", client.sent_commands[6]);
        assert_eq!("AT+CMGR=20,1\r", client.sent_commands[7]);
        assert_eq!("AT+CMGR=20,1\r", client.sent_commands[8]);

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
        assert_eq!("AT+CMGR=3,1\r", client.sent_commands[10]);

        let sms = read_sms(&mut client, &mut pico, 9).await.unwrap();
        assert_eq!(
            Sms {
                stat: SmsStat::StoredUnsent,
                phone_number: String::try_from("+36301234567").unwrap(),
                unix_timestamp_millis: 946684800000, // invalid hour "xx" defaults to 2000-01-01T00:00Z
                message: String::try_from("$tATA/location/12345").unwrap(),
            },
            sms
        );
        assert_eq!("AT+CMGR=9,1\r", client.sent_commands[12]);
    }

    #[tokio::test]
    async fn test_read_sms_retries_on_transient_timeout_then_marks_read() {
        let mut client = crate::at::tests::ClientMock::default();
        let unread_raw = "+CMGR: \"REC UNREAD\",\"002B00330036003300300031003200330034003500360037\",\"\",\"26/12/28,15:59:38+04\"\r\n00240074004100540041002F006C006F0063006100740069006F006E002F00310032003300340035".as_bytes();
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        // Attempt 1 times out (e.g. UART framing/overrun glitch); attempt 2 succeeds.
        client.results.push_back(Err(atat::InternalError::Timeout));
        client.results.push_back(Ok(unread_raw));
        // Even if the mark-read reply glitches, read_sms still returns the decoded SMS.
        client.results.push_back(Err(atat::InternalError::Timeout));

        let mut pico = crate::at::tests::PicoMock::default();
        let sms = read_sms(&mut client, &mut pico, 21).await.unwrap();
        assert_eq!(sms.stat, SmsStat::ReceivedUnread);
        assert_eq!(sms.message.as_str(), "$tATA/location/12345");
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec![
                "AT+CSCS=\"UCS2\"\r",
                "AT+CMGR=21,1\r",
                "AT+CMGR=21,1\r",
                "AT+CMGR=21\r"
            ]
        );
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

        let write_cmd = AtPreferredSmsStorageWrite {
            mem1: String::try_from("MT").unwrap(),
            mem2: String::try_from("MT").unwrap(),
            mem3: String::try_from("MT").unwrap(),
        };
        assert_eq!(
            PreferredSmsStorageWriteResponse {
                used1: 25,
                total1: 70,
                used2: 25,
                total2: 70,
                used3: 25,
                total3: 70,
            },
            write_cmd
                .parse(Ok(b"+CPMS: 25,70,25,70,25,70\r\n"))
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
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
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
                "AT+CSCS=\"UCS2\"\r",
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

    #[tokio::test]
    async fn test_prune_old_sms_clamps_keep_below_full_capacity() {
        let mut client = crate::at::tests::ClientMock::default();
        // Storage is completely full (3/3) and keep_n == 3 (>= total1).
        // Must still prune 1 oldest message so at least one free slot remains.
        client
            .results
            .push_back(Ok(b"+CPMS: \"SM_P\",3,3,\"SM_P\",3,3,\"SM_P\",3,3\r\n"));
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        client.results.push_back(Ok(
            b"+CMGR: \"REC READ\",\"002B0031\",\"\",\"26/01/02,10:00:00+00\"\r\n0061\r\n",
        ));
        client.results.push_back(Ok(
            b"+CMGR: \"REC READ\",\"002B0031\",\"\",\"26/01/01,10:00:00+00\"\r\n0062\r\n",
        ));
        client.results.push_back(Ok(
            b"+CMGR: \"REC UNREAD\",\"002B0031\",\"\",\"26/01/03,10:00:00+00\"\r\n0063\r\n",
        ));
        client.results.push_back(Ok(b""));
        let mut pico = crate::at::tests::PicoMock::default();

        assert_eq!(1, prune_old_sms(&mut client, &mut pico, 3).await);
        assert_eq!(client.sent_commands.back().unwrap(), "AT+CMGD=2,0\r");
    }

    cmd_serialization_tests! {
        test_at_list_sms_messages_write: (
            AtListSmsMessagesWrite {
                stat: String::try_from("REC UNREAD").unwrap(),
                mode: Some(ReadSMSMode::NotChangeStatusOfSMSRecord),
            },
            "AT+CMGL=\"REC UNREAD\",1\r"
        ),
    }

    #[test]
    fn test_parse_cmgl_unread_indices() {
        let cmd = AtListSmsMessagesWrite {
            stat: String::try_from("REC UNREAD").unwrap(),
            mode: Some(ReadSMSMode::NotChangeStatusOfSMSRecord),
        };
        assert_eq!(cmd.parse(Ok(b"")).unwrap().indices.as_slice(), &[]);

        // Includes non-UTF-8 byte, a REC READ line, and out-of-order timestamps (slot 7 is
        // older than slot 1, so chronological sorting must return [7, 1, 21]).
        let raw = b"+CMGL: 1,\"REC UNREAD\",\"+36301234567\",\"\",\"26/12/28,15:58:40+04\"\r\n$Tata/abc\xff\r\n+CMGL: 99,\"REC READ\",\"+36301234567\"\r\n+CMGL: 7,\"REC UNREAD\",\"+36301234567\",\"\",\"26/12/26,10:32:26+04\"\r\n$Tata/old\r\n+CMGL: 21,\"REC UNREAD\",\"+36301234567\",\"\",\"26/12/28,15:59:41+04\"\r\n$Tata/def\r\n";
        assert_eq!(cmd.parse(Ok(raw)).unwrap().indices.as_slice(), &[7, 1, 21]);
    }

    #[tokio::test]
    async fn test_list_unread_sms_indices_via_cmgl() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        client.results.push_back(Ok(
            b"+CMGL: 5,\"REC UNREAD\",\"+36301234567\",\"\",\"26/12/28,15:58:40+04\"\r\n$Tata/a\r\n+CMGL: 21,\"REC UNREAD\",\"+36301234567\",\"\",\"26/12/28,15:59:41+04\"\r\n$Tata/b\r\n",
        ));
        let mut pico = crate::at::tests::PicoMock::default();

        let indices = list_unread_sms_indices(&mut client, &mut pico).await;
        assert_eq!(indices.as_slice(), &[5, 21]);
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec!["AT+CSCS=\"IRA\"\r", "AT+CMGL=\"REC UNREAD\",1\r",]
        );
    }

    #[tokio::test]
    async fn test_list_unread_sms_indices_falls_back_to_ucs2_slot_scan_even_if_ira_times_out() {
        let mut client = crate::at::tests::ClientMock::default();
        // AT+CSCS="IRA" times out on all 3 attempts (e.g. modem switched to IRA while OK was lost)
        client.results.push_back(Err(atat::InternalError::Timeout));
        client.results.push_back(Err(atat::InternalError::Timeout));
        client.results.push_back(Err(atat::InternalError::Timeout));
        // Fallback MUST explicitly set UCS2 before AT+CPMS? / AT+CMGR!
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        // Fallback: AT+CPMS? says 2 used out of 4 slots
        client
            .results
            .push_back(Ok(b"+CPMS: \"MT\",2,4,\"MT\",2,4,\"MT\",2,4\r\n"));
        // Slot 1: read
        client.results.push_back(Ok(
            b"+CMGR: \"REC READ\",\"002B0031\",\"\",\"26/01/01,10:00:00+00\"\r\n0061\r\n",
        ));
        // Slot 2: empty
        client.results.push_back(Err(atat::InternalError::Error));
        // Slot 3: unread
        client.results.push_back(Ok(
            b"+CMGR: \"REC UNREAD\",\"002B0031\",\"\",\"26/01/02,10:00:00+00\"\r\n0062\r\n",
        ));
        let mut pico = crate::at::tests::PicoMock::default();

        let indices = list_unread_sms_indices(&mut client, &mut pico).await;
        assert_eq!(indices.as_slice(), &[3]);
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec![
                "AT+CSCS=\"IRA\"\r",
                "AT+CSCS=\"IRA\"\r",
                "AT+CSCS=\"IRA\"\r",
                "AT+CSCS=\"UCS2\"\r",
                "AT+CPMS?\r",
                "AT+CMGR=1,1\r",
                "AT+CMGR=2,1\r",
                "AT+CMGR=3,1\r",
            ]
        );
    }
}
