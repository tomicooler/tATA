use atat::atat_derive::AtatResp;
use atat::atat_derive::AtatUrc;
use atat::digest::{DigestResult, Digester};
use atat::heapless_bytes::Bytes;
use atat::{AtatUrc, DefaultDigester};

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

fn find_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(2).position(|w| w == b"\r\n")
}

/// Wraps `atat::DefaultDigester<Urc>` to survive transient SIM868 UART RX glitches:
/// 1. Recovers bare URC lines at the start of the buffer whose leading `\r\n` was consumed
///    by a preceding corrupted line (safe because `ATE0` echo-off is active).
/// 2. Immediately discards truncated `\r\n+CMTI:` fragments containing non-ASCII/NUL bytes
///    (e.g. `b"\r\n+CMTI: \"SM\xff"` without `\r\n`) so they cannot hang in the ingress buffer
///    and steal the next message's leading `\r\n`.
/// 3. Invokes `on_corrupt_urc` whenever a corrupt `+CMTI` fragment is dropped or a matched
///    URC fails `Urc::parse`, allowing the caller to trigger an `AT+CMGL` unread-SMS sweep.
pub struct ResilientDigester<F: FnMut() = fn()> {
    inner: DefaultDigester<Urc>,
    on_corrupt_urc: F,
}

impl<F: FnMut()> ResilientDigester<F> {
    pub fn new(on_corrupt_urc: F) -> Self {
        Self {
            inner: DefaultDigester::default(),
            on_corrupt_urc,
        }
    }
}

impl<F: FnMut()> Digester for ResilientDigester<F> {
    fn digest<'a>(&mut self, input: &'a [u8]) -> (DigestResult<'a>, usize) {
        let trimmed_start = input
            .iter()
            .position(|&b| b != b' ' && b != b'\t')
            .unwrap_or(input.len());
        let buf = &input[trimmed_start..];

        // 1. Recover bare URC lines whose leading `\r\n` was stolen by a preceding glitch.
        if !buf.is_empty() && buf[0] != b'\r' && buf[0] != b'\n' {
            if let Some(crlf_pos) = find_crlf(buf) {
                let line = &buf[..crlf_pos];
                if <Urc as AtatUrc>::parse(line).is_some() {
                    return (DigestResult::Urc(line), trimmed_start + crlf_pos + 2);
                }
            } else if buf.starts_with(b"+CMTI:") && buf.iter().any(|&b| b == 0 || b >= 0x80) {
                (self.on_corrupt_urc)();
                return (DigestResult::None, input.len());
            }
        }

        // 2. Discard truncated `\r\n+CMTI:` lines containing non-ASCII/NUL corruption so they
        // cannot stay Incomplete and steal the leading `\r\n` of the next URC/response.
        if let Some(after_le) = buf
            .strip_prefix(b"\r\n")
            .or_else(|| buf.strip_prefix(b"\n"))
            && after_le.starts_with(b"+CMTI:")
            && find_crlf(after_le).is_none()
            && after_le.iter().any(|&b| b == 0 || b >= 0x80)
        {
            (self.on_corrupt_urc)();
            return (DigestResult::None, input.len());
        }

        // 3. Normal AT framing / response / URC parsing.
        let (result, swallowed) = self.inner.digest(input);
        if let DigestResult::Urc(urc_line) = result
            && <Urc as AtatUrc>::parse(urc_line).is_none()
        {
            (self.on_corrupt_urc)();
        }
        (result, swallowed)
    }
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

    #[test]
    fn test_resilient_digester_recovers_bare_cmti_after_corrupt_urc() {
        let corrupt_count = core::cell::Cell::new(0usize);
        let mut digester = ResilientDigester::new(|| corrupt_count.set(corrupt_count.get() + 1));

        // Exact byte sequence observed in nosmsrec.txt:
        // truncated SMS #1 (`+CMTI: "SM\xff`) glued onto valid SMS #2 (`\r\n+CMTI: "ME",21\r\n`).
        let raw = b"\r\n+CMTI: \"SM\xff\r\n+CMTI: \"ME\",21\r\n";

        // Pass 1: corrupt URC is emitted (will fail Urc::parse) and triggers callback.
        let (res1, swallowed1) = digester.digest(raw);
        assert_eq!(res1, DigestResult::Urc(b"+CMTI: \"SM\xff"));
        assert_eq!(swallowed1, 15);
        assert_eq!(corrupt_count.get(), 1);

        // Pass 2: remaining slice lacks leading `\r\n`, yet bare `+CMTI: "ME",21\r\n` is recovered.
        let rest = &raw[swallowed1..];
        assert_eq!(rest, b"+CMTI: \"ME\",21\r\n");
        let (res2, swallowed2) = digester.digest(rest);
        assert_eq!(res2, DigestResult::Urc(b"+CMTI: \"ME\",21"));
        assert_eq!(swallowed2, rest.len());
        assert_eq!(corrupt_count.get(), 1);

        match <Urc as AtatUrc>::parse(b"+CMTI: \"ME\",21") {
            Some(Urc::NewMessageIndicationUrc(u)) => {
                assert_eq!(u.mem.as_str(), "ME");
                assert_eq!(u.index, 21);
            }
            _ => panic!("expected NewMessageIndicationUrc"),
        }
    }

    #[test]
    fn test_resilient_digester_discards_truncated_corrupt_cmti_immediately() {
        let corrupt_count = core::cell::Cell::new(0usize);
        let mut digester = ResilientDigester::new(|| corrupt_count.set(corrupt_count.get() + 1));

        // Standalone truncated +CMTI with non-ASCII corruption and no trailing `\r\n`.
        let truncated = b"\r\n+CMTI: \"SM\xff";
        let (res, swallowed) = digester.digest(truncated);
        assert_eq!(res, DigestResult::None);
        assert_eq!(swallowed, truncated.len());
        assert_eq!(corrupt_count.get(), 1);

        // Valid incomplete +CMTI (pure ASCII) must still wait for `\r\n`.
        let partial_ok = b"\r\n+CMTI: \"SM\",20";
        let (res, swallowed) = digester.digest(partial_ok);
        assert_eq!(res, DigestResult::None);
        assert_eq!(swallowed, 0);
        assert_eq!(corrupt_count.get(), 1);
    }

    #[test]
    fn test_resilient_digester_preserves_normal_responses_and_garbage_skip() {
        let corrupt_count = core::cell::Cell::new(0usize);
        let mut digester = ResilientDigester::new(|| corrupt_count.set(corrupt_count.get() + 1));

        let resp = b"\r\n+CPMS: \"MT\",20,70,\"MT\",20,70,\"MT\",20,70\r\n\r\nOK\r\n";
        let (res, swallowed) = digester.digest(resp);
        assert_eq!(
            res,
            DigestResult::Response(Ok(b"+CPMS: \"MT\",20,70,\"MT\",20,70,\"MT\",20,70"))
        );
        assert_eq!(swallowed, resp.len());
        assert_eq!(corrupt_count.get(), 0);

        // Non-URC garbage before `\r\n+CLIP:...` still skips garbage then parses `+CLIP`.
        let noisy = b"\xaaH\xf8\r\n+CLIP: \"+36301234567\",145,\"\",0,\"\",0\r\n";
        let (res, swallowed) = digester.digest(noisy);
        assert_eq!(
            res,
            DigestResult::Urc(b"+CLIP: \"+36301234567\",145,\"\",0,\"\",0")
        );
        assert_eq!(swallowed, noisy.len());
        assert_eq!(corrupt_count.get(), 0);
    }
}
