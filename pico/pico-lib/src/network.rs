use defmt::Format;
use defmt::info;

use atat::atat_derive::AtatCmd;
use atat::atat_derive::AtatEnum;
use atat::atat_derive::AtatResp;
use atat::heapless::String;

use crate::at::NoResponse;
use crate::utils::send_command_logged;

#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("AT", NoResponse, cmd_prefix = "", timeout_ms = 500)]
pub struct AtInit;

/// Short-timeout `AT` probe used to confirm UART responsiveness after waking SIM868 from
/// `AT+CSCLK=2` auto-sleep.
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("AT", NoResponse, cmd_prefix = "", timeout_ms = 250)]
pub struct AtWake;

// 2.2.7 ATE Set Command Echo Mode
//  ATE1 - Echo On
//  ATE0 - Echo Off
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("ATE0", NoResponse, cmd_prefix = "")]
pub struct AtSetCommandEchoOff;

// 7.2.2 AT+CGREG GPRS Network Registration
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CGREG?", NetworkRegistrationReadResponse)]
pub struct AtNetworkRegistrationRead;

// 3.2.32 AT+CREG Network Registration (CS voice/SMS)
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CREG?", NetworkRegistrationReadResponse)]
pub struct AtCsNetworkRegistrationRead;

#[derive(Debug, Format, Clone, PartialEq, AtatEnum)]
pub enum NetworkRegistrationStatus {
    NotRegistered = 0,
    Registered = 1,
    Searching = 2,
    Denied = 3,
    Unknown = 4,
    RegisteredRoaming = 5,
}

// +CGREG: <n>,<stat>[,[lac],[ci]]
#[derive(Debug, Format, Clone, AtatResp, PartialEq)]
pub struct NetworkRegistrationReadResponse {
    #[at_arg(position = 0)]
    pub n: u8,
    #[at_arg(position = 1)]
    pub stat: NetworkRegistrationStatus,
    #[at_arg(position = 2)]
    pub lac: Option<String<4>>,
    pub ci: Option<String<4>>,
}

// 3.2.28 AT+CPIN Enter Pin
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CPIN?", EnterPinReadResponse, timeout_ms = 5000)]
pub struct AtEnterPinRead;

// +CPIN: <code>
//        READY, SIM PIN, SIM PUK, PH_SIM PIN, PH_SIM PUK, SIM PIN2, SIM PUK2
// +CPIN: NOT READY
// +CPIN: NOT INSERTED
#[derive(Debug, Format, Clone, AtatResp, PartialEq)]
pub struct EnterPinReadResponse {
    #[at_arg(position = 0)]
    pub code: String<16>,
}

// 3.2.53 AT+CSQ Signal Quality Report
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CSQ", SignalQualityReportResponse)]
pub struct AtSignalQualityReportExecute;

#[derive(Debug, Format, Clone, AtatResp, PartialEq)]
pub struct SignalQualityReportResponse {
    #[at_arg(position = 0)]
    pub rssi: u8, // 0: -115 dBm or less, 1: -111 dBm, 2..30: -110...-54 dBm, 31: -52 dBm or greater, 99: not known
    #[at_arg(position = 1)]
    pub ber: u8,
}

// 3.2.22 AT+COPS Operator Selection
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+COPS?", OperatorSelectionReadResponse)]
pub struct AtOperatorSelectionRead;

// +COPS: <mode>[,<format>,<oper>]
#[derive(Debug, Format, Clone, AtatResp, PartialEq)]
pub struct OperatorSelectionReadResponse {
    #[at_arg(position = 0)]
    pub mode: OperatorMode,
    #[at_arg(position = 1)]
    pub format: Option<u8>,
    #[at_arg(position = 2)]
    pub oper: Option<String<64>>,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum OperatorMode {
    #[default]
    Automatic = 0,
    Manual = 1,
}

// 3.2.42 AT+CFUN Set Phone Functionality
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CFUN?", PhoneFunctionalityReadResponse, timeout_ms = 10000)]
pub struct AtSetPhoneFunctionalityRead;

// 3.2.42 AT+CFUN=<fun>[,<rst>] Set Phone Functionality
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CFUN", NoResponse, timeout_ms = 10000)]
pub struct AtSetPhoneFunctionalityWrite {
    pub fun: Functionality,
    pub rst: Option<PhoneReset>,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum PhoneReset {
    #[default]
    DoNotReset = 0,
    Reset = 1,
}

// 6.2.2 AT+CPOWD=<n> Power off
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CPOWD", NoResponse, timeout_ms = 10000)]
pub struct AtPowerOffWrite {
    pub n: PowerOffMode,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum PowerOffMode {
    Urgent = 0,
    #[default]
    Normal = 1,
}

// 2.2.41 AT+IPR=<rate> Set TE-TA Fixed Local Rate
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+IPR", NoResponse)]
pub struct AtSetFixedBaudRateWrite {
    pub rate: u32,
}

// +CFUN: <fun>
#[derive(Debug, Format, Clone, AtatResp, PartialEq)]
pub struct PhoneFunctionalityReadResponse {
    #[at_arg(position = 0)]
    pub fun: Functionality,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum Functionality {
    #[default]
    Minimum = 0,
    Full = 1,
    DisableTxRx = 4,
}

// 6.2.20 AT+CSCLK Configure Slow Clock
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CSCLK?", SlowClockResponse)]
pub struct AtConfigureSlowClockRead;

// AT+CSCLK=<mode>
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CSCLK", NoResponse)]
pub struct AtConfigureSlowClockWrite {
    pub mode: SlowClockMode,
}

// +CSCLK: <mode>
#[derive(Debug, Format, Clone, AtatResp, PartialEq)]
pub struct SlowClockResponse {
    #[at_arg(position = 0)]
    pub mode: SlowClockMode,
}

#[derive(Debug, Format, Clone, PartialEq, AtatEnum, Default)]
pub enum SlowClockMode {
    #[default]
    DisableSlowClock = 0,
    EnableSlowClockByDTR = 1, // GP17 pin
    // Two caveats:
    //   1. you should input some characters (at least one) to wake the module
    //   2. 100ms or more is needed between the waking characters and following AT commands
    EnableSlowClockAuto = 2,
}

// 6.2.12 AT+CLTS Get Local Timestamp (NITZ network clock sync)
// AT+CLTS? -> +CLTS: <mode>
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CLTS?", LocalTimestampResponse)]
pub struct AtLocalTimestampRead;

#[derive(Debug, Format, Clone, AtatResp, PartialEq, Default)]
pub struct LocalTimestampResponse {
    #[at_arg(position = 0)]
    pub mode: u8,
}

// AT+CLTS=<mode>
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CLTS", NoResponse)]
pub struct AtLocalTimestampWrite {
    pub mode: u8,
}

// 2.2.35 AT&W Store Active Profile (persists AT+CLTS=1 in SIM868 NVRAM)
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("AT&W", NoResponse, cmd_prefix = "")]
pub struct AtStoreProfileExecute;

// 3.2.43 AT+CCLK Clock
// AT+CCLK? -> +CCLK: "<yy/MM/dd,hh:mm:ss±zz>"
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CCLK?", ClockResponse)]
pub struct AtClockRead;

#[derive(Debug, Format, Clone, AtatResp, PartialEq, Default)]
pub struct ClockResponse {
    #[at_arg(position = 0)]
    pub time: String<32>,
}

// AT+CCLK="<yy/MM/dd,hh:mm:ss±zz>"
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CCLK", NoResponse)]
pub struct AtClockWrite {
    pub time: String<20>,
}

/// Reads the SIM868 internal clock (`AT+CCLK?`, populated by NITZ when `AT+CLTS=1` or by an
/// earlier `set_modem_clock_utc` call) and returns UTC Unix milliseconds if validly synced.
pub async fn get_network_unix_timestamp_millis<
    T: atat::asynch::AtatClient,
    U: crate::at::PicoHW,
>(
    client: &mut T,
    _pico: &mut U,
) -> Option<i64> {
    let resp = send_command_logged(client, &AtClockRead, "AtClockRead")
        .await
        .ok()?;
    let ms = crate::utils::parse_gsm_timestamp_millis(resp.time.as_str())?;
    if crate::utils::is_valid_unix_millis(ms) {
        Some(ms)
    } else {
        None
    }
}

/// Writes a valid UTC timestamp into the SIM868's battery-backed RTC (`AT+CCLK`) so it survives
/// warm Pico reboots even if the carrier does not broadcast NITZ.
pub async fn set_modem_clock_utc<T: atat::asynch::AtatClient>(client: &mut T, unix_millis: i64) {
    if !crate::utils::is_valid_unix_millis(unix_millis) {
        return;
    }
    if let Some(time) = crate::utils::format_gsm_utc_timestamp(unix_millis) {
        send_command_logged(client, &AtClockWrite { time }, "AtClockWrite")
            .await
            .ok();
    }
}

#[cfg(test)]
extern crate std;

/// Fixed SIM868 UART baud rate (38400 baud = exact 0.000% divisor error on 12 MHz XOSC,
/// 3x wider bit period and 8.33 ms PL011 32-byte RX FIFO headroom vs 115200 baud).
pub const FIXED_BAUD_RATE: u32 = 38_400;
const AT_SYNC_ATTEMPTS: u8 = 3;
const SIM_READY_ATTEMPTS: u8 = 10;
const NETWORK_REG_ATTEMPTS: u8 = 30;

async fn sync_at<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
) -> bool {
    for _ in 0..AT_SYNC_ATTEMPTS {
        if send_command_logged(client, &AtInit, "AtInit").await.is_ok() {
            return true;
        }
        pico.sleep(200).await;
    }
    false
}

async fn soft_reset_module<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
) {
    if send_command_logged(
        client,
        &AtSetPhoneFunctionalityWrite {
            fun: Functionality::Full,
            rst: Some(PhoneReset::Reset),
        },
        "AtSetPhoneFunctionalityWrite RESET",
    )
    .await
    .is_ok()
    {
        pico.sleep(3500).await;
        return;
    }

    if send_command_logged(
        client,
        &AtPowerOffWrite {
            n: PowerOffMode::Normal,
        },
        "AtPowerOffWrite",
    )
    .await
    .is_ok()
    {
        pico.sleep(3000).await;
    } else {
        pico.power_off().await;
    }
    pico.power_on().await;
}

/// Enables SIM868 automatic slow-clock sleep (`AT+CSCLK=2`, requires a fixed baud rate set via
/// `AT+IPR`). The modem automatically drops from ~14 mA GSM idle to ~1 mA sleep after 5 s of
/// UART inactivity while still waking on incoming calls, SMS, and UART TX bytes.
///
/// Called at the end of `Service::init` (after `call::init`, `sms::init`, and `powercall`) so
/// entering `AT+CSCLK=2` cannot swallow immediately-following setup commands such as `AT+CLIP=1`.
pub async fn enable_auto_sleep<T: atat::asynch::AtatClient>(client: &mut T) {
    let need_csclk = match send_command_logged(
        client,
        &AtConfigureSlowClockRead,
        "AtConfigureSlowClockRead",
    )
    .await
    {
        Ok(v) => {
            info!("  {:?}", v);
            v.mode != SlowClockMode::EnableSlowClockAuto
        }
        Err(_) => true,
    };
    if need_csclk {
        send_command_logged(
            client,
            &AtConfigureSlowClockWrite {
                mode: SlowClockMode::EnableSlowClockAuto,
            },
            "AtConfigureSlowClockWrite AUTO",
        )
        .await
        .ok();
    }
}

pub async fn init<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(client: &mut T, pico: &mut U) {
    loop {
        // 1. Probe AT first (handles autobauding and avoids toggling an already-on module).
        // Because PWRKEY is a toggle without a STATUS feedback GPIO, only toggle once per
        // iteration and re-probe: if the module was OFF, one pulse turns it ON; if it was
        // ON-but-unresponsive, pulse 1 powers it OFF and the next iteration turns it ON
        // (never back-to-back power_off + power_on, which flips an OFF module OFF -> ON -> OFF).
        if !sync_at(client, pico).await {
            info!("SIM868 not responding, toggling power");
            pico.power_on().await;
            continue;
        }

        // 2. Disable echo, lock fixed baud rate (enables RDY on future boots), ensure full RF.
        send_command_logged(client, &AtSetCommandEchoOff, "AtSetCommandEchoOff")
            .await
            .ok();
        send_command_logged(
            client,
            &AtSetFixedBaudRateWrite {
                rate: FIXED_BAUD_RATE,
            },
            "AtSetFixedBaudRateWrite",
        )
        .await
        .ok();

        match send_command_logged(
            client,
            &AtSetPhoneFunctionalityRead,
            "AtSetPhoneFunctionalityRead",
        )
        .await
        {
            Ok(v) => {
                info!("  {:?}", v);
                if v.fun != Functionality::Full
                    && send_command_logged(
                        client,
                        &AtSetPhoneFunctionalityWrite {
                            fun: Functionality::Full,
                            rst: None,
                        },
                        "AtSetPhoneFunctionalityWrite FULL",
                    )
                    .await
                    .is_err()
                {
                    soft_reset_module(client, pico).await;
                    continue;
                }
            }
            Err(_) => {
                soft_reset_module(client, pico).await;
                continue;
            }
        }

        // Enable NITZ network time sync (AT+CLTS=1) and persist to SIM868 NVRAM once so
        // future cold boots automatically sync the modem RTC upon network registration.
        // Note: AT+CSCLK=2 is intentionally configured *after* this block so AT&W does not
        // persist slow-clock sleep into NVRAM.
        if let Ok(v) =
            send_command_logged(client, &AtLocalTimestampRead, "AtLocalTimestampRead").await
            && v.mode == 0
            && send_command_logged(
                client,
                &AtLocalTimestampWrite { mode: 1 },
                "AtLocalTimestampWrite ON",
            )
            .await
            .is_ok()
        {
            send_command_logged(client, &AtStoreProfileExecute, "AtStoreProfileExecute")
                .await
                .ok();
        }

        // 3. Wait for SIM readiness before polling network registration.
        let mut sim_ready = false;
        for _ in 0..SIM_READY_ATTEMPTS {
            match send_command_logged(client, &AtEnterPinRead, "AtEnterPinRead").await {
                Ok(v) => {
                    info!("  {:?}", v);
                    if v.code == "READY" {
                        sim_ready = true;
                        break;
                    }
                    if v.code == "SIM PIN" || v.code == "SIM PUK" {
                        pico.set_led_high();
                        info!("  !!!DISABLE PIN ON SIM CARD!!!");
                        pico.sleep(60 * 1000).await;
                    } else {
                        pico.sleep(1000).await;
                    }
                }
                Err(_) => {
                    pico.sleep(1000).await;
                }
            }
        }
        if !sim_ready {
            info!("SIM not ready, resetting module!");
            soft_reset_module(client, pico).await;
            continue;
        }

        // 4. Wait for circuit-switched (voice/SMS) network registration.
        let mut registered = false;
        for _ in 0..NETWORK_REG_ATTEMPTS {
            if let Ok(v) = send_command_logged(
                client,
                &AtCsNetworkRegistrationRead,
                "AtCsNetworkRegistrationRead",
            )
            .await
            {
                info!("  {:?}", v);
                if v.stat == NetworkRegistrationStatus::Registered
                    || v.stat == NetworkRegistrationStatus::RegisteredRoaming
                {
                    registered = true;
                    break;
                }
            }
            pico.sleep(2000).await;
        }
        if !registered {
            info!("Could not register, resetting module!");
            soft_reset_module(client, pico).await;
            continue;
        }

        if let Ok(v) = send_command_logged(
            client,
            &AtSignalQualityReportExecute,
            "AtSignalQualityReportExecute",
        )
        .await
        {
            info!("  {:?}", v);
        }

        if let Ok(v) =
            send_command_logged(client, &AtOperatorSelectionRead, "AtOperatorSelectionRead").await
        {
            info!("  {:?}", v);
        }

        return;
    }
}

#[cfg(test)]
mod tests {
    use crate::cmd_serialization_tests;

    use super::*;
    use atat::AtatCmd;

    cmd_serialization_tests! {
        test_at_init: (
            AtInit,
            "AT\r",
        ),
        test_at_wake: (
            AtWake,
            "AT\r",
        ),
        test_set_command_echo_off: (
            AtSetCommandEchoOff,
            "ATE0\r",
        ),
        test_network_registration: (
            AtNetworkRegistrationRead,
            "AT+CGREG?\r",
        ),
        test_cs_network_registration: (
            AtCsNetworkRegistrationRead,
            "AT+CREG?\r",
        ),
        test_enter_pin: (
            AtEnterPinRead,
            "AT+CPIN?\r",
        ),
        test_signal_quality_report_execute: (
            AtSignalQualityReportExecute,
            "AT+CSQ\r",
        ),
        test_operator_selection_read: (
            AtOperatorSelectionRead,
            "AT+COPS?\r",
        ),
        test_set_phone_functionality_read: (
            AtSetPhoneFunctionalityRead,
            "AT+CFUN?\r",
        ),
        test_set_phone_functionality_write_full: (
            AtSetPhoneFunctionalityWrite {
                fun: Functionality::Full,
                rst: None,
            },
            "AT+CFUN=1\r",
        ),
        test_set_phone_functionality_write_reset: (
            AtSetPhoneFunctionalityWrite {
                fun: Functionality::Full,
                rst: Some(PhoneReset::Reset),
            },
            "AT+CFUN=1,1\r",
        ),
        test_power_off_write: (
            AtPowerOffWrite {
                n: PowerOffMode::Normal,
            },
            "AT+CPOWD=1\r",
        ),
        test_set_fixed_baud_rate_write: (
            AtSetFixedBaudRateWrite { rate: 38_400 },
            "AT+IPR=38400\r",
        ),
        test_configure_slow_clock_read: (
            AtConfigureSlowClockRead,
            "AT+CSCLK?\r",
        ),
        test_configure_slow_clock_write_disable: (
            AtConfigureSlowClockWrite {
                mode: SlowClockMode::DisableSlowClock,
            },
            "AT+CSCLK=0\r",
        ),
        test_configure_slow_clock_write_auto: (
            AtConfigureSlowClockWrite {
                mode: SlowClockMode::EnableSlowClockAuto,
            },
            "AT+CSCLK=2\r",
        ),
        test_local_timestamp_read: (
            AtLocalTimestampRead,
            "AT+CLTS?\r",
        ),
        test_local_timestamp_write: (
            AtLocalTimestampWrite { mode: 1 },
            "AT+CLTS=1\r",
        ),
        test_store_profile_execute: (
            AtStoreProfileExecute,
            "AT&W\r",
        ),
        test_clock_read: (
            AtClockRead,
            "AT+CCLK?\r",
        ),
        test_clock_write: (
            AtClockWrite {
                time: String::<20>::try_from("26/01/10,16:25:32+00").unwrap(),
            },
            "AT+CCLK=\"26/01/10,16:25:32+00\"\r",
        ),
    }

    #[test]
    fn test_network_registration_responses() {
        let cmd = AtNetworkRegistrationRead;

        assert_eq!(
            NetworkRegistrationReadResponse {
                n: 0,
                stat: NetworkRegistrationStatus::Searching,
                lac: None,
                ci: None,
            },
            cmd.parse(Ok(b"+CGREG: 0,2\r\n")).unwrap()
        );

        assert_eq!(
            NetworkRegistrationReadResponse {
                n: 0,
                stat: NetworkRegistrationStatus::Registered,
                lac: None,
                ci: None,
            },
            cmd.parse(Ok(b"+CGREG: 0,1\r\n")).unwrap()
        );

        assert_eq!(
            NetworkRegistrationReadResponse {
                n: 0,
                stat: NetworkRegistrationStatus::Denied,
                lac: None,
                ci: None,
            },
            cmd.parse(Ok(b"+CGREG: 0,3\r\n")).unwrap()
        );

        assert_eq!(
            NetworkRegistrationReadResponse {
                n: 0,
                stat: NetworkRegistrationStatus::Unknown,
                lac: None,
                ci: None,
            },
            cmd.parse(Ok(b"+CGREG: 0,4\r\n")).unwrap()
        );

        assert_eq!(
            NetworkRegistrationReadResponse {
                n: 2,
                stat: NetworkRegistrationStatus::RegisteredRoaming,
                lac: Some(String::try_from("00").unwrap()),
                ci: Some(String::try_from("FF").unwrap()),
            },
            cmd.parse(Ok(b"+CGREG: 2,5,\"00\",\"FF\"\r\n")).unwrap()
        );
    }

    #[test]
    fn test_enter_pin_responses() {
        let cmd = AtEnterPinRead;

        assert_eq!(
            EnterPinReadResponse {
                code: String::try_from("READY").unwrap()
            },
            cmd.parse(Ok(b"+CPIN: READY\r\n")).unwrap()
        );
        assert_eq!(
            EnterPinReadResponse {
                code: String::try_from("NOT READY").unwrap()
            },
            cmd.parse(Ok(b"+CPIN: NOT READY\r\n")).unwrap()
        );
    }

    #[test]
    fn test_signal_quality_report_execute_responses() {
        let cmd = AtSignalQualityReportExecute;
        assert_eq!(
            SignalQualityReportResponse { rssi: 19, ber: 0 },
            cmd.parse(Ok(b"+CSQ: 19,0\r\n")).unwrap()
        );
    }

    #[test]
    fn test_operator_selection_read_responses() {
        let cmd = AtOperatorSelectionRead;
        assert_eq!(
            OperatorSelectionReadResponse {
                mode: OperatorMode::Automatic,
                format: Some(0),
                oper: Some(String::try_from("PANNON GSM").unwrap())
            },
            cmd.parse(Ok(b"+CSQ: 0,0,\"PANNON GSM\"\r\n")).unwrap()
        );
    }

    #[test]
    fn test_set_phone_functionality_read_responses() {
        let cmd = AtSetPhoneFunctionalityRead;
        assert_eq!(
            PhoneFunctionalityReadResponse {
                fun: Functionality::Minimum,
            },
            cmd.parse(Ok(b"+CFUN: 0\r\n")).unwrap()
        );
        assert_eq!(
            PhoneFunctionalityReadResponse {
                fun: Functionality::Full,
            },
            cmd.parse(Ok(b"+CFUN: 1\r\n")).unwrap()
        );
        assert_eq!(
            PhoneFunctionalityReadResponse {
                fun: Functionality::DisableTxRx,
            },
            cmd.parse(Ok(b"+CFUN: 4\r\n")).unwrap()
        );
    }

    #[test]
    fn test_configure_slow_clock_read_responses() {
        let cmd = AtConfigureSlowClockRead;
        assert_eq!(
            SlowClockResponse {
                mode: SlowClockMode::DisableSlowClock,
            },
            cmd.parse(Ok(b"+CSCLK: 0\r\n")).unwrap()
        );
        assert_eq!(
            SlowClockResponse {
                mode: SlowClockMode::EnableSlowClockByDTR,
            },
            cmd.parse(Ok(b"+CSCLK: 1\r\n")).unwrap()
        );
        assert_eq!(
            SlowClockResponse {
                mode: SlowClockMode::EnableSlowClockAuto,
            },
            cmd.parse(Ok(b"+CSCLK: 2\r\n")).unwrap()
        );
    }

    #[tokio::test]
    async fn test_init_network_powers_on_when_unresponsive() {
        let mut client = crate::at::tests::ClientMock::default();
        // Initial AT probes fail -> triggers power_on().
        for _ in 0..AT_SYNC_ATTEMPTS {
            client.results.push_back(Err(atat::InternalError::Error));
        }
        client.results.push_back(Ok(b"")); // AT succeeds after power_on
        client.results.push_back(Ok(b"")); // ATE0
        client.results.push_back(Ok(b"")); // AT+IPR=38400
        client.results.push_back(Ok(b"0")); // AT+CFUN? minimum
        client.results.push_back(Ok(b"")); // AT+CFUN=1
        client.results.push_back(Ok(b"0")); // AT+CLTS? -> disabled, so enable + save
        client.results.push_back(Ok(b"")); // AT+CLTS=1
        client.results.push_back(Ok(b"")); // AT&W
        client.results.push_back(Ok(b"READY")); // AT+CPIN?
        client.results.push_back(Ok(b"0,2")); // AT+CREG? Searching
        client.results.push_back(Ok(b"0,1")); // AT+CREG? Registered
        client.results.push_back(Ok(b"19,0")); // AT+CSQ
        client.results.push_back(Ok(b"0,0,\"PANNON GSM\"")); // AT+COPS?

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;

        assert_eq!(1, pico.power_on_calls);
        assert_eq!(0, pico.power_off_calls);
        assert_eq!(0, pico.set_led_high_calls);
        assert_eq!(0, pico.set_led_low_calls);
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<std::vec::Vec<_>>(),
            std::vec![
                "AT\r",
                "AT\r",
                "AT\r",
                "AT\r",
                "ATE0\r",
                "AT+IPR=38400\r",
                "AT+CFUN?\r",
                "AT+CFUN=1\r",
                "AT+CLTS?\r",
                "AT+CLTS=1\r",
                "AT&W\r",
                "AT+CPIN?\r",
                "AT+CREG?\r",
                "AT+CREG?\r",
                "AT+CSQ\r",
                "AT+COPS?\r",
            ]
        );
    }

    #[tokio::test]
    async fn test_enable_auto_sleep() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"0")); // AT+CSCLK? -> disabled
        client.results.push_back(Ok(b"")); // AT+CSCLK=2
        enable_auto_sleep(&mut client).await;
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<std::vec::Vec<_>>(),
            std::vec!["AT+CSCLK?\r", "AT+CSCLK=2\r"]
        );

        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"2")); // AT+CSCLK? -> already auto
        enable_auto_sleep(&mut client).await;
        assert_eq!(
            client
                .sent_commands
                .iter()
                .map(|s| s.as_str())
                .collect::<std::vec::Vec<_>>(),
            std::vec!["AT+CSCLK?\r"]
        );
    }

    #[tokio::test]
    async fn test_init_network_recovers_wedged_modem_with_single_toggles() {
        let mut client = crate::at::tests::ClientMock::default();
        // Pass 1: wedged already-on modem fails AT sync -> 1st power_on() toggles it OFF.
        for _ in 0..AT_SYNC_ATTEMPTS {
            client.results.push_back(Err(atat::InternalError::Timeout));
        }
        // Pass 2: now-OFF modem fails AT sync -> 2nd power_on() toggles it ON.
        for _ in 0..AT_SYNC_ATTEMPTS {
            client.results.push_back(Err(atat::InternalError::Timeout));
        }
        // Pass 3: freshly booted modem responds immediately without ever calling power_off().
        client.results.push_back(Ok(b"")); // AT
        client.results.push_back(Ok(b"")); // ATE0
        client.results.push_back(Ok(b"")); // AT+IPR=38400
        client.results.push_back(Ok(b"1")); // AT+CFUN? full
        client.results.push_back(Ok(b"1")); // AT+CLTS? enabled
        client.results.push_back(Ok(b"READY")); // AT+CPIN?
        client.results.push_back(Ok(b"0,1")); // AT+CREG? Registered
        client.results.push_back(Ok(b"19,0")); // AT+CSQ
        client.results.push_back(Ok(b"0,0,\"PANNON GSM\"")); // AT+COPS?

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;

        assert_eq!(2, pico.power_on_calls);
        assert_eq!(0, pico.power_off_calls);
    }

    #[tokio::test]
    async fn test_init_network_soft_resets_when_cfun_restore_fails() {
        let mut client = crate::at::tests::ClientMock::default();
        client.results.push_back(Ok(b"")); // AT
        client.results.push_back(Ok(b"")); // ATE0
        client.results.push_back(Ok(b"")); // AT+IPR=38400
        client.results.push_back(Ok(b"0")); // AT+CFUN? minimum
        client.results.push_back(Err(atat::InternalError::Error)); // AT+CFUN=1 fails
        client.results.push_back(Ok(b"")); // AT+CFUN=1,1 succeeds

        // Second pass succeeds cleanly without PWRKEY toggles.
        client.results.push_back(Ok(b"")); // AT
        client.results.push_back(Ok(b"")); // ATE0
        client.results.push_back(Ok(b"")); // AT+IPR=38400
        client.results.push_back(Ok(b"1")); // AT+CFUN? full
        client.results.push_back(Ok(b"1")); // AT+CLTS? already enabled
        client.results.push_back(Ok(b"READY")); // AT+CPIN?
        client.results.push_back(Ok(b"0,5")); // AT+CREG? RegisteredRoaming
        client.results.push_back(Ok(b"25,0")); // AT+CSQ
        client.results.push_back(Ok(b"0,0,\"PANNON GSM\"")); // AT+COPS?

        let mut pico = crate::at::tests::PicoMock::default();
        init(&mut client, &mut pico).await;

        assert_eq!(0, pico.power_on_calls);
        assert_eq!(0, pico.power_off_calls);
        assert!(client.sent_commands.iter().any(|c| c == "AT+CFUN=1,1\r"));
        assert!(!client.sent_commands.iter().any(|c| c == "AT+CLTS=1\r"));
    }

    #[tokio::test]
    async fn test_get_and_set_network_clock() {
        let mut client = crate::at::tests::ClientMock::default();
        client
            .results
            .push_back(Ok(b"+CCLK: \"26/01/10,17:25:32+04\"\r\n"));
        client
            .results
            .push_back(Ok(b"+CCLK: \"04/01/01,00:00:10+00\"\r\n"));
        client.results.push_back(Ok(b"")); // AT+CCLK write
        let mut pico = crate::at::tests::PicoMock::default();

        assert_eq!(
            get_network_unix_timestamp_millis(&mut client, &mut pico).await,
            Some(1_768_062_332_000)
        );
        assert_eq!(
            get_network_unix_timestamp_millis(&mut client, &mut pico).await,
            None
        );

        set_modem_clock_utc(&mut client, 1_768_062_332_000).await;
        assert_eq!(
            client.sent_commands.back().unwrap(),
            "AT+CCLK=\"26/01/10,16:25:32+00\"\r"
        );
    }
}
