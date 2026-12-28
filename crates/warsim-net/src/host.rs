use crate::discovery::LanAdvertiser;
use crate::protocol::{
    ClientToHost, HostToClient, LanBeacon, LobbyChatMsg, LobbyState, PROTOCOL_VERSION,
    compress_snapshot, read_frame_interruptible, write_frame,
};
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use warsim_core::{
    AiDifficulty, MAX_PLAYERS, MatchRules, NationId, NetWorldSnapshot, PlayerCommand, PlayerId,
    PlayerSlotConfig, TeamRoster, player_color,
};

const MAX_CHAT_HISTORY: usize = 40;
const HOST_READ_POLL_TIMEOUT: Duration = Duration::from_millis(400);
const HOST_WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const HOST_HELLO_TIMEOUT: Duration = Duration::from_secs(6);
const HOST_CLIENT_IDLE_TIMEOUT: Duration = Duration::from_secs(14);

#[derive(Clone, Debug)]
pub enum HostEvent {
    ClientJoined { slot: PlayerId, name: String },
    ClientLeft { slot: PlayerId, reason: String },
    LobbyChanged(LobbyState),
    ChatReceived(LobbyChatMsg),
    PlayerCommandReceived { slot: PlayerId, cmd: PlayerCommand },
}

struct ClientHandle {
    tx: Sender<HostToClient>,
    stream: TcpStream,
}

struct HostShared {
    lobby: LobbyState,
    clients: HashMap<PlayerId, ClientHandle>,
    events_tx: Sender<HostEvent>,
    advertiser: Option<LanAdvertiser>,
    tcp_port: u16,
}

impl HostShared {
    fn build_beacon(&self) -> LanBeacon {
        let player_count = self.lobby.slots.iter().filter(|s| s.active).count() as u8;
        let host_name = self
            .lobby
            .slots
            .iter()
            .find(|s| s.id == self.lobby.host_slot)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Host".to_string());
        LanBeacon {
            protocol_version: PROTOCOL_VERSION,
            lobby_id: self.lobby.lobby_id,
            lobby_name: self.lobby.lobby_name.clone(),
            host_name,
            tcp_port: self.tcp_port,
            mission_mode: self.lobby.rules.mission_mode,
            biome: self.lobby.rules.biome,
            map_type: self.lobby.rules.map_type,
            map_size: self.lobby.rules.map_size,
            scale: self.lobby.rules.scale,
            enable_bp_economy: self.lobby.rules.enable_bp_economy,
            player_count,
            max_players: MAX_PLAYERS as u8,
            in_game: self.lobby.in_game,
        }
    }

    fn refresh_beacon(&self) {
        if let Some(adv) = &self.advertiser {
            adv.update(self.build_beacon());
        }
    }

    fn broadcast(&mut self, msg: HostToClient) {
        let mut dead = Vec::new();
        for (&slot, handle) in &self.clients {
            if handle.tx.send(msg.clone()).is_err() {
                dead.push(slot);
            }
        }
        for slot in dead {
            self.clients.remove(&slot);
        }
    }

    fn broadcast_lobby(&mut self) {
        let snap = self.lobby.clone();
        self.broadcast(HostToClient::LobbyUpdated(snap.clone()));
        let _ = self.events_tx.send(HostEvent::LobbyChanged(snap));
        self.refresh_beacon();
    }

    fn push_chat(&mut self, msg: LobbyChatMsg) {
        self.lobby.chat.push(msg.clone());
        if self.lobby.chat.len() > MAX_CHAT_HISTORY {
            let overflow = self.lobby.chat.len() - MAX_CHAT_HISTORY;
            self.lobby.chat.drain(0..overflow);
        }
        self.broadcast(HostToClient::ChatAdded(msg.clone()));
        let _ = self.events_tx.send(HostEvent::ChatReceived(msg));
    }
}

pub struct LanHost {
    shared: Arc<Mutex<HostShared>>,
    events_rx: Receiver<HostEvent>,
    stop: Arc<AtomicBool>,
    tcp_port: u16,
    accept_handle: Option<JoinHandle<()>>,
}

fn default_nation_for_slot(idx: usize) -> NationId {
    NationId::all()[idx % NationId::COUNT]
}

fn make_lobby_id() -> u64 {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    t ^ (std::process::id() as u64).rotate_left(17)
}

impl LanHost {
    pub fn start(
        lobby_name: String,
        host_name: String,
        port: u16,
        advertise_lan: bool,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let tcp_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;

        let host_slot = PlayerId(0);
        let mut slots = Vec::with_capacity(MAX_PLAYERS);
        for i in 0..MAX_PLAYERS {
            let pid = PlayerId(i as u8);
            let nation = default_nation_for_slot(i);
            let mut slot = PlayerSlotConfig::empty(pid, nation, i as u8);
            if i == 0 {
                slot.active = true;
                slot.name = host_name.clone();
                slot.is_ai = false;
                slot.ready = true;
            } else if i == 1 {
                // Default 1v1 against AI so a match can start immediately.
                slot.active = true;
                slot.name = "KI-Gegner".to_string();
                slot.is_ai = true;
                slot.ai_difficulty = AiDifficulty::Medium;
                slot.ready = true;
            }
            slots.push(slot);
        }

        let lobby = LobbyState {
            lobby_id: make_lobby_id(),
            lobby_name,
            host_slot,
            rules: MatchRules::default(),
            slots,
            in_game: false,
            chat: Vec::new(),
        };

        let advertiser = if advertise_lan {
            let beacon = LanBeacon {
                protocol_version: PROTOCOL_VERSION,
                lobby_id: lobby.lobby_id,
                lobby_name: lobby.lobby_name.clone(),
                host_name,
                tcp_port,
                mission_mode: lobby.rules.mission_mode,
                biome: lobby.rules.biome,
                map_type: lobby.rules.map_type,
                map_size: lobby.rules.map_size,
                scale: lobby.rules.scale,
                enable_bp_economy: lobby.rules.enable_bp_economy,
                player_count: lobby.slots.iter().filter(|s| s.active).count() as u8,
                max_players: MAX_PLAYERS as u8,
                in_game: false,
            };
            LanAdvertiser::start(beacon).ok()
        } else {
            None
        };

        let (events_tx, events_rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(HostShared {
            lobby,
            clients: HashMap::new(),
            events_tx,
            advertiser,
            tcp_port,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let shared_c = Arc::clone(&shared);
        let stop_c = Arc::clone(&stop);

        let accept_handle = thread::Builder::new()
            .name("warsim-lan-accept".to_string())
            .spawn(move || {
                while !stop_c.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            let _ = stream.set_nodelay(true);
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(HOST_READ_POLL_TIMEOUT));
                            let _ = stream.set_write_timeout(Some(HOST_WRITE_TIMEOUT));
                            let s_clone = Arc::clone(&shared_c);
                            let stop_cl = Arc::clone(&stop_c);
                            let _ = thread::Builder::new()
                                .name("warsim-lan-client".to_string())
                                .spawn(move || handle_client(stream, s_clone, stop_cl));
                        }
                        Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(40));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            })?;

        Ok(Self {
            shared,
            events_rx,
            stop,
            tcp_port,
            accept_handle: Some(accept_handle),
        })
    }

    pub fn local_port(&self) -> u16 {
        self.tcp_port
    }

    pub fn lobby_state(&self) -> LobbyState {
        self.shared
            .lock()
            .expect("host shared poisoned")
            .lobby
            .clone()
    }

    pub fn set_rules(&self, rules: MatchRules) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.lobby.rules = rules;
            guard.broadcast_lobby();
        }
    }

    pub fn update_host_slot(
        &self,
        nation: NationId,
        team: u8,
        ready: bool,
        roster: TeamRoster,
        roster_name: String,
    ) {
        if let Ok(mut guard) = self.shared.lock() {
            let host_slot = guard.lobby.host_slot;
            if let Some(slot) = guard.lobby.slots.iter_mut().find(|s| s.id == host_slot) {
                slot.nation = nation;
                slot.team = team.min((MAX_PLAYERS - 1) as u8);
                slot.ready = ready;
                slot.roster = roster;
                slot.roster_name = roster_name;
            }
            guard.broadcast_lobby();
        }
    }

    pub fn set_slot_ai(
        &self,
        slot_id: PlayerId,
        active: bool,
        nation: NationId,
        team: u8,
        diff: AiDifficulty,
        roster: TeamRoster,
        roster_name: String,
    ) {
        if let Ok(mut guard) = self.shared.lock() {
            if slot_id == guard.lobby.host_slot || guard.clients.contains_key(&slot_id) {
                return;
            }
            if let Some(slot) = guard.lobby.slots.iter_mut().find(|s| s.id == slot_id) {
                slot.active = active;
                slot.is_ai = active;
                slot.name = if active {
                    format!("KI {} ({})", slot_id.0 + 1, diff.label_de())
                } else {
                    format!("Slot {}", slot_id.0 + 1)
                };
                slot.nation = nation;
                slot.team = team.min((MAX_PLAYERS - 1) as u8);
                slot.ai_difficulty = diff;
                slot.ready = active;
                slot.roster = roster;
                slot.roster_name = roster_name;
            }
            guard.broadcast_lobby();
        }
    }

    pub fn set_slot_open(&self, slot_id: PlayerId) {
        if let Ok(mut guard) = self.shared.lock() {
            if slot_id == guard.lobby.host_slot {
                return;
            }
            if let Some(ch) = guard.clients.remove(&slot_id) {
                let _ = ch
                    .tx
                    .send(HostToClient::Kicked("Slot wurde vom Host geleert".to_string()));
                let _ = ch.stream.shutdown(Shutdown::Both);
            }
            if let Some(slot) = guard.lobby.slots.iter_mut().find(|s| s.id == slot_id) {
                *slot = PlayerSlotConfig::empty(
                    slot_id,
                    default_nation_for_slot(slot_id.0 as usize),
                    slot_id.0,
                );
            }
            guard.broadcast_lobby();
        }
    }

    pub fn kick_player(&self, slot_id: PlayerId, reason: &str) {
        if let Ok(mut guard) = self.shared.lock() {
            if slot_id == guard.lobby.host_slot {
                return;
            }
            if let Some(ch) = guard.clients.remove(&slot_id) {
                let _ = ch.tx.send(HostToClient::Kicked(reason.to_string()));
                let _ = ch.stream.shutdown(Shutdown::Both);
                if let Some(slot) = guard.lobby.slots.iter_mut().find(|s| s.id == slot_id) {
                    *slot = PlayerSlotConfig::empty(
                        slot_id,
                        default_nation_for_slot(slot_id.0 as usize),
                        slot_id.0,
                    );
                }
                let _ = guard.events_tx.send(HostEvent::ClientLeft {
                    slot: slot_id,
                    reason: reason.to_string(),
                });
                guard.broadcast_lobby();
            }
        }
    }

    pub fn send_chat(&self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.shared.lock() {
            let host_slot = guard.lobby.host_slot;
            let sender_name = guard
                .lobby
                .slots
                .iter()
                .find(|s| s.id == host_slot)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Host".to_string());
            guard.push_chat(LobbyChatMsg {
                sender_name,
                sender_slot: Some(host_slot),
                text: trimmed.to_string(),
            });
        }
    }

    pub fn start_match(&self) -> Result<(MatchRules, Vec<PlayerSlotConfig>), String> {
        let mut guard = self
            .shared
            .lock()
            .map_err(|_| "Host-Zustand gesperrt".to_string())?;
        let active: Vec<&PlayerSlotConfig> = guard.lobby.slots.iter().filter(|s| s.active).collect();
        if active.len() < 2 {
            return Err("Mindestens 2 aktive Spieler/KIs werden benötigt.".to_string());
        }
        let teams: BTreeSet<u8> = active.iter().map(|s| s.team).collect();
        if teams.len() < 2 {
            return Err("Mindestens 2 verschiedene Teams werden benötigt.".to_string());
        }
        guard.lobby.in_game = true;
        let rules = guard.lobby.rules.clone();
        let slots = guard.lobby.slots.clone();
        let mut dead = Vec::new();
        for (&client_slot, ch) in &guard.clients {
            if ch
                .tx
                .send(HostToClient::StartMatch {
                    rules: rules.clone(),
                    slots: slots.clone(),
                    local_slot: client_slot,
                })
                .is_err()
            {
                dead.push(client_slot);
            }
        }
        for s in dead {
            guard.clients.remove(&s);
        }
        guard.refresh_beacon();
        let _ = guard
            .events_tx
            .send(HostEvent::LobbyChanged(guard.lobby.clone()));
        Ok((rules, slots))
    }

    pub fn end_match(&self, reason: String) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.lobby.in_game = false;
            guard.broadcast(HostToClient::MatchEnded { reason });
            guard.broadcast_lobby();
        }
    }

    pub fn broadcast_snapshot(&self, snap: &NetWorldSnapshot) {
        let Ok(compressed) = compress_snapshot(snap) else {
            return;
        };
        if let Ok(mut guard) = self.shared.lock() {
            guard.broadcast(HostToClient::WorldSnapshot {
                compressed_bincode: compressed,
            });
        }
    }

    pub fn drain_events(&self) -> Vec<HostEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events_rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

impl Drop for LanHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.shared.lock() {
            for (_, ch) in guard.clients.drain() {
                let _ = ch
                    .tx
                    .send(HostToClient::MatchEnded {
                        reason: "Host wurde beendet".to_string(),
                    });
                let _ = ch.stream.shutdown(Shutdown::Both);
            }
            guard.advertiser.take();
        }
        if let Some(h) = self.accept_handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_client(
    mut stream: TcpStream,
    shared: Arc<Mutex<HostShared>>,
    stop: Arc<AtomicBool>,
) {
    let mut reader = match stream.try_clone() {
        Ok(r) => r,
        Err(_) => return,
    };

    let mut last_activity = Instant::now();
    let hello: ClientToHost = match read_frame_interruptible(
        &mut reader,
        &stop,
        HOST_HELLO_TIMEOUT,
        &mut last_activity,
    ) {
        Ok(m) => m,
        Err(_) => return,
    };
    let (protocol_version, player_name) = match hello {
        ClientToHost::Hello {
            protocol_version,
            player_name,
        } => (protocol_version, player_name),
        _ => return,
    };
    if protocol_version != PROTOCOL_VERSION {
        let _ = write_frame(
            &mut stream,
            &HostToClient::Reject(format!(
                "Inkompatible Protokollversion ({protocol_version} vs {PROTOCOL_VERSION})"
            )),
        );
        return;
    }

    let (tx, rx) = mpsc::channel::<HostToClient>();
    let assigned_slot: PlayerId;
    let clean_name = {
        let t = player_name.trim();
        if t.is_empty() {
            "Spieler".to_string()
        } else {
            t.chars().take(24).collect()
        }
    };
    {
        let Ok(mut guard) = shared.lock() else {
            return;
        };
        if guard.lobby.in_game {
            let _ = write_frame(
                &mut stream,
                &HostToClient::Reject("Match läuft bereits".to_string()),
            );
            return;
        }
        let host_slot = guard.lobby.host_slot;
        let idx_opt = guard
            .lobby
            .slots
            .iter()
            .position(|s| !s.active)
            .or_else(|| {
                guard
                    .lobby
                    .slots
                    .iter()
                    .position(|s| s.is_ai && s.id != host_slot)
            });
        let Some(idx) = idx_opt else {
            let _ = write_frame(&mut stream, &HostToClient::Reject("Lobby voll".to_string()));
            return;
        };
        let slot_id = guard.lobby.slots[idx].id;
        assigned_slot = slot_id;
        let nation = default_nation_for_slot(idx);
        let slot = &mut guard.lobby.slots[idx];
        slot.active = true;
        slot.is_ai = false;
        slot.name = clean_name.clone();
        slot.nation = nation;
        slot.team = idx as u8;
        slot.color = player_color(slot_id);
        slot.ready = false;
        slot.roster = TeamRoster::empty(nation);
        slot.roster_name = "Ausgewogen".to_string();

        if let Ok(stream_for_kick) = stream.try_clone() {
            guard.clients.insert(
                slot_id,
                ClientHandle {
                    tx: tx.clone(),
                    stream: stream_for_kick,
                },
            );
        }
        let lobby_snap = guard.lobby.clone();
        let _ = tx.send(HostToClient::Welcome {
            assigned_slot: slot_id,
            lobby: lobby_snap,
        });
        let _ = guard.events_tx.send(HostEvent::ClientJoined {
            slot: slot_id,
            name: clean_name,
        });
        guard.broadcast_lobby();
    }

    // Dedicated writer thread coalesces stale WorldSnapshots while preserving control messages in order.
    let writer_handle = thread::Builder::new()
        .name(format!("warsim-host-w{}", assigned_slot.0))
        .spawn(move || {
            let mut pending: Option<HostToClient> = None;
            loop {
                let first = match pending.take() {
                    Some(m) => m,
                    None => match rx.recv() {
                        Ok(m) => m,
                        Err(_) => break,
                    },
                };
                let to_send = match first {
                    HostToClient::WorldSnapshot { .. } => {
                        let mut latest_snap = first;
                        while let Ok(next) = rx.try_recv() {
                            match next {
                                HostToClient::WorldSnapshot { .. } => {
                                    latest_snap = next;
                                }
                                other => {
                                    pending = Some(other);
                                    break;
                                }
                            }
                        }
                        latest_snap
                    }
                    other => other,
                };
                if write_frame(&mut stream, &to_send).is_err() {
                    break;
                }
            }
            let _ = stream.shutdown(Shutdown::Both);
        });

    let mut leave_reason = "Verbindung getrennt".to_string();
    while !stop.load(Ordering::Relaxed) {
        let msg: ClientToHost = match read_frame_interruptible(
            &mut reader,
            &stop,
            HOST_CLIENT_IDLE_TIMEOUT,
            &mut last_activity,
        ) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                leave_reason = "Zeitüberschreitung (Client antwortet nicht)".to_string();
                break;
            }
            Err(_) => break,
        };
        match msg {
            ClientToHost::Hello { .. } => {}
            ClientToHost::UpdateMySlot {
                nation,
                team,
                ready,
                roster,
                roster_name,
            } => {
                if let Ok(mut guard) = shared.lock() {
                    let allow_custom = guard.lobby.rules.allow_custom_rosters;
                    if let Some(slot) = guard.lobby.slots.iter_mut().find(|s| s.id == assigned_slot)
                    {
                        slot.nation = nation;
                        slot.team = team.min((MAX_PLAYERS - 1) as u8);
                        slot.ready = ready;
                        if allow_custom {
                            slot.roster = roster;
                            slot.roster_name = roster_name;
                        }
                    }
                    guard.broadcast_lobby();
                }
            }
            ClientToHost::SendChat(text) => {
                let trimmed = text.trim();
                if !trimmed.is_empty()
                    && let Ok(mut guard) = shared.lock()
                {
                    let sender_name = guard
                        .lobby
                        .slots
                        .iter()
                        .find(|s| s.id == assigned_slot)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| "Spieler".to_string());
                    guard.push_chat(LobbyChatMsg {
                        sender_name,
                        sender_slot: Some(assigned_slot),
                        text: trimmed.chars().take(240).collect(),
                    });
                }
            }
            ClientToHost::PlayerCmd(cmd) => {
                if let Ok(guard) = shared.lock() {
                    let _ = guard.events_tx.send(HostEvent::PlayerCommandReceived {
                        slot: assigned_slot,
                        cmd,
                    });
                }
            }
            ClientToHost::Ping(ts) => {
                let _ = tx.send(HostToClient::Pong(ts));
            }
            ClientToHost::Disconnect => {
                leave_reason = "Spieler hat die Lobby verlassen".to_string();
                break;
            }
        }
    }

    drop(tx);
    if let Ok(mut guard) = shared.lock() {
        // Only clear slot if this client is still the active entry (not already kicked/cleared).
        if guard.clients.remove(&assigned_slot).is_some() {
            if let Some(slot) = guard.lobby.slots.iter_mut().find(|s| s.id == assigned_slot) {
                *slot = PlayerSlotConfig::empty(
                    assigned_slot,
                    default_nation_for_slot(assigned_slot.0 as usize),
                    assigned_slot.0,
                );
            }
            let _ = guard.events_tx.send(HostEvent::ClientLeft {
                slot: assigned_slot,
                reason: leave_reason,
            });
            guard.broadcast_lobby();
        }
    }
    if let Ok(h) = writer_handle {
        let _ = h.join();
    }
}
