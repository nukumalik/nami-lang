//! Compact binary `.nmreplay` encoder/decoder and `nami replay` CLI subcommand (RFC 0005).
//!
//! Wire format:
//! - Header: magic `b"NMR1"` (4B), version `u8` (1), flags `u8` (0), reserved `u16` LE (0).
//! - Record: kind `u8`, seq `u64` LE, payload_len `u32` LE, payload bytes.

use std::fs;
use std::path::Path;

pub const REPLAY_MAGIC: &[u8; 4] = b"NMR1";
pub const REPLAY_VERSION: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EventKind {
    TimeNowMs = 1,
    RandomBytes = 2,
    FsRead = 3,
    HttpResponse = 4,
}

impl EventKind {
    fn from_u8(b: u8) -> Result<Self, String> {
        match b {
            1 => Ok(Self::TimeNowMs),
            2 => Ok(Self::RandomBytes),
            3 => Ok(Self::FsRead),
            4 => Ok(Self::HttpResponse),
            other => Err(format!("unknown replay event kind byte: {other}")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TimeNowMs => "time.nowMs",
            Self::RandomBytes => "crypto.randomBytes",
            Self::FsRead => "fs.readFile",
            Self::HttpResponse => "http.response",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayEvent {
    pub kind: EventKind,
    pub seq: u64,
    pub payload: Vec<u8>,
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn encode_replay(events: &[ReplayEvent]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + events.len() * 16);
    out.extend_from_slice(REPLAY_MAGIC);
    out.push(REPLAY_VERSION);
    out.push(0); // flags
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    for ev in events {
        out.push(ev.kind as u8);
        out.extend_from_slice(&ev.seq.to_le_bytes());
        let len = u32::try_from(ev.payload.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&ev.payload[..len as usize]);
    }
    out
}

pub fn decode_replay(bytes: &[u8]) -> Result<Vec<ReplayEvent>, String> {
    if bytes.len() < 8 {
        return Err("invalid .nmreplay file: truncated header".to_string());
    }
    if &bytes[..4] != REPLAY_MAGIC {
        return Err("invalid .nmreplay file: bad magic header (expected NMR1)".to_string());
    }
    let version = bytes[4];
    if version != REPLAY_VERSION {
        return Err(format!(
            "unsupported .nmreplay format version {version} (expected {REPLAY_VERSION})"
        ));
    }
    let mut events = Vec::new();
    let mut pos = 8;
    while pos < bytes.len() {
        if pos + 13 > bytes.len() {
            return Err("invalid .nmreplay file: truncated event header".to_string());
        }
        let kind = EventKind::from_u8(bytes[pos])?;
        let seq = u64::from_le_bytes(bytes[pos + 1..pos + 9].try_into().unwrap());
        let plen = u32::from_le_bytes(bytes[pos + 9..pos + 13].try_into().unwrap()) as usize;
        pos += 13;
        if pos + plen > bytes.len() {
            return Err("invalid .nmreplay file: truncated event payload".to_string());
        }
        events.push(ReplayEvent {
            kind,
            seq,
            payload: bytes[pos..pos + plen].to_vec(),
        });
        pos += plen;
    }
    Ok(events)
}

pub fn cmd_replay(args: &[String]) -> Result<(), String> {
    let Some(file_arg) = args.iter().find(|a| !a.starts_with('-')) else {
        return Err("usage: nami replay <file.nmreplay> [--until=<seq>]".to_string());
    };
    let until: Option<u64> = args.iter().find_map(|a| {
        a.strip_prefix("--until=")
            .and_then(|v| v.parse::<u64>().ok())
    });
    let bytes =
        fs::read(Path::new(file_arg)).map_err(|e| format!("failed to read `{file_arg}`: {e}"))?;
    let events = decode_replay(&bytes)?;
    let mut shown = 0usize;
    for ev in &events {
        if let Some(limit) = until
            && ev.seq > limit
        {
            break;
        }
        println!(
            "#{:<6} {:<20} ({} bytes)",
            ev.seq,
            ev.kind.label(),
            ev.payload.len()
        );
        shown += 1;
    }
    println!("Replayed {shown}/{} event(s) from {file_arg}", events.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nmreplay_round_trips_binary_events() {
        let events = vec![
            ReplayEvent {
                kind: EventKind::TimeNowMs,
                seq: 1,
                payload: 1_700_000_000_000i64.to_le_bytes().to_vec(),
            },
            ReplayEvent {
                kind: EventKind::RandomBytes,
                seq: 2,
                payload: vec![0xDE, 0xAD, 0xBE, 0xEF],
            },
            ReplayEvent {
                kind: EventKind::FsRead,
                seq: 3,
                payload: b"cfg.toml\0hello".to_vec(),
            },
        ];
        let encoded = encode_replay(&events);
        assert_eq!(&encoded[..4], REPLAY_MAGIC);
        let decoded = decode_replay(&encoded).unwrap();
        assert_eq!(decoded, events);
    }

    #[test]
    fn nmreplay_rejects_bad_magic_and_truncated_input() {
        assert!(decode_replay(b"NOPE\x01\x00\x00\x00").is_err());
        assert!(decode_replay(b"NMR1").is_err());
    }
}
