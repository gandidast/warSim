pub mod client;
pub mod discovery;
pub mod host;
pub mod protocol;

pub use client::{ClientEvent, LanClient};
pub use discovery::{LanAdvertiser, LanBrowser};
pub use host::{HostEvent, LanHost};
pub use protocol::{
    ClientToHost, DEFAULT_GAME_PORT, DiscoveredLobby, HostToClient, LAN_DISCOVERY_PORT, LanBeacon,
    LobbyChatMsg, LobbyState, MAX_FRAME_BYTES, PROTOCOL_VERSION, compress_snapshot,
    decompress_snapshot, read_frame, read_frame_interruptible, write_frame,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::time::{Duration, Instant};
    use warsim_core::{
        BattleScale, BuildingGrid, FormationKind, MapData, MatchRules, NationId, OrderMoveMode,
        PlayerCommand, PlayerId, PlayerSlotConfig, SimWorld, TeamRoster, UnitOrder,
        load_nation_from_file,
    };

    fn wait_for<T, F>(timeout: Duration, mut f: F) -> T
    where
        F: FnMut() -> Option<T>,
    {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Some(v) = f() {
                return v;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        panic!("timed out waiting for network condition after {timeout:?}");
    }

    #[test]
    fn framed_protocol_and_snapshot_compression_roundtrip() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(301, 4096.0, 65, 128, 10.0);
        let rules = MatchRules {
            scale: BattleScale::Tiny,
            ..MatchRules::default()
        };
        let mut s0 = PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        let mut s1 = PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1);
        s1.active = true;
        let mut world = SimWorld::new_multiplayer_battle(
            &map,
            PlayerId(0),
            deu,
            rus,
            rules,
            &[s0, s1],
        );

        let snap = world.capture_net_snapshot(1.0);
        let compressed = compress_snapshot(&snap).expect("compress snapshot");
        let decoded = decompress_snapshot(&compressed).expect("decompress snapshot");
        assert_eq!(decoded.tick_seq, snap.tick_seq);
        assert_eq!(decoded.units.len(), snap.units.len());
        assert_eq!(decoded.players.len(), snap.players.len());

        let mut buf = Vec::new();
        write_frame(
            &mut buf,
            &ClientToHost::Hello {
                protocol_version: PROTOCOL_VERSION,
                player_name: "Tester".to_string(),
            },
        )
        .unwrap();
        write_frame(
            &mut buf,
            &HostToClient::WorldSnapshot {
                compressed_bincode: compressed,
            },
        )
        .unwrap();
        let mut cur = Cursor::new(buf);
        let m1: ClientToHost = read_frame(&mut cur).unwrap();
        assert!(matches!(m1, ClientToHost::Hello { protocol_version: PROTOCOL_VERSION, .. }));
        let m2: HostToClient = read_frame(&mut cur).unwrap();
        match m2 {
            HostToClient::WorldSnapshot { compressed_bincode } => {
                let s2 = decompress_snapshot(&compressed_bincode).unwrap();
                assert_eq!(s2.units.len(), snap.units.len());
            }
            other => panic!("unexpected frame: {other:?}"),
        }
    }

    #[test]
    fn lan_host_and_three_players_lobby_start_commands_and_snapshot_sync() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(302, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let host = LanHost::start("Test-LAN".to_string(), "Host".to_string(), 0, false).unwrap();
        // Clear default AI slot so the 3 human players (Host + 2 clients) form a pure 3-player FFA.
        host.set_slot_open(PlayerId(1));
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), host.local_port());

        let c1 = LanClient::connect(addr, "Spieler1".to_string()).unwrap();
        let c2 = LanClient::connect(addr, "Spieler2".to_string()).unwrap();

        let slot1 = wait_for(Duration::from_secs(3), || {
            c1.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::Connected { assigned_slot, .. } => Some(assigned_slot),
                _ => None,
            })
        });
        let slot2 = wait_for(Duration::from_secs(3), || {
            c2.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::Connected { assigned_slot, .. } => Some(assigned_slot),
                _ => None,
            })
        });
        assert_ne!(slot1, slot2);
        assert_ne!(slot1, PlayerId(0));
        assert_ne!(slot2, PlayerId(0));

        // Configure 3-player FFA rules + teams.
        let mut rules = MatchRules::default();
        rules.scale = BattleScale::Tiny;
        rules.enable_bp_economy = false;
        host.set_rules(rules.clone());
        assert!(c1.send(ClientToHost::UpdateMySlot {
            nation: NationId::Russia,
            team: 1,
            ready: true,
            roster: TeamRoster::empty(NationId::Russia),
            roster_name: "Ausgewogen".to_string(),
        }));
        assert!(c2.send(ClientToHost::UpdateMySlot {
            nation: NationId::Germany,
            team: 2,
            ready: true,
            roster: TeamRoster::empty(NationId::Germany),
            roster_name: "Ausgewogen".to_string(),
        }));
        assert!(c1.send(ClientToHost::SendChat("Hallo LAN!".to_string())));

        let _ = wait_for(Duration::from_secs(3), || {
            let st = host.lobby_state();
            let p1 = st.slots.iter().find(|s| s.id == slot1)?;
            let p2 = st.slots.iter().find(|s| s.id == slot2)?;
            if p1.ready && p2.ready && p1.team == 1 && p2.team == 2 && !st.chat.is_empty() {
                Some(())
            } else {
                None
            }
        });

        let (started_rules, started_slots) = host.start_match().expect("start 3-player FFA match");
        let m1 = wait_for(Duration::from_secs(3), || {
            c1.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::MatchStarted { rules, slots, local_slot } => {
                    Some((rules, slots, local_slot))
                }
                _ => None,
            })
        });
        let m2 = wait_for(Duration::from_secs(3), || {
            c2.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::MatchStarted { rules, slots, local_slot } => {
                    Some((rules, slots, local_slot))
                }
                _ => None,
            })
        });
        assert_eq!(m1.2, slot1);
        assert_eq!(m2.2, slot2);
        assert_eq!(m1.0.scale, started_rules.scale);
        assert_eq!(m2.1.iter().filter(|s| s.active).count(), 3);

        let mut host_sim = SimWorld::new_multiplayer_battle(
            &map,
            PlayerId(0),
            deu,
            rus,
            started_rules,
            &started_slots,
        );
        let u1 = host_sim.units.iter().find(|u| u.alive && u.owner == slot1).unwrap().id;
        let u2 = host_sim.units.iter().find(|u| u.alive && u.owner == slot2).unwrap().id;

        assert!(c1.send(ClientToHost::PlayerCmd(PlayerCommand::MoveFormation {
            unit_ids: vec![u1],
            target_xz: [1950.0, 2000.0],
            mode: OrderMoveMode::AttackMove,
            append: false,
            converge_on_point: false,
            formation: FormationKind::Line,
        })));
        assert!(c2.send(ClientToHost::PlayerCmd(PlayerCommand::MoveFormation {
            unit_ids: vec![u2],
            target_xz: [2150.0, 2050.0],
            mode: OrderMoveMode::Move,
            append: false,
            converge_on_point: true,
            formation: FormationKind::Wedge,
        })));

        let mut got_c1 = false;
        let mut got_c2 = false;
        let _ = wait_for(Duration::from_secs(3), || {
            for ev in host.drain_events() {
                if let HostEvent::PlayerCommandReceived { slot, cmd } = ev {
                    host_sim.apply_player_command(&map, &grid, slot, &cmd);
                    if slot == slot1 {
                        got_c1 = true;
                    } else if slot == slot2 {
                        got_c2 = true;
                    }
                }
            }
            if got_c1 && got_c2 { Some(()) } else { None }
        });

        let snap = host_sim.capture_net_snapshot(1.0);
        host.broadcast_snapshot(&snap);

        let s1 = wait_for(Duration::from_secs(3), || {
            c1.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::SnapshotReceived(s) => Some(s),
                _ => None,
            })
        });
        let s2 = wait_for(Duration::from_secs(3), || {
            c2.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::SnapshotReceived(s) => Some(s),
                _ => None,
            })
        });
        assert!(matches!(
            s1.units.iter().find(|u| u.id == u1).unwrap().order,
            UnitOrder::AttackMove { .. }
        ));
        assert!(matches!(
            s2.units.iter().find(|u| u.id == u2).unwrap().order,
            UnitOrder::MoveTo { .. }
        ));
    }

    #[test]
    fn lan_client_rapid_drop_and_async_connect_never_deadlock() {
        let host = LanHost::start("DropTest".to_string(), "Host".to_string(), 0, false).unwrap();
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), host.local_port());

        let t0 = Instant::now();
        for i in 0..8 {
            let cli = LanClient::connect(addr, format!("Rapid-{i}")).unwrap();
            let _ = wait_for(Duration::from_secs(2), || {
                cli.drain_events().into_iter().find_map(|ev| match ev {
                    ClientEvent::Connected { assigned_slot, .. } => Some(assigned_slot),
                    _ => None,
                })
            });
            drop(cli);
        }
        assert!(
            t0.elapsed() < Duration::from_secs(3),
            "Rapid LanClient connect/drop took too long: {:?}",
            t0.elapsed()
        );

        // Bind an ephemeral port, grab its port, and immediately close it so connect_async fails cleanly.
        let closed_port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let closed_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), closed_port);
        let t1 = Instant::now();
        let cli_async = LanClient::connect_async(closed_addr, "Ghost".to_string());
        assert!(
            t1.elapsed() < Duration::from_millis(200),
            "connect_async must return immediately without blocking"
        );
        let _ = wait_for(Duration::from_secs(5), || {
            cli_async.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::Disconnected(_) => Some(()),
                _ => None,
            })
        });
    }

    #[test]
    fn host_coalesces_stale_snapshots_and_preserves_control_messages() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(303, 4096.0, 65, 128, 10.0);

        let host = LanHost::start("Coalesce".to_string(), "Host".to_string(), 0, false).unwrap();
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), host.local_port());
        let c1 = LanClient::connect(addr, "Cli".to_string()).unwrap();
        let _ = wait_for(Duration::from_secs(2), || {
            c1.drain_events().into_iter().find_map(|ev| match ev {
                ClientEvent::Connected { .. } => Some(()),
                _ => None,
            })
        });

        let rules = MatchRules {
            scale: BattleScale::Tiny,
            ..MatchRules::default()
        };
        let mut s0 = PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        let mut s1 = PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1);
        s1.active = true;
        let mut world =
            SimWorld::new_multiplayer_battle(&map, PlayerId(0), deu, rus, rules, &[s0, s1]);

        let mut last_expected_tick = 0u64;
        for _ in 0..25 {
            let snap = world.capture_net_snapshot(1.0);
            last_expected_tick = snap.tick_seq;
            host.broadcast_snapshot(&snap);
        }
        host.end_match("Done".to_string());

        let mut got_end = false;
        let mut last_seen_tick = 0u64;
        let _ = wait_for(Duration::from_secs(4), || {
            for ev in c1.drain_events() {
                match ev {
                    ClientEvent::SnapshotReceived(s) => last_seen_tick = s.tick_seq,
                    ClientEvent::MatchEnded(r) if r == "Done" => got_end = true,
                    _ => {}
                }
            }
            if got_end && last_seen_tick == last_expected_tick {
                Some(())
            } else {
                None
            }
        });
        assert!(got_end);
        assert_eq!(last_seen_tick, last_expected_tick);
    }
}
