use crate::protocol::{
    ClientToHost, HostToClient, LobbyChatMsg, LobbyState, PROTOCOL_VERSION, decompress_snapshot,
    read_frame, write_frame,
};
use std::io;
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use warsim_core::{MatchRules, NetWorldSnapshot, PlayerId, PlayerSlotConfig};

#[derive(Clone, Debug)]
pub enum ClientEvent {
    Connected {
        assigned_slot: PlayerId,
        lobby: LobbyState,
    },
    Rejected(String),
    LobbyUpdated(LobbyState),
    ChatReceived(LobbyChatMsg),
    MatchStarted {
        rules: MatchRules,
        slots: Vec<PlayerSlotConfig>,
        local_slot: PlayerId,
    },
    SnapshotReceived(NetWorldSnapshot),
    MatchEnded(String),
    Disconnected(String),
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct LanClient {
    tx: Sender<ClientToHost>,
    events_rx: Receiver<ClientEvent>,
    stream: TcpStream,
    stop: Arc<AtomicBool>,
    ping_ms: Arc<AtomicU32>,
    reader_handle: Option<JoinHandle<()>>,
    writer_handle: Option<JoinHandle<()>>,
}

impl LanClient {
    pub fn connect(addr: SocketAddr, player_name: String) -> io::Result<Self> {
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
        let _ = stream.set_nodelay(true);
        let mut reader = stream.try_clone()?;
        let mut writer = stream.try_clone()?;

        let (tx, rx) = mpsc::channel::<ClientToHost>();
        let (events_tx, events_rx) = mpsc::channel::<ClientEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let ping_ms = Arc::new(AtomicU32::new(0));

        let _ = tx.send(ClientToHost::Hello {
            protocol_version: PROTOCOL_VERSION,
            player_name,
        });

        let stop_w = Arc::clone(&stop);
        let writer_handle = thread::Builder::new()
            .name("warsim-cli-w".to_string())
            .spawn(move || {
                while !stop_w.load(Ordering::Relaxed) {
                    let Ok(msg) = rx.recv() else {
                        break;
                    };
                    if write_frame(&mut writer, &msg).is_err() {
                        break;
                    }
                }
            })?;

        let stop_r = Arc::clone(&stop);
        let ping_r = Arc::clone(&ping_ms);
        let reader_handle = thread::Builder::new()
            .name("warsim-cli-r".to_string())
            .spawn(move || {
                let mut reason = "Verbindung zum Host verloren".to_string();
                while !stop_r.load(Ordering::Relaxed) {
                    let msg: HostToClient = match read_frame(&mut reader) {
                        Ok(m) => m,
                        Err(_) => break,
                    };
                    match msg {
                        HostToClient::Welcome {
                            assigned_slot,
                            lobby,
                        } => {
                            let _ = events_tx.send(ClientEvent::Connected {
                                assigned_slot,
                                lobby,
                            });
                        }
                        HostToClient::Reject(r) => {
                            reason = r.clone();
                            let _ = events_tx.send(ClientEvent::Rejected(r));
                            break;
                        }
                        HostToClient::LobbyUpdated(lobby) => {
                            let _ = events_tx.send(ClientEvent::LobbyUpdated(lobby));
                        }
                        HostToClient::ChatAdded(chat) => {
                            let _ = events_tx.send(ClientEvent::ChatReceived(chat));
                        }
                        HostToClient::StartMatch {
                            rules,
                            slots,
                            local_slot,
                        } => {
                            let _ = events_tx.send(ClientEvent::MatchStarted {
                                rules,
                                slots,
                                local_slot,
                            });
                        }
                        HostToClient::WorldSnapshot { compressed_bincode } => {
                            if let Ok(snap) = decompress_snapshot(&compressed_bincode) {
                                let _ = events_tx.send(ClientEvent::SnapshotReceived(snap));
                            }
                        }
                        HostToClient::Pong(ts) => {
                            let rtt = now_ms().saturating_sub(ts).min(u32::MAX as u64) as u32;
                            ping_r.store(rtt, Ordering::Relaxed);
                        }
                        HostToClient::MatchEnded { reason: r } => {
                            let _ = events_tx.send(ClientEvent::MatchEnded(r));
                        }
                        HostToClient::Kicked(r) => {
                            reason = format!("Aus Lobby entfernt: {r}");
                            break;
                        }
                    }
                }
                if !stop_r.load(Ordering::Relaxed) {
                    let _ = events_tx.send(ClientEvent::Disconnected(reason));
                }
            })?;

        Ok(Self {
            tx,
            events_rx,
            stream,
            stop,
            ping_ms,
            reader_handle: Some(reader_handle),
            writer_handle: Some(writer_handle),
        })
    }

    pub fn send(&self, msg: ClientToHost) -> bool {
        self.tx.send(msg).is_ok()
    }

    pub fn send_ping(&self) {
        let _ = self.tx.send(ClientToHost::Ping(now_ms()));
    }

    pub fn ping_ms(&self) -> u32 {
        self.ping_ms.load(Ordering::Relaxed)
    }

    pub fn drain_events(&self) -> Vec<ClientEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(ClientToHost::Disconnect);
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Drop for LanClient {
    fn drop(&mut self) {
        let _ = self.tx.send(ClientToHost::Disconnect);
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.stream.shutdown(Shutdown::Both);
        if let Some(h) = self.reader_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.writer_handle.take() {
            let _ = h.join();
        }
    }
}
