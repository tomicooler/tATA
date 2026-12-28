use atat::atat_derive::AtatResp;
use atat::atat_derive::AtatUrc;
use atat::heapless_bytes::Bytes;

use crate::call::ClipUrc;
use crate::sms::NewMessageIndicationUrc;

// 18.1 CME ERROR
// +CME ERROR: <err>
// 18.2 CMS ERROR
// +CMS ERROR: <err>
// These are handled by the atat library

// DEACT
#[derive(Debug, Clone, AtatResp, PartialEq, Default)]
pub struct DeactResponse {
    pub deact: Bytes<5>,
}

// 18.3 Summary of Unsolicited Result Codes
// All URCs must be defined (https://github.com/FactbirdHQ/atat/issues/149#issuecomment-1538193692)
// NOTE: Do NOT register `+CPIN` here — `atat`'s `AtDigester` matches URCs before command
// responses, so a `+CPIN` URC steals the `+CPIN: READY` line from `AT+CPIN?` replies and
// leaves an empty `OK` payload (causing `Error::Parse`).
#[derive(Clone, AtatUrc)]
pub enum Urc {
    #[at_urc("RING")]
    Ring,
    #[at_urc("NO CARRIER")]
    NoCarrier,
    #[at_urc("BUSY")]
    Busy,
    #[at_urc("NO ANSWER")]
    NoAnswer,
    #[at_urc("NO DIALTONE")]
    NoDialtone,
    #[at_urc("NORMAL POWER DOWN")]
    NormalPowerDown,
    #[at_urc("UNDER-VOLTAGE POWER DOWN")]
    UnderVoltagePowerDown,
    #[at_urc("UNDER-VOLTAGE WARNING")]
    UnderVoltageWarning,
    #[at_urc("OVER-VOLTAGE POWER DOWN")]
    OverVoltagePowerDown,
    #[at_urc("OVER-VOLTAGE WARNING")]
    OverVoltageWarning,
    #[at_urc("CHARGE-ONLY MODE")]
    ChargeOnlyMode,
    #[at_urc("RDY")]
    Ready,
    #[at_urc("Call Ready")]
    CallReady,
    #[at_urc("SMS Ready")]
    SMSReady,
    #[at_urc("1 CONNECT OK")]
    ConnectOK1,
    #[at_urc("CONNECT OK")]
    ConnectOK,
    #[at_urc("+SAPBR 1")] // 1 is the connection id +SAPBR <cid>: DEACT
    SetBearer(DeactResponse),
    #[at_urc("+PDP")]
    GprsDisconnected(DeactResponse),
    #[at_urc("+CLIP")]
    ClipUrc(ClipUrc),
    #[at_urc("+CMTI")]
    NewMessageIndicationUrc(NewMessageIndicationUrc),
    // 6.2.12 AT+CLTS=1 NITZ network time / identity URCs
    #[at_urc("*PSNWID")]
    Psnwid,
    #[at_urc("*PSUTTZ")]
    Psuttz,
    #[at_urc("+CTZV")]
    Ctzv,
    #[at_urc("DST")]
    Dst,
    #[at_urc("+CIEV")]
    Ciev,
}

#[cfg(test)]
mod tests {
    use super::*;
    use atat::Parser;
    use atat::digest::ParseError;

    #[test]
    fn test_cpin_response_is_not_matched_as_urc() {
        assert_eq!(
            <Urc as Parser>::parse(b"\r\n+CPIN: READY\r\n\r\nOK\r\n"),
            Err(ParseError::NoMatch)
        );
        assert!(<Urc as Parser>::parse(b"\r\nCall Ready\r\n").is_ok());
        assert!(<Urc as Parser>::parse(b"\r\n+CMTI: \"SM\",1\r\n").is_ok());
    }

    #[test]
    fn test_clip_withheld_urc_parses() {
        assert!(<Urc as Parser>::parse(b"\r\n+CLIP: \"\",128,\"\",0,\"\",1\r\n").is_ok());
        assert!(
            <Urc as Parser>::parse(b"\r\n+CLIP: \"+36301234567\",145,\"\",0,\"\",0\r\n").is_ok()
        );
    }

    #[test]
    fn test_nitz_clts_urcs_parse() {
        use atat::AtatUrc;

        for raw in [
            b"\r\n*PSNWID: \"216\",\"30\",\"Telekom HU\",0,\"Telekom\",0\r\n".as_slice(),
            b"\r\n*PSUTTZ: 2026,12,26,12,0,0,\"+04\",0\r\n".as_slice(),
            b"\r\n+CTZV: \"+04\"\r\n".as_slice(),
            b"\r\nDST: 0\r\n".as_slice(),
            b"\r\n+CIEV: 10,\"21625\",\"TELEKOM HU\",\"THU\", 0, 0\r\n".as_slice(),
        ] {
            let (slice, _) = <Urc as Parser>::parse(raw).unwrap();
            assert!(<Urc as AtatUrc>::parse(slice).is_some());
        }
    }
}
