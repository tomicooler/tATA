use atat::AtatCmd;
use atat::atat_derive::AtatCmd;
use atat::atat_derive::AtatEnum;
use atat::atat_derive::AtatResp;
use atat::heapless::String;
use defmt::Format;
use defmt::info;

use crate::at::NoResponse;
use crate::utils::{AtatError, send_command_logged, send_command_logged_retry};

// 6.2.19 AT+CHFA Swap the Audio Channels
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CHFA", NoResponse, timeout_ms = 5000)]
pub struct AtSwapAudioChannelsWrite {
    pub n: AudioChannels,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum AudioChannels {
    Main = 1,
    Aux = 2,
    MainHandFree = 3,
    AuxHandFree = 4,
    PCM = 5,
}

// 2.2.3 ATD Mobile Originated Call to Dial A Number
// ATD<n>[<mgsm>][;]
// ATD+36301234567,i;   <- call this number and i: Deactivates CLIR (Enable presentation of own number to called party)
#[derive(Clone, Debug)]
pub struct AtDialNumber {
    pub number: String<30>,
}

impl<'a> AtatCmd for AtDialNumber {
    type Response = NoResponse;

    fn write(&self, buf: &mut [u8]) -> usize {
        const PREFIX: &[u8] = b"ATD";
        const SUFFIX: &[u8] = b",i;\r";
        let number = self.number.as_bytes();
        let len = PREFIX.len() + number.len() + SUFFIX.len();
        buf[..PREFIX.len()].copy_from_slice(PREFIX);
        buf[PREFIX.len()..PREFIX.len() + number.len()].copy_from_slice(number);
        buf[PREFIX.len() + number.len()..len].copy_from_slice(SUFFIX);
        len
    }

    fn parse(&self, _: Result<&[u8], atat::InternalError>) -> Result<Self::Response, atat::Error> {
        Ok(NoResponse)
    }
}

// AT+CHUP; hang up the call
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CHUP;", NoResponse)]
pub struct AtHangup;

// 2.2.8 ATH Disconnect Existing Connection
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("ATH", NoResponse, cmd_prefix = "", timeout_ms = 20000)]
pub struct AtHangupIncomingCall;

// 2.2.2 ATA Answer an Incoming Call
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("ATA", NoResponse, cmd_prefix = "", timeout_ms = 20000)]
pub struct AtAnswerIncomingCall; // may be aborted by receiving a character during execution

// 3.2.18 AT+CLIP Calling Line Identification Presentation
// AT+CLIP=<n>
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CLIP", NoResponse, timeout_ms = 15000)]
pub struct AtCallingLineIdentificationPresentationWrite {
    pub n: ClipMode,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum ClipMode {
    DisableClipNotification = 0,
    EnableClipNotification = 1, // +CLIP URC
}

// +CLIP: <number>,<type>[,<subaddr>,<satype>,<alphaId>,<CLI validity>]
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct ClipUrc {
    pub number: String<30>,
    // 3GPP address type octet (e.g. 128=withheld/unknown, 129=unknown, 145=international,
    // 161=national, 177=network-specific). Kept as u8 so non-standard/withheld values
    // never fail URC parsing.
    pub type_: u8,
    pub sub_addr: Option<String<30>>,
    pub sa_type: Option<i32>,
    pub alpha_id: Option<String<30>>,
    pub cli_validity: Option<ClipValidity>,
}

#[derive(Debug, Default, Format, Clone, PartialEq, AtatEnum)]
pub enum ClipValidity {
    #[default]
    Valid = 0,
    Withheld = 1,
    NotAvailable = 2,
}

// 3.2.16 AT+CLCC List Current Calls of ME
// NOTE: Do NOT register `+CLCC` as a URC in `urc.rs`; we only poll `AT+CLCC` on demand.
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CLCC", CurrentCallsResponse, parse = parse_clcc_response, timeout_ms = 5000)]
pub struct AtListCurrentCallsExecute;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CurrentCallsResponse {
    /// Caller number of the first incoming/waiting MT call (`dir == 1`, `stat == 4 | 5`).
    /// `Some("")` means an incoming call is ringing with a withheld/unavailable caller ID.
    pub incoming_caller: Option<String<30>>,
}

impl atat::AtatResp for CurrentCallsResponse {}

fn parse_clcc_line(line: &str) -> Option<String<30>> {
    let body = line.trim().strip_prefix("+CLCC:")?.trim();
    let mut parts = body.split(',');
    let _idx: u8 = parts.next()?.trim().parse().ok()?;
    let dir: u8 = parts.next()?.trim().parse().ok()?;
    let stat: u8 = parts.next()?.trim().parse().ok()?;
    let _mode: u8 = parts.next()?.trim().parse().ok()?;
    let _mpty: u8 = parts.next()?.trim().parse().ok()?;

    // dir == 1: Mobile Terminated (incoming); stat == 4: Incoming, 5: Waiting.
    if dir != 1 || (stat != 4 && stat != 5) {
        return None;
    }

    let number = parts
        .next()
        .map(|s| s.trim().trim_matches('"'))
        .unwrap_or("");
    Some(crate::utils::truncate_to_heapless(number))
}

fn parse_clcc_response(response: &[u8]) -> Result<CurrentCallsResponse, AtatError> {
    let mut incoming_caller = None;
    for raw_line in response.split(|&b| b == b'\n') {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        if let Ok(line_str) = core::str::from_utf8(line)
            && let Some(caller) = parse_clcc_line(line_str)
        {
            incoming_caller = Some(caller);
            break;
        }
    }
    Ok(CurrentCallsResponse { incoming_caller })
}

// 6.2.4 AT+CMIC Change the Microphone Gain Level
// AT+CMIC=<channel>,<gainlevel>
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMIC", NoResponse, timeout_ms = 5000)]
pub struct AtChangeMicrophoneGainLevelWrite {
    pub channel: MicAudioChannels,
    pub gain_level: u8, // 0-15, 0dB - 1.5dB step - +22.5dB, default 10 or 6 on Main channel
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum MicAudioChannels {
    Main = 1,
    Aux = 2,
    MainHandFree = 3,
    AuxHandFree = 4,
}

// 6.2.50 AT+CEXTERNTONE Close or Open Microphone
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CEXTERNTONE", NoResponse, timeout_ms = 5000)]
pub struct AtCloseOrOpenMicrophoneWrite {
    pub mode: MicrophoneMode,
}

#[derive(Debug, Default, Format, Clone, PartialEq, AtatEnum)]
pub enum MicrophoneMode {
    #[default]
    ReOpen = 0,
    Close = 1,
}

// 6.2.56 AT+CMICBIAS Close or Open the MICBIAS
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CMICBIAS", NoResponse, timeout_ms = 5000)]
pub struct AtCloseOrOpenMicBiasWrite {
    pub mode: MicrophoneBias,
}

#[derive(Debug, Default, Format, Clone, PartialEq, AtatEnum)]
pub enum MicrophoneBias {
    Off = 0,
    #[default]
    On = 1,
}

const CALL_INIT_RETRIES: u8 = 3;

pub async fn init<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
) {
    // Note, this is NO_SAVE, and by default is enabled on my device.
    // It takes a bit of time, but having an extra Read command messes
    // up the URC handling.
    send_command_logged_retry(
        client,
        &AtCallingLineIdentificationPresentationWrite {
            n: ClipMode::EnableClipNotification,
        },
        "AtCallingLineIdentificationPresentationWrite",
        CALL_INIT_RETRIES,
    )
    .await
    .ok();

    send_command_logged_retry(
        client,
        &AtSwapAudioChannelsWrite {
            n: AudioChannels::Main,
        },
        "AtSwapAudioChannelsWrite",
        CALL_INIT_RETRIES,
    )
    .await
    .ok();

    send_command_logged_retry(
        client,
        &AtChangeMicrophoneGainLevelWrite {
            channel: MicAudioChannels::Main,
            gain_level: 12,
        },
        "AtChangeMicrophoneGainLevelWrite",
        CALL_INIT_RETRIES,
    )
    .await
    .ok();

    send_command_logged_retry(
        client,
        &AtCloseOrOpenMicrophoneWrite {
            mode: MicrophoneMode::ReOpen,
        },
        "AtCloseOrOpenMicrophoneWrite",
        CALL_INIT_RETRIES,
    )
    .await
    .ok();

    send_command_logged_retry(
        client,
        &AtCloseOrOpenMicBiasWrite {
            mode: MicrophoneBias::On,
        },
        "AtCloseOrOpenMicBiasWrite",
        CALL_INIT_RETRIES,
    )
    .await
    .ok();
}

pub async fn dial_number<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
    number: &String<30>,
) -> Result<(), atat::Error> {
    send_command_logged(
        client,
        &AtDialNumber {
            number: number.clone(),
        },
        "AtDialNumber",
    )
    .await
    .map(|_| ())
}

pub async fn hangup<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
) -> Result<(), atat::Error> {
    send_command_logged(client, &AtHangup, "AtHangup")
        .await
        .map(|_| ())
}

pub async fn call_number<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
    number: &String<30>,
    duration_millis: u64,
) {
    dial_number(client, pico, number).await.ok();

    {
        info!("Sleeping {} ms", duration_millis);
        pico.sleep(duration_millis).await;
    }

    hangup(client, pico).await.ok();
}

pub async fn answer_incoming_call<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
) {
    send_command_logged(client, &AtAnswerIncomingCall, "AtAnswerIncomingCall")
        .await
        .ok();
}

pub async fn hangup_incoming_call<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
) {
    send_command_logged(client, &AtHangupIncomingCall, "AtHangupIncomingCall")
        .await
        .ok();
}

/// Queries `AT+CLCC` (with retries) to recover the caller phone number of an active incoming
/// ring when the unsolicited `+CLIP` line was lost to a UART framing error.
pub async fn get_incoming_caller_number<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    _pico: &mut U,
) -> Option<String<30>> {
    send_command_logged_retry(
        client,
        &AtListCurrentCallsExecute,
        "AtListCurrentCallsExecute",
        CALL_INIT_RETRIES,
    )
    .await
    .ok()
    .and_then(|resp| resp.incoming_caller)
}

#[cfg(test)]
mod tests {
    use crate::cmd_serialization_tests;

    use super::*;
    use atat::AtatCmd;

    cmd_serialization_tests! {
        test_at_swap_audio_channels_write: (
            AtSwapAudioChannelsWrite {
                n: AudioChannels::Main,
            },
            "AT+CHFA=1\r",
        ),
        test_at_dial_number: (
            AtDialNumber {
                number: String::try_from("+361234567").unwrap(),
            },
            "ATD+361234567,i;\r",
        ),
        test_at_hangup: (
            AtHangup,
            "AT+CHUP;\r",
        ),
        test_at_calling_line_identification_presentation_write: (
            AtCallingLineIdentificationPresentationWrite {
                n: ClipMode::EnableClipNotification,
            },
            "AT+CLIP=1\r",
        ),
        test_at_hangup_incoming_call: (
            AtHangupIncomingCall,
            "ATH\r",
        ),
        test_at_answer_incoming_call: (
            AtAnswerIncomingCall,
            "ATA\r",
        ),
        test_at_change_microphone_gain_level: (
            AtChangeMicrophoneGainLevelWrite {
                channel: MicAudioChannels::Main,
                gain_level: 12,
            },
            "AT+CMIC=1,12\r",
        ),
        test_at_close_or_open_microphone: (
            AtCloseOrOpenMicrophoneWrite {
                mode: MicrophoneMode::ReOpen,
            },
            "AT+CEXTERNTONE=0\r",
        ),
        test_at_close_or_open_microphone_bias: (
            AtCloseOrOpenMicBiasWrite {
                mode: MicrophoneBias::On,
            },
            "AT+CMICBIAS=1\r",
        ),
    }

    #[test]
    fn test_clip_response() {
        #[derive(Clone, Debug, Format, AtatCmd)]
        #[at_cmd("+CLIP", ClipUrc, timeout_ms = 15000)]
        struct AtUrcHack;

        let cmd = AtUrcHack;
        assert_eq!(
            ClipUrc {
                number: String::try_from("+36301234567").unwrap(),
                type_: 145,
                sub_addr: Some(String::new()),
                sa_type: Some(0),
                alpha_id: Some(String::new()),
                cli_validity: Some(ClipValidity::Valid),
            },
            cmd.parse(Ok(b"+CLIP: \"+36301234567\",145,\"\",0,\"\",0\r\n"))
                .unwrap()
        );

        assert_eq!(
            ClipUrc {
                number: String::new(),
                type_: 128,
                sub_addr: Some(String::new()),
                sa_type: Some(0),
                alpha_id: Some(String::new()),
                cli_validity: Some(ClipValidity::Withheld),
            },
            cmd.parse(Ok(b"+CLIP: \"\",128,\"\",0,\"\",1\r\n")).unwrap()
        );

        // Known non-standard variant seen in some logs: +CLIP: "+36301234567",1,0,"",0
    }

    #[tokio::test]
    async fn test_call_init() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok("".as_bytes()));
        client.results.push_back(Ok("".as_bytes()));
        client.results.push_back(Ok("".as_bytes()));
        client.results.push_back(Ok("".as_bytes()));
        client.results.push_back(Ok("".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;
        assert_eq!(5, client.sent_commands.len());
        assert_eq!("AT+CLIP=1\r", client.sent_commands.get(0).unwrap());
        assert_eq!("AT+CHFA=1\r", client.sent_commands.get(1).unwrap());
        assert_eq!("AT+CMIC=1,12\r", client.sent_commands.get(2).unwrap());
        assert_eq!("AT+CEXTERNTONE=0\r", client.sent_commands.get(3).unwrap());
        assert_eq!("AT+CMICBIAS=1\r", client.sent_commands.get(4).unwrap());
    }

    #[tokio::test]
    async fn test_call_init_retries_on_transient_timeout() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CLIP=1
        client.results.push_back(Err(atat::InternalError::Timeout)); // AT+CHFA=1 attempt 1
        client.results.push_back(Ok(b"")); // AT+CHFA=1 attempt 2
        client.results.push_back(Ok(b"")); // AT+CMIC=1,12
        client.results.push_back(Ok(b"")); // AT+CEXTERNTONE=0
        client.results.push_back(Ok(b"")); // AT+CMICBIAS=1

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;
        assert_eq!(6, client.sent_commands.len());
        assert_eq!("AT+CHFA=1\r", client.sent_commands[1]);
        assert_eq!("AT+CHFA=1\r", client.sent_commands[2]);
    }

    #[tokio::test]
    async fn test_call_number() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok("".as_bytes()));
        client.results.push_back(Ok("".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        call_number(
            &mut client,
            &mut pico,
            &String::try_from("+36301234567").unwrap(),
            100,
        )
        .await;
        assert_eq!(2, client.sent_commands.len());
        assert_eq!("ATD+36301234567,i;\r", client.sent_commands.get(0).unwrap());
        assert_eq!("AT+CHUP;\r", client.sent_commands.get(1).unwrap());

        assert_eq!(1, pico.sleep_calls.len());
        assert_eq!(100u64, *pico.sleep_calls.get(0).unwrap());
    }

    #[tokio::test]
    async fn test_answer_incoming_call() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok("".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        answer_incoming_call(&mut client, &mut pico).await;
        assert_eq!(1, client.sent_commands.len());
        assert_eq!("ATA\r", client.sent_commands.get(0).unwrap());
    }

    #[tokio::test]
    async fn test_hangup_incoming_call() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok("".as_bytes()));

        let mut pico = crate::at::tests::PicoMock::default();
        hangup_incoming_call(&mut client, &mut pico).await;
        assert_eq!(1, client.sent_commands.len());
        assert_eq!("ATH\r", client.sent_commands.get(0).unwrap());
    }

    cmd_serialization_tests! {
        test_at_list_current_calls_execute: (AtListCurrentCallsExecute, "AT+CLCC\r"),
    }

    #[test]
    fn test_parse_clcc_response() {
        let cmd = AtListCurrentCallsExecute;
        assert_eq!(cmd.parse(Ok(b"")).unwrap().incoming_caller, None);

        // Incoming MT call (dir=1, stat=4)
        assert_eq!(
            cmd.parse(Ok(b"+CLCC: 1,1,4,0,0,\"+36302663507\",145,\"\"\r\n"))
                .unwrap()
                .incoming_caller,
            Some(String::try_from("+36302663507").unwrap())
        );

        // Withheld incoming call (empty number / omitted fields)
        assert_eq!(
            cmd.parse(Ok(b"+CLCC: 1,1,4,0,0,\"\",128,\"\"\r\n"))
                .unwrap()
                .incoming_caller,
            Some(String::new())
        );
        assert_eq!(
            cmd.parse(Ok(b"+CLCC: 1,1,4,0,0\r\n"))
                .unwrap()
                .incoming_caller,
            Some(String::new())
        );

        // Outgoing dialing call (dir=0, stat=2) or active call (stat=0) must be ignored
        assert_eq!(
            cmd.parse(Ok(b"+CLCC: 1,0,2,0,0,\"+36302663507\",145,\"\"\r\n"))
                .unwrap()
                .incoming_caller,
            None
        );
        assert_eq!(
            cmd.parse(Ok(b"+CLCC: 1,1,0,0,0,\"+36302663507\",145,\"\"\r\n"))
                .unwrap()
                .incoming_caller,
            None
        );
    }

    #[tokio::test]
    async fn test_get_incoming_caller_number_retries_on_timeout() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Err(atat::InternalError::Timeout));
        client
            .results
            .push_back(Ok(b"+CLCC: 1,1,4,0,0,\"+36302663507\",145,\"\"\r\n"));
        let mut pico = crate::at::tests::PicoMock::default();

        let caller = get_incoming_caller_number(&mut client, &mut pico).await;
        assert_eq!(caller, Some(String::try_from("+36302663507").unwrap()));
        assert_eq!(client.sent_commands.len(), 2);
        assert_eq!(client.sent_commands[0], "AT+CLCC\r");
        assert_eq!(client.sent_commands[1], "AT+CLCC\r");
    }
}
