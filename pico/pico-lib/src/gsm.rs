use alloc::vec::Vec;
use atat::AtatResp;
use atat::atat_derive::{AtatCmd, AtatEnum};
use defmt::{Format, debug, info};

use crate::at::NoResponse;
use crate::utils::{AtatError, send_command_logged};

/// Maximum number of GSM cell towers (serving + strongest neighbors) retained from `AT+CENG?`.
pub const MAX_CELL_TOWERS: usize = 6;

/// A single GSM cell tower observation reported by `AT+CENG?` (mode 3).
#[derive(Clone, Copy, Debug, Format, PartialEq, Eq)]
pub struct CellInfo {
    pub mcc: u16,
    pub mnc: u16,
    pub lac: u16,
    pub cell_id: u32,
    pub signal_dbm: i32,
}

// SIM800_Series_AT_Command_Manual_V1.11.pdf
// 6.2.21 AT+CENG Switch on or off Engineering Mode
// AT+CENG=<mode>[,<Ncell>]
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CENG", NoResponse, timeout_ms = 5000)]
pub struct AtEngineeringModeWrite {
    pub mode: EngineeringMode,
}

#[derive(Debug, Format, Clone, Copy, PartialEq, Eq, AtatEnum)]
pub enum EngineeringMode {
    Off = 0,
    On = 1,
    OnWithUrc = 2,
    /// Engineering mode with limited network information:
    /// `+CENG: <cell>,<mcc>,<mnc>,<lac>,<cellid>,<bsic>,<rxl>`
    OnLimited = 3,
    OnExtended = 4,
}

// 6.2.21 AT+CENG? Read Engineering Mode network information
// NOTE: Do NOT register `+CENG` as a URC in `urc.rs`; we only use mode 3 (polled via `AT+CENG?`),
// never mode 2 (URC mode), so all `+CENG:` lines belong to this command response.
#[derive(Clone, Debug, Format, AtatCmd)]
#[at_cmd("+CENG?", EngineeringModeResponse, parse = parse_engineering_mode, timeout_ms = 5000)]
pub struct AtEngineeringModeRead;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EngineeringModeResponse {
    pub cells: atat::heapless::Vec<CellInfo, MAX_CELL_TOWERS>,
}

impl AtatResp for EngineeringModeResponse {}

fn parse_ceng_line(line: &str) -> Option<(u8, CellInfo)> {
    let body = line.trim().strip_prefix("+CENG:")?.trim();
    let (cell_str, rest) = body.split_once(',')?;
    let cell_idx: u8 = cell_str.trim().trim_matches('"').parse().ok()?;

    // Mode 3 returns `<cell>,<mcc>,<mnc>,<lac>,<cellid>,<bsic>,<rxl>`; some firmware
    // revisions wrap the trailing fields in quotes.
    let rest = rest.trim().trim_matches('"');
    let mut parts = rest.split(',').map(|s| s.trim().trim_matches('"'));

    let mcc_str = parts.next()?;
    let mnc_str = parts.next()?;
    let lac_str = parts.next()?;
    let cid_str = parts.next()?;
    let _bsic_str = parts.next()?;
    let rxl_str = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    let mcc: u16 = mcc_str.parse().ok()?;
    let mnc: u16 = mnc_str.parse().ok()?;
    let lac = u16::from_str_radix(lac_str, 16).ok()?;
    let cell_id = u32::from_str_radix(cid_str, 16).ok()?;
    let rxl: u8 = rxl_str.parse().ok()?;

    // Filter out empty/unpopulated neighbor slots (0000 / ffff).
    if mcc == 0 || lac == 0 || lac == 0xFFFF || lac == 0xFFFE || cell_id == 0 || cell_id == 0xFFFF {
        return None;
    }

    // SIM800 manual §6.2.21: `<dbm> = 113 - <rxl>` (magnitude), so signed dBm is `rxl - 113`.
    let signal_dbm = (rxl as i32 - 113).clamp(-120, -40);

    Some((
        cell_idx,
        CellInfo {
            mcc,
            mnc,
            lac,
            cell_id,
            signal_dbm,
        },
    ))
}

fn parse_engineering_mode(response: &[u8]) -> Result<EngineeringModeResponse, AtatError> {
    debug!("   parse_engineering_mode input: {:?}", response);
    let text = core::str::from_utf8(response)?;

    let mut serving: Option<CellInfo> = None;
    let mut neighbors: Vec<CellInfo> = Vec::new();

    for line in text.lines() {
        if let Some((idx, cell)) = parse_ceng_line(line) {
            if idx == 0 {
                serving = Some(cell);
            } else {
                neighbors.push(cell);
            }
        }
    }

    // Sort neighbor cells by strongest signal first.
    neighbors.sort_by(|a, b| b.signal_dbm.cmp(&a.signal_dbm));

    let mut cells: atat::heapless::Vec<CellInfo, MAX_CELL_TOWERS> = atat::heapless::Vec::new();
    if let Some(s) = serving {
        let _ = cells.push(s);
    }
    for n in neighbors {
        let duplicate = cells
            .iter()
            .any(|c| c.mcc == n.mcc && c.mnc == n.mnc && c.lac == n.lac && c.cell_id == n.cell_id);
        if !duplicate && cells.push(n).is_err() {
            break;
        }
    }

    Ok(EngineeringModeResponse { cells })
}

/// Queries the serving and neighboring GSM cell towers using `AT+CENG` (no GPRS/mobile data needed).
pub async fn get_cell_towers<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
    client: &mut T,
    pico: &mut U,
) -> atat::heapless::Vec<CellInfo, MAX_CELL_TOWERS> {
    if send_command_logged(
        client,
        &AtEngineeringModeWrite {
            mode: EngineeringMode::OnLimited,
        },
        "AtEngineeringModeWrite ON_LIMITED",
    )
    .await
    .is_err()
    {
        return atat::heapless::Vec::new();
    }

    pico.sleep(500).await;

    let cells =
        match send_command_logged(client, &AtEngineeringModeRead, "AtEngineeringModeRead").await {
            Ok(resp) => {
                info!("GSM cell towers found: {}", resp.cells.len());
                resp.cells
            }
            Err(_) => atat::heapless::Vec::new(),
        };

    let _ = send_command_logged(
        client,
        &AtEngineeringModeWrite {
            mode: EngineeringMode::Off,
        },
        "AtEngineeringModeWrite OFF",
    )
    .await;

    cells
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::at::tests::{ClientMock, PicoMock};
    use crate::cmd_serialization_tests;
    use atat::AtatCmd;

    cmd_serialization_tests! {
        test_at_ceng_write_on_limited: (
            AtEngineeringModeWrite {
                mode: EngineeringMode::OnLimited,
            },
            "AT+CENG=3\r",
        ),
        test_at_ceng_write_off: (
            AtEngineeringModeWrite {
                mode: EngineeringMode::Off,
            },
            "AT+CENG=0\r",
        ),
        test_at_ceng_read: (
            AtEngineeringModeRead,
            "AT+CENG?\r",
        ),
    }

    #[test]
    fn test_parse_engineering_mode_response() {
        let cmd = AtEngineeringModeRead;
        let raw = concat!(
            "+CENG: 3,0\r\n\r\n",
            "+CENG: 0,216,30,1a2b,3c4d,12,40\r\n",
            "+CENG: 1,216,30,1a2b,3c4e,15,28\r\n",
            "+CENG: 2,216,30,1a2b,3c4f,21,35\r\n",
            "+CENG: 3,216,30,0000,0000,00,00\r\n",
            "+CENG: 4,216,30,ffff,ffff,00,00\r\n",
            "+CENG: 5,216,30,1a2b,3c4d,12,39\r\n", // duplicate of serving cell
        );
        let resp = cmd.parse(Ok(raw.as_bytes())).unwrap();
        assert_eq!(resp.cells.len(), 3);
        // Serving cell first
        assert_eq!(
            resp.cells[0],
            CellInfo {
                mcc: 216,
                mnc: 30,
                lac: 0x1a2b,
                cell_id: 0x3c4d,
                signal_dbm: -73,
            }
        );
        // Stronger neighbor before weaker neighbor
        assert_eq!(
            resp.cells[1],
            CellInfo {
                mcc: 216,
                mnc: 30,
                lac: 0x1a2b,
                cell_id: 0x3c4f,
                signal_dbm: -78,
            }
        );
        assert_eq!(
            resp.cells[2],
            CellInfo {
                mcc: 216,
                mnc: 30,
                lac: 0x1a2b,
                cell_id: 0x3c4e,
                signal_dbm: -85,
            }
        );
    }

    #[test]
    fn test_parse_engineering_mode_quoted_variant() {
        let cmd = AtEngineeringModeRead;
        let raw = "+CENG: 3,0\r\n+CENG: 0,\"216,30,0100,0200,10,50\"\r\n";
        let resp = cmd.parse(Ok(raw.as_bytes())).unwrap();
        assert_eq!(resp.cells.len(), 1);
        assert_eq!(
            resp.cells[0],
            CellInfo {
                mcc: 216,
                mnc: 30,
                lac: 0x0100,
                cell_id: 0x0200,
                signal_dbm: -63,
            }
        );
    }

    #[tokio::test]
    async fn test_get_cell_towers() {
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CENG=3
        client
            .results
            .push_back(Ok(b"+CENG: 3,0\r\n+CENG: 0,216,30,1a2b,3c4d,12,40\r\n"));
        client.results.push_back(Ok(b"")); // AT+CENG=0
        let mut pico = PicoMock::default();

        let cells = get_cell_towers(&mut client, &mut pico).await;
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].mcc, 216);
        assert_eq!(cells[0].mnc, 30);
        assert_eq!(cells[0].lac, 0x1a2b);
        assert_eq!(cells[0].cell_id, 0x3c4d);
        assert_eq!(cells[0].signal_dbm, -73);
        assert_eq!(client.sent_commands.len(), 3);
        assert_eq!(client.sent_commands[0], "AT+CENG=3\r");
        assert_eq!(client.sent_commands[1], "AT+CENG?\r");
        assert_eq!(client.sent_commands[2], "AT+CENG=0\r");
    }
}
