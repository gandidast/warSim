use crate::protocol::{
    ClientToHost, HostToClient, LobbyChatMsg, LobbyState, PROTOCOL_VERSION, decompress_snapshot,
    read_frame_interruptible, write_frame,
};
use std::io::{self, ErrorKind};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use warsim_core::{MatchRules, NetWorldSnapshot, PlayerId, PlayerSlotConfig};

const CLIENT_READ_POLL_TIMEOUT: Duration = Duration::from_millis(400);
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const CLIENT_IDLE_TIMEOUT: Duration = Duration::from_secs(12);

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

fn configure_client_stream(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(CLIENT_READ_POLL_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT));
}

fn spawn_client_io(
    stream: TcpStream,
    rx: Receiver<ClientToHost>,
    events_tx: Sender<ClientEvent>,
    stop: Arc<AtomicBool>,
    ping_ms: Arc<AtomicU32>,
    stream_slot: Arc<Mutex<Option<TcpStream>>>,
) -> io::Result<()> {
    configure_client_stream(&stream);
    let mut reader = stream.try_clone()?;
    let mut writer = stream.try_clone()?;
    if let Ok(mut guard) = stream_slot.lock() {
        if stop.load(Ordering::Relaxed) {
            let _ = stream.shutdown(Shutdown::Both);
            return Ok(());
        }
        *guard = Some(stream);
    }

    let stop_w = Arc::clone(&stop);
    let _ = thread::Builder::new()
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
    let _ = thread::Builder::new()
        .name("warsim-cli-r".to_string())
        .spawn(move || {
            run_reader_loop(&mut reader, &events_tx, &stop_r, &ping_ms);
        })?;
    Ok(())
}

fn run_reader_loop(
    reader: &mut TcpStream,
    events_tx: &Sender<ClientEvent>,
    stop_r: &AtomicBool,
    ping_r: &AtomicU32,
) {
    let mut reason = "Verbindung zum Host verloren".to_string();
    let mut last_activity = Instant::now();
    while !stop_r.load(Ordering::Relaxed) {
        let msg: HostToClient = match read_frame_interruptible(
            reader,
            stop_r,
            CLIENT_IDLE_TIMEOUT,
            &mut last_activity,
        ) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::TimedOut => {
                reason = "Verbindung zum Host unterbrochen (Zeitüberschreitung)".to_string();
                break;
            }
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
}

pub struct LanClient {
    tx: Option<Sender<ClientToHost>>,
    events_rx: Receiver<ClientEvent>,
    stream: Arc<Mutex<Option<TcpStream>>>,
    stop: Arc<AtomicBool>,
    ping_ms: Arc<AtomicU32>,
}

impl LanClient {
    pub fn connect(addr: SocketAddr, player_name: String) -> io::Result<Self> {
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
        let (tx, rx) = mpsc::channel::<ClientToHost>();
        let (events_tx, events_rx) = mpsc::channel::<ClientEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let ping_ms = Arc::new(AtomicU32::new(0));
        let stream_slot = Arc::new(Mutex::new(None));

        let _ = tx.send(ClientToHost::Hello {
            protocol_version: PROTOCOL_VERSION,
            player_name,
        });

        spawn_client_io(
            stream,
            rx,
            events_tx,
            Arc::clone(&stop),
            Arc::clone(&ping_ms),
            Arc::clone(&stream_slot),
        )?;

        Ok(Self {
            tx: Some(tx),
            events_rx,
            stream: stream_slot,
            stop,
            ping_ms,
        })
    }

    /// Non-blocking connection helper that never freezes the UI thread while dialing or handshaking.
    pub fn connect_async(addr: SocketAddr, player_name: String) -> Self {
        let (tx, rx) = mpsc::channel::<ClientToHost>();
        let (events_tx, events_rx) = mpsc::channel::<ClientEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let ping_ms = Arc::new(AtomicU32::new(0));
        let stream_slot = Arc::new(Mutex::new(None));

        let _ = tx.send(ClientToHost::Hello {
            protocol_version: PROTOCOL_VERSION,
            player_name,
        });

        let stop_c = Arc::clone(&stop);
        let ping_c = Arc::clone(&ping_ms);
        let slot_c = Arc::clone(&stream_slot);
        let _ = thread::Builder::new()
            .name("warsim-cli-conn".to_string())
            .spawn(move || {
                if stop_c.load(Ordering::Relaxed) {
                    return;
                }
                let stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
                    Ok(s) => s,
                    Err(e) => {
                        if !stop_c.load(Ordering::Relaxed) {
                            let _ = events_tx.send(ClientEvent::Disconnected(format!(
                                "Verbindung fehlgeschlagen ({addr}): {e}"
                            )));
                        }
                        return;
                    }
                };
                if stop_c.load(Ordering::Relaxed) {
                    let _ = stream.shutdown(Shutdown::Both);
                    return;
                }
                if let Err(e) = spawn_client_io(
                    stream,
                    rx,
                    events_tx.clone(),
                    Arc::clone(&stop_c),
                    ping_c,
                    slot_c,
                ) && !stop_c.load(Ordering::Relaxed)
                {
                    let _ = events_tx.send(ClientEvent::Disconnected(format!(
                        "Verbindung konnte nicht gestartet werden ({addr}): {e}"
                    )));
                }
            });

        Self {
            tx: Some(tx),
            events_rx,
            stream: stream_slot,
            stop,
            ping_ms,
        }
    }

    pub fn send(&self, msg: ClientToHost) -> bool {
        self.tx.as_ref().is_some_and(|tx| tx.send(msg).is_ok())
    }

    pub fn send_ping(&self) {
        let _ = self.send(ClientToHost::Ping(now_ms()));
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
        let _ = self.send(ClientToHost::Disconnect);
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(guard) = self.stream.lock()
            && let Some(s) = guard.as_ref()
        {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for LanClient {
    fn drop(&mut self) {
        // Drop `tx` immediately so the writer thread unblocks from `rx.recv()`.
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(ClientToHost::Disconnect);
        }
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.stream.lock()
            && let Some(s) = guard.take()
        {
            let _ = s.shutdown(Shutdown::Both);
        }
        // Do NOT join reader/writer threads on the UI thread: both exit promptly via
        // dropped `tx`, socket shutdown, and read/write timeouts (zero deadlock risk).
    }
}
