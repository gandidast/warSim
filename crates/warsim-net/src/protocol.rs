use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use warsim_core::{
    BattleScale, Biome, MapSizePreset, MapType, MatchRules, MissionMode, NationId,
    NetWorldSnapshot, PlayerCommand, PlayerId, PlayerSlotConfig, TeamRoster,
};

pub const PROTOCOL_VERSION: u32 = 2;
pub const LAN_DISCOVERY_PORT: u16 = 37910;
pub const DEFAULT_GAME_PORT: u16 = 37911;
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LanBeacon {
    pub protocol_version: u32,
    pub lobby_id: u64,
    pub lobby_name: String,
    pub host_name: String,
    pub tcp_port: u16,
    pub mission_mode: MissionMode,
    pub biome: Biome,
    pub map_type: MapType,
    pub map_size: MapSizePreset,
    pub scale: BattleScale,
    pub enable_bp_economy: bool,
    pub player_count: u8,
    pub max_players: u8,
    pub in_game: bool,
}

#[derive(Clone, Debug)]
pub struct DiscoveredLobby {
    pub host_ip: IpAddr,
    pub beacon: LanBeacon,
    pub last_seen_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LobbyChatMsg {
    pub sender_name: String,
    pub sender_slot: Option<PlayerId>,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LobbyState {
    pub lobby_id: u64,
    pub lobby_name: String,
    pub host_slot: PlayerId,
    pub rules: MatchRules,
    pub slots: Vec<PlayerSlotConfig>,
    pub in_game: bool,
    pub chat: Vec<LobbyChatMsg>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ClientToHost {
    Hello {
        protocol_version: u32,
        player_name: String,
    },
    UpdateMySlot {
        nation: NationId,
        team: u8,
        ready: bool,
        roster: TeamRoster,
        roster_name: String,
    },
    SendChat(String),
    PlayerCmd(PlayerCommand),
    Ping(u64),
    Disconnect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum HostToClient {
    Welcome {
        assigned_slot: PlayerId,
        lobby: LobbyState,
    },
    Reject(String),
    LobbyUpdated(LobbyState),
    ChatAdded(LobbyChatMsg),
    StartMatch {
        rules: MatchRules,
        slots: Vec<PlayerSlotConfig>,
        local_slot: PlayerId,
    },
    WorldSnapshot {
        compressed_bincode: Vec<u8>,
    },
    Pong(u64),
    MatchEnded {
        reason: String,
    },
    Kicked(String),
}

pub fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T) -> Result<()> {
    let payload = bincode::serialize(msg)
        .map_err(|e| Error::new(ErrorKind::InvalidData, format!("bincode encode: {e}")))?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("frame too large: {} bytes", payload.len()),
        ));
    }
    let len = payload.len() as u32;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(&payload)?;
    w.flush()
}

pub fn read_frame<R: Read, T: for<'de> Deserialize<'de>>(r: &mut R) -> Result<T> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("incoming frame exceeds limit: {len} bytes"),
        ));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    bincode::deserialize(&payload)
        .map_err(|e| Error::new(ErrorKind::InvalidData, format!("bincode decode: {e}")))
}

fn read_exact_interruptible<R: Read>(
    r: &mut R,
    mut buf: &mut [u8],
    stop: &AtomicBool,
    idle_timeout: Duration,
    last_activity: &mut Instant,
) -> Result<()> {
    while !buf.is_empty() {
        if stop.load(Ordering::Relaxed) {
            return Err(Error::new(ErrorKind::Interrupted, "stopped"));
        }
        match r.read(buf) {
            Ok(0) => {
                return Err(Error::new(
                    ErrorKind::UnexpectedEof,
                    "connection closed by peer",
                ));
            }
            Ok(n) => {
                *last_activity = Instant::now();
                buf = &mut buf[n..];
            }
            Err(ref e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(ref e)
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                if last_activity.elapsed() >= idle_timeout {
                    return Err(Error::new(
                        ErrorKind::TimedOut,
                        "connection idle timeout",
                    ));
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Reads a framed message while honoring `stop` and an inactivity watchdog without losing partial reads.
pub fn read_frame_interruptible<R: Read, T: for<'de> Deserialize<'de>>(
    r: &mut R,
    stop: &AtomicBool,
    idle_timeout: Duration,
    last_activity: &mut Instant,
) -> Result<T> {
    let mut len_buf = [0u8; 4];
    read_exact_interruptible(r, &mut len_buf, stop, idle_timeout, last_activity)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("incoming frame exceeds limit: {len} bytes"),
        ));
    }
    let mut payload = vec![0u8; len];
    read_exact_interruptible(r, &mut payload, stop, idle_timeout, last_activity)?;
    bincode::deserialize(&payload)
        .map_err(|e| Error::new(ErrorKind::InvalidData, format!("bincode decode: {e}")))
}

pub fn compress_snapshot(snap: &NetWorldSnapshot) -> Result<Vec<u8>> {
    let raw = bincode::serialize(snap)
        .map_err(|e| Error::new(ErrorKind::InvalidData, format!("snapshot encode: {e}")))?;
    let mut enc = DeflateEncoder::new(Vec::with_capacity(raw.len() / 2), Compression::fast());
    enc.write_all(&raw)?;
    enc.finish()
}

pub fn decompress_snapshot(bytes: &[u8]) -> Result<NetWorldSnapshot> {
    let mut dec = DeflateDecoder::new(bytes);
    let mut raw = Vec::new();
    dec.read_to_end(&mut raw)?;
    bincode::deserialize(&raw)
        .map_err(|e| Error::new(ErrorKind::InvalidData, format!("snapshot decode: {e}")))
}
