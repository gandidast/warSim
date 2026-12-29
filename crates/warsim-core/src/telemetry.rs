use crate::map::MapData;
use crate::nation::UnitRole;
use crate::sim::SimWorld;
use crate::sim_types::{BattleOutcome, MissionMode, PlayerId, UnitOrder};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum number of rotating automatic battle logs kept in the base log directory.
pub const MAX_AUTO_LOGS: usize = 5;
/// Interval between periodic state snapshots written during a battle.
pub const SNAPSHOT_INTERVAL_SEC: f32 = 15.0;

pub fn default_battle_log_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(local).join("WarSim").join("logs")
    } else {
        PathBuf::from("data").join("logs")
    }
}

pub fn saved_battle_log_dir(base_dir: &Path) -> PathBuf {
    base_dir.join("saved")
}

/// Pure-std UTC timestamp formatted as `YYYYMMDD_HHMMSS` (Howard Hinnant civil-from-days).
fn format_timestamp_compact() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0u64, |d| d.as_secs());
    let sec_of_day = secs % 86_400;
    let h = sec_of_day / 3_600;
    let m = (sec_of_day % 3_600) / 60;
    let s = sec_of_day % 60;

    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let mo = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}{mo:02}{d:02}_{h:02}{m:02}{s:02}")
}

fn format_mm_ss(sec: f32) -> String {
    let s = sec.max(0.0).round() as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn mode_slug(mode: MissionMode) -> &'static str {
    match mode {
        MissionMode::Conquest => "conquest",
        MissionMode::Annihilation => "battle",
        MissionMode::Defense => "defense",
        MissionMode::Assault => "assault",
    }
}

/// Deletes oldest `auto_*.log` files in `dir`, keeping only the newest `keep_max`.
/// Never touches `saved/` or files without the `auto_` prefix.
pub fn prune_old_auto_logs(dir: &Path, keep_max: usize) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut autos: Vec<(String, std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("auto_") || !name.ends_with(".log") {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH);
        autos.push((name.to_string(), mtime, path));
    }
    // Newest first by filename timestamp (lexicographic) and modified time as tie-breaker.
    autos.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, _, old_path) in autos.into_iter().skip(keep_max) {
        let _ = fs::remove_file(old_path);
    }
}

fn extract_weapon_from_kill(line: &str) -> Option<&str> {
    let marker = " via ";
    let idx = line.find(marker)?;
    let rest = &line[idx + marker.len()..];
    rest.split_whitespace().next()
}

pub struct BattleLogRecorder {
    base_dir: PathBuf,
    auto_path: PathBuf,
    saved_path: Option<PathBuf>,
    file: Option<BufWriter<File>>,
    next_snapshot_sec: f32,
    finalized: bool,
    kills_by_weapon: BTreeMap<String, u32>,
    max_stuck_seen: usize,
    snapshot_count: u32,
}

impl BattleLogRecorder {
    pub fn start_new(sim: &SimWorld, map: &MapData, base_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Log-Ordner {} konnte nicht erstellt werden: {e}", base_dir.display()))?;
        // Keep at most MAX_AUTO_LOGS - 1 old logs so the newly created one makes at most MAX_AUTO_LOGS.
        prune_old_auto_logs(&base_dir, MAX_AUTO_LOGS.saturating_sub(1));

        let ts = format_timestamp_compact();
        let slug = mode_slug(sim.mission_mode);
        let seed = map.seed;
        let mut candidate = base_dir.join(format!("auto_{ts}_{slug}_s{seed}.log"));
        let mut suffix = 2u32;
        while candidate.exists() && suffix < 100 {
            candidate = base_dir.join(format!("auto_{ts}_{slug}_s{seed}_{suffix}.log"));
            suffix += 1;
        }
        let f = File::create(&candidate)
            .map_err(|e| format!("Log-Datei {} konnte nicht angelegt werden: {e}", candidate.display()))?;
        let mut rec = Self {
            base_dir,
            auto_path: candidate,
            saved_path: None,
            file: Some(BufWriter::new(f)),
            next_snapshot_sec: SNAPSHOT_INTERVAL_SEC,
            finalized: false,
            kills_by_weapon: BTreeMap::new(),
            max_stuck_seen: 0,
            snapshot_count: 0,
        };
        rec.write_header(sim, map);
        rec.write_snapshot(sim);
        rec.flush();
        Ok(rec)
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn auto_path(&self) -> &Path {
        &self.auto_path
    }

    pub fn is_saved(&self) -> bool {
        self.saved_path.is_some()
    }

    pub fn tick_if_due(&mut self, sim: &mut SimWorld, _map: &MapData) {
        if self.finalized {
            return;
        }
        let snap_due = sim.sim_time_sec >= self.next_snapshot_sec;
        let flush_events = snap_due || sim.telemetry_events.len() >= 64;
        if !flush_events {
            return;
        }
        self.drain_events(sim);
        if snap_due {
            self.write_snapshot(sim);
            self.next_snapshot_sec = sim.sim_time_sec + SNAPSHOT_INTERVAL_SEC;
        }
        self.flush();
    }

    pub fn finalize(&mut self, sim: &mut SimWorld, _map: &MapData) {
        if self.finalized {
            return;
        }
        self.finalized = true;
        self.drain_events(sim);
        self.write_snapshot(sim);
        self.write_summary(sim);
        self.flush();
    }

    pub fn save_permanent(&mut self, sim: &mut SimWorld, _map: &MapData) -> Result<PathBuf, String> {
        self.drain_events(sim);
        if !self.finalized {
            self.write_snapshot(sim);
        }
        self.flush();

        let saved_dir = saved_battle_log_dir(&self.base_dir);
        fs::create_dir_all(&saved_dir)
            .map_err(|e| format!("Saved-Ordner {} fehlgeschlagen: {e}", saved_dir.display()))?;
        let dest = if let Some(ref existing) = self.saved_path {
            existing.clone()
        } else {
            let fname = self
                .auto_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("battle.log");
            let saved_name = if let Some(rest) = fname.strip_prefix("auto_") {
                format!("saved_{rest}")
            } else {
                format!("saved_{fname}")
            };
            saved_dir.join(saved_name)
        };
        fs::copy(&self.auto_path, &dest)
            .map_err(|e| format!("Log konnte nicht nach {} kopiert werden: {e}", dest.display()))?;
        self.saved_path = Some(dest.clone());
        Ok(dest)
    }

    fn write_line(&mut self, line: &str) {
        if let Some(w) = self.file.as_mut() {
            let _ = writeln!(w, "{line}");
        }
    }

    fn flush(&mut self) {
        if let Some(w) = self.file.as_mut() {
            let _ = w.flush();
        }
    }

    fn drain_events(&mut self, sim: &mut SimWorld) {
        if sim.telemetry_events.is_empty() {
            return;
        }
        let events = std::mem::take(&mut sim.telemetry_events);
        for ev in events {
            if ev.contains("] KILL ") {
                let key = if ev.contains("] KILL Mine ") {
                    "Mine".to_string()
                } else {
                    extract_weapon_from_kill(&ev).unwrap_or("Unknown").to_string()
                };
                *self.kills_by_weapon.entry(key).or_insert(0) += 1;
            }
            self.write_line(&ev);
        }
    }

    fn write_header(&mut self, sim: &SimWorld, map: &MapData) {
        self.write_line(&format!(
            "=== WarSim v{} Battle Telemetry Log ===",
            env!("CARGO_PKG_VERSION")
        ));
        self.write_line(&format!(
            "Mode={:?} Scale={:?} MapType={:?} Biome={:?} Size={}m Seed={} MultiSlot={} LiveEcon={} FoW={} VP_Limit={:.0} Duration={:.0}s Weather={:?}",
            sim.mission_mode,
            sim.battle_scale,
            map.map_type,
            map.biome,
            map.size_m.round() as i32,
            map.seed,
            sim.is_multiplayer,
            sim.uses_live_economy,
            sim.fog_of_war_enabled,
            sim.vp_limit,
            sim.match_duration_sec,
            sim.weather_pref,
        ));
        if sim.is_multiplayer && !sim.players.is_empty() {
            for p in &sim.players {
                let role = if p.is_ai {
                    format!("KI:{}", p.ai_difficulty.label_de())
                } else {
                    "Mensch".to_string()
                };
                self.write_line(&format!(
                    "Slot P{}: {} ({}) Team={} {} StartBP={:.0}",
                    p.id.0,
                    p.name,
                    p.nation.short_code(),
                    p.team + 1,
                    role,
                    p.cp,
                ));
            }
        } else {
            let s0 = sim.side_nations[0];
            let s1 = sim.side_nations[1];
            let r0 = if sim.ai_enabled_deu {
                format!("KI:{}", sim.ai_difficulty.label_de())
            } else {
                "Mensch".to_string()
            };
            let r1 = if sim.ai_enabled_rus {
                format!("KI:{}", sim.ai_difficulty.label_de())
            } else {
                "Mensch".to_string()
            };
            self.write_line(&format!(
                "Slot P0: {} ({}) Team=1 {} StartBP={:.0}",
                s0.label_de(),
                s0.short_code(),
                r0,
                sim.cp_deu,
            ));
            self.write_line(&format!(
                "Slot P1: {} ({}) Team=2 {} StartBP={:.0}",
                s1.label_de(),
                s1.short_code(),
                r1,
                sim.cp_rus,
            ));
        }
        self.write_line("------------------------------------------------------------");
    }

    fn write_snapshot(&mut self, sim: &SimWorld) {
        self.snapshot_count += 1;
        let ts = format_mm_ss(sim.sim_time_sec);

        if !sim.zones.is_empty() {
            let mut z_parts = Vec::with_capacity(sim.zones.len());
            for z in &sim.zones {
                let owner_lbl = if sim.is_multiplayer {
                    z.owner_team
                        .map_or_else(|| "Neu".to_string(), |t| format!("T{}", t + 1))
                } else {
                    z.owner
                        .map_or_else(|| "Neu".to_string(), |n| n.short_code().to_string())
                };
                let pct = (z.capture_strength * 100.0).round() as i32;
                let cont = if z.contested { "*" } else { "" };
                z_parts.push(format!("{}={owner_lbl}({pct}%){cont}", z.name));
            }
            self.write_line(&format!("[t={ts}] ZONES: {}", z_parts.join(" | ")));
        }

        let mut total_stuck = 0usize;
        let use_players = sim.is_multiplayer && !sim.players.is_empty();
        if use_players {
            for p in &sim.players {
                let line = self.format_player_snapshot(
                    sim,
                    &ts,
                    p.id,
                    &p.name,
                    p.nation.short_code(),
                    p.team,
                    p.is_ai,
                    p.ai_difficulty.label_de(),
                    p.cp,
                    p.cp_income_per_sec,
                    sim.team_vp.get(p.team as usize).copied().unwrap_or(0.0),
                    sim.strength_pct_for_player(p.id),
                    p.kills,
                    p.losses,
                    &p.tech,
                    true,
                    &mut total_stuck,
                );
                self.write_line(&line);
            }
        } else {
            for idx in 0..2usize {
                let nat = sim.side_nations[idx];
                let pid = PlayerId(idx as u8);
                let is_ai = if idx == 0 {
                    sim.ai_enabled_deu
                } else {
                    sim.ai_enabled_rus
                };
                let cp = sim.cp_for(nat);
                let inc = sim.cp_income_for(nat);
                let vp = if idx == 0 { sim.vp_deu } else { sim.vp_rus };
                let str_pct = sim.strength_pct(nat);
                let (kills, losses) = if idx == 0 {
                    (sim.stats.kills_deu, sim.stats.losses_deu)
                } else {
                    (sim.stats.kills_rus, sim.stats.losses_rus)
                };
                let tech = sim.tech_for(nat);
                let line = self.format_player_snapshot(
                    sim,
                    &ts,
                    pid,
                    nat.label_de(),
                    nat.short_code(),
                    idx as u8,
                    is_ai,
                    sim.ai_difficulty.label_de(),
                    cp,
                    inc,
                    vp,
                    str_pct,
                    kills,
                    losses,
                    tech,
                    false,
                    &mut total_stuck,
                );
                self.write_line(&line);
            }
        }
        if total_stuck > self.max_stuck_seen {
            self.max_stuck_seen = total_stuck;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn format_player_snapshot(
        &self,
        sim: &SimWorld,
        ts: &str,
        pid: PlayerId,
        name: &str,
        nat_code: &str,
        team: u8,
        is_ai: bool,
        diff_label: &str,
        cp: f32,
        inc: f32,
        vp: f32,
        str_pct: f32,
        kills: u32,
        losses: u32,
        tech: &crate::sim_types::TechTreeState,
        by_owner: bool,
        total_stuck: &mut usize,
    ) -> String {
        let mut alive = 0usize;
        let (mut mbt, mut ifv, mut inf, mut rec, mut atgm, mut aa, mut arty, mut log_n, mut heli, mut jet) =
            (0usize, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let (mut o_atk, mut o_mov, mut o_idl, mut o_rev, mut o_stuck) = (0usize, 0, 0, 0, 0);
        let mut spotted_enemies = 0usize;

        for u in &sim.units {
            if !u.alive {
                continue;
            }
            let mine = if by_owner {
                u.owner == pid
            } else {
                u.nation.short_code() == nat_code
            };
            if mine {
                alive += 1;
                match u.archetype.role {
                    UnitRole::MainBattleTank => mbt += 1,
                    UnitRole::InfantryFightingVehicle => ifv += 1,
                    UnitRole::LineInfantry => inf += 1,
                    UnitRole::Recon => rec += 1,
                    UnitRole::AtgmTeam => atgm += 1,
                    UnitRole::AirDefense => aa += 1,
                    UnitRole::SelfPropelledArtillery => arty += 1,
                    UnitRole::Logistics => log_n += 1,
                    UnitRole::AttackHelicopter | UnitRole::TransportHelicopter => heli += 1,
                    UnitRole::StrikeAircraft | UnitRole::InterceptorAircraft => jet += 1,
                    _ => {}
                }
                if !u.is_embarked() {
                    match u.order {
                        UnitOrder::Idle => o_idl += 1,
                        UnitOrder::ReverseTo { .. } => o_rev += 1,
                        UnitOrder::AttackMove { .. }
                        | UnitOrder::AttackTarget { .. }
                        | UnitOrder::FirePosition { .. } => o_atk += 1,
                        UnitOrder::MoveTo { .. }
                        | UnitOrder::GarrisonBuilding { .. }
                        | UnitOrder::MountTransport { .. }
                        | UnitOrder::LayMinefield { .. }
                        | UnitOrder::DeployBridge { .. }
                        | UnitOrder::AirPatrol { .. } => o_mov += 1,
                    }
                    if u.stuck_timer >= 2.0 {
                        o_stuck += 1;
                    }
                }
            } else if !u.is_embarked() {
                let seen = if by_owner {
                    sim.are_enemies(pid, u.owner) && sim.is_unit_visible_to(u, pid)
                } else {
                    u.is_spotted_for(sim.side_nations[pid.0 as usize % 2], sim.player_nation)
                };
                if seen {
                    spotted_enemies += 1;
                }
            }
        }
        *total_stuck += o_stuck;

        let role_tag = if is_ai {
            format!("KI:{diff_label}")
        } else {
            "Mensch".to_string()
        };
        let tech_tags: Vec<&str> = tech.unlocked.iter().map(|t| t.short_tag_de()).collect();
        let mut s = format!(
            "[t={ts}] P{} {}({},T{},{}): BP={:.0}(+{:.1}/s) SP={:.0} Str={:.0}% K/L={}/{} Units={}(MBT:{mbt} IFV:{ifv} INF:{inf} REC:{rec} ATGM:{atgm} AA:{aa} ARTY:{arty} LOG:{log_n} HELI:{heli} JET:{jet}) Orders(Atk:{o_atk} Mov:{o_mov} Idl:{o_idl} Rev:{o_rev} Stuck:{o_stuck}) Tech=[{}]",
            pid.0,
            name,
            nat_code,
            team + 1,
            role_tag,
            cp,
            inc,
            vp,
            str_pct,
            kills,
            losses,
            alive,
            tech_tags.join(","),
        );
        if is_ai {
            let brain = sim.ai_brain_snapshot(pid.0 as usize);
            let obj_s = brain
                .main_objective
                .map_or_else(|| "none".to_string(), |p| format!("[{},{}]", p[0].round() as i32, p[1].round() as i32));
            let flk_s = brain
                .flank_objective
                .map_or_else(|| "none".to_string(), |p| format!("[{},{}]", p[0].round() as i32, p[1].round() as i32));
            let blob_s = if brain.blob_detected { "Y" } else { "N" };
            s.push_str(&format!(
                " AI(wave={}@{:.0}s obj={obj_s} flk={flk_s} spot={spotted_enemies} mem={} blob={blob_s} rep={})",
                brain.wave_label,
                brain.wave_age_sec,
                brain.remembered_count,
                brain.retreating_count,
            ));
        }
        s
    }

    fn write_summary(&mut self, sim: &SimWorld) {
        self.write_line("============================================================");
        self.write_line("=== END SUMMARY ===");
        let outcome_s = match &sim.outcome {
            BattleOutcome::Victory(n) => format!("Victory({})", n.short_code()),
            BattleOutcome::TeamVictory { team, label } => format!("TeamVictory(T{}: {label})", team + 1),
            BattleOutcome::Draw => "Draw".to_string(),
            BattleOutcome::Ongoing => "Ongoing/Aborted".to_string(),
        };
        self.write_line(&format!(
            "Outcome={outcome_s} Duration={} ShotsFired={} Snapshots={} MaxStuckSeen={}",
            format_mm_ss(sim.sim_time_sec),
            sim.stats.shots_fired,
            self.snapshot_count,
            self.max_stuck_seen,
        ));
        if !self.kills_by_weapon.is_empty() {
            let parts: Vec<String> = self
                .kills_by_weapon
                .iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect();
            self.write_line(&format!("KillsByWeapon: {}", parts.join(" ")));
        }
        if !sim.combat_log.is_empty() {
            self.write_line("LastCombatLog:");
            let start = sim.combat_log.len().saturating_sub(12);
            for entry in &sim.combat_log[start..] {
                self.write_line(&format!("  [t={}] {}", format_mm_ss(entry.time_sec), entry.text));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::los::BuildingGrid;
    use crate::nation::{NationCatalog, NationId};
    use crate::sim_types::{AiDifficulty, BattleScale, MatchRules, PlayerSlotConfig};

    #[test]
    fn auto_log_rotation_keeps_at_most_five_and_preserves_saved() {
        let dir = std::env::temp_dir().join(format!(
            "warsim_log_rot_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let saved = saved_battle_log_dir(&dir);
        fs::create_dir_all(&saved).unwrap();

        for i in 0..8 {
            let p = dir.join(format!("auto_20261229_12000{i}_conquest_s1.log"));
            fs::write(p, format!("log {i}")).unwrap();
        }
        let s1 = saved.join("saved_20261229_110000_conquest_s1.log");
        let s2 = saved.join("saved_20261229_110001_battle_s2.log");
        fs::write(&s1, "keep 1").unwrap();
        fs::write(&s2, "keep 2").unwrap();

        prune_old_auto_logs(&dir, MAX_AUTO_LOGS);

        let mut remaining: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.is_file() {
                    p.file_name().and_then(|n| n.to_str()).map(|s| s.to_string())
                } else {
                    None
                }
            })
            .collect();
        remaining.sort();
        assert_eq!(remaining.len(), 5, "expected 5 auto logs, got {remaining:?}");
        assert_eq!(
            remaining[0],
            "auto_20261229_120003_conquest_s1.log"
        );
        assert_eq!(
            remaining[4],
            "auto_20261229_120007_conquest_s1.log"
        );
        assert!(s1.exists() && s2.exists(), "saved logs must never be pruned");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn battle_log_recorder_captures_snapshots_ai_brain_events_and_permanent_save() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = NationCatalog::load_from_dir(&base).expect("5 nations");
        let map = MapData::flat(812, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let rules = MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Conquest,
            enable_bp_economy: true,
            ..Default::default()
        };
        let mut s0 = PlayerSlotConfig::empty(PlayerId(0), NationId::Britain, 0);
        s0.active = true;
        s0.is_ai = false;
        let mut s1 = PlayerSlotConfig::empty(PlayerId(1), NationId::Germany, 1);
        s1.active = true;
        s1.is_ai = true;
        s1.ai_difficulty = AiDifficulty::Hardcore;
        let mut s2 = PlayerSlotConfig::empty(PlayerId(2), NationId::France, 2);
        s2.active = true;
        s2.is_ai = true;
        s2.ai_difficulty = AiDifficulty::Hardcore;

        let dir = std::env::temp_dir().join(format!(
            "warsim_log_rec_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        let mut w = SimWorld::new_multiplayer_battle_full(&map, PlayerId(0), nations, rules, &[s0, s1, s2]);
        let mut rec = BattleLogRecorder::start_new(&w, &map, dir.clone()).expect("start logger");
        for _ in 0..200 {
            w.step(0.1, &map, &grid); // 20 s
            rec.tick_if_due(&mut w, &map);
        }
        let saved_path = rec.save_permanent(&mut w, &map).expect("save permanent");
        rec.finalize(&mut w, &map);

        let text = fs::read_to_string(rec.auto_path()).expect("read auto log");
        assert!(text.contains("WarSim"), "header missing");
        assert!(text.contains("Conquest"), "mode missing");
        assert!(text.contains("Hardcore"), "difficulty missing");
        assert!(text.contains("ZONES:"), "zone snapshot missing");
        assert!(text.contains("Units="), "unit snapshot missing");
        assert!(text.contains("Orders("), "orders snapshot missing");
        assert!(text.contains("AI(wave="), "AI brain snapshot missing");
        assert!(text.contains("=== END SUMMARY ==="), "end summary missing");
        assert!(saved_path.exists() && fs::read_to_string(&saved_path).unwrap().contains("ZONES:"));

        // Start 6 more recorders -> total auto_*.log must stay capped at MAX_AUTO_LOGS (5), saved log preserved.
        for i in 0..6 {
            let mut r = BattleLogRecorder::start_new(&w, &map, dir.clone()).expect("rotate logger");
            r.write_line(&format!("marker {i}"));
            r.flush();
        }
        let auto_count = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| {
                e.path()
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("auto_") && n.ends_with(".log"))
            })
            .count();
        assert_eq!(auto_count, MAX_AUTO_LOGS, "auto logs must cap at {MAX_AUTO_LOGS}");
        assert!(saved_path.exists(), "saved log must survive auto-log rotation");

        let _ = fs::remove_dir_all(&dir);
    }
}
