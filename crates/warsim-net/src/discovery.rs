use crate::protocol::{DiscoveredLobby, LAN_DISCOVERY_PORT, LanBeacon, PROTOCOL_VERSION};
use socket2::{Domain, Protocol, Socket, Type};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LOBBY_EXPIRY_MS: u64 = 4_500;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct LanAdvertiser {
    beacon: Arc<Mutex<LanBeacon>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl LanAdvertiser {
    pub fn start(initial_beacon: LanBeacon) -> io::Result<Self> {
        Self::start_on_port(initial_beacon, LAN_DISCOVERY_PORT)
    }

    pub fn start_on_port(initial_beacon: LanBeacon, discovery_port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_broadcast(true)?;
        let beacon = Arc::new(Mutex::new(initial_beacon));
        let stop = Arc::new(AtomicBool::new(false));
        let b_clone = Arc::clone(&beacon);
        let s_clone = Arc::clone(&stop);
        let broadcast_addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, discovery_port));
        let loopback_addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, discovery_port));

        let handle = thread::Builder::new()
            .name("warsim-lan-adv".to_string())
            .spawn(move || {
                while !s_clone.load(Ordering::Relaxed) {
                    if let Ok(guard) = b_clone.lock()
                        && let Ok(bytes) = serde_json::to_vec(&*guard)
                    {
                        let _ = socket.send_to(&bytes, broadcast_addr);
                        let _ = socket.send_to(&bytes, loopback_addr);
                    }
                    // Sleep in 100 ms chunks so Drop joins quickly.
                    for _ in 0..10 {
                        if s_clone.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            })?;

        Ok(Self {
            beacon,
            stop,
            handle: Some(handle),
        })
    }

    pub fn update(&self, beacon: LanBeacon) {
        if let Ok(mut guard) = self.beacon.lock() {
            *guard = beacon;
        }
    }
}

impl Drop for LanAdvertiser {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

pub struct LanBrowser {
    socket: UdpSocket,
    lobbies: Vec<DiscoveredLobby>,
}

impl LanBrowser {
    pub fn start() -> io::Result<Self> {
        Self::start_on_port(LAN_DISCOVERY_PORT)
    }

    pub fn start_on_port(port: u16) -> io::Result<Self> {
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        let _ = sock.set_reuse_address(true);
        let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port);
        sock.bind(&addr.into())?;
        let socket: UdpSocket = sock.into();
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            lobbies: Vec::new(),
        })
    }

    pub fn poll(&mut self) -> &[DiscoveredLobby] {
        let mut buf = [0u8; 4096];
        let now = now_ms();
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((len, src)) => {
                    if let Ok(beacon) = serde_json::from_slice::<LanBeacon>(&buf[..len])
                        && beacon.protocol_version == PROTOCOL_VERSION
                    {
                        let ip = src.ip();
                        if let Some(existing) = self
                            .lobbies
                            .iter_mut()
                            .find(|l| l.host_ip == ip && l.beacon.lobby_id == beacon.lobby_id)
                        {
                            existing.beacon = beacon;
                            existing.last_seen_ms = now;
                        } else {
                            self.lobbies.push(DiscoveredLobby {
                                host_ip: ip,
                                beacon,
                                last_seen_ms: now,
                            });
                        }
                    }
                }
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        self.lobbies
            .retain(|l| now.saturating_sub(l.last_seen_ms) <= LOBBY_EXPIRY_MS);
        &self.lobbies
    }
}
