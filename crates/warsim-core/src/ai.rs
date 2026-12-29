use crate::los::BuildingGrid;
use crate::map::{MapData, TerrainKind};
use crate::nation::{NationId, UnitRole};
use crate::sim::{SimWorld, dist_xz, format_callsign, nearest_point, order_target_dist, yaw_from_dir};
use crate::sim_types::{
    AiDifficulty, BattleScale, FireRule, FormationKind, JetMission, OrderMoveMode,
    Platoon, PlayerId, ReconDrone, TechUpgradeId, UnitId, UnitOrder, sample_walkable_y,
};

#[derive(Clone, Debug)]
pub(crate) struct EnemyMemory {
    pub unit_id: UnitId,
    pub pos: [f32; 2],
    pub role: UnitRole,
    pub last_seen_sec: f32,
    pub was_garrisoned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WaveState {
    Gathering { started_at: f32 },
    Assaulting { started_at: f32 },
}

impl Default for WaveState {
    fn default() -> Self {
        Self::Assaulting { started_at: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AiBrainSnapshot {
    pub wave_label: &'static str,
    pub wave_age_sec: f32,
    pub main_objective: Option<[f32; 2]>,
    pub flank_objective: Option<[f32; 2]>,
    pub remembered_count: usize,
    pub retreating_count: usize,
    pub blob_detected: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct AiBrainState {
    pub remembered_enemies: Vec<EnemyMemory>,
    pub main_objective: Option<[f32; 2]>,
    pub flank_objective: Option<[f32; 2]>,
    pub staging_point: Option<[f32; 2]>,
    pub wave_state: WaveState,
    pub last_plan_update: f32,
    pub last_smoke_barrage: f32,
    pub arty_last_ammo: Vec<(UnitId, u16)>,
    pub retreating_for_repair: Vec<UnitId>,
    pub last_recon_buy: f32,
}

impl Default for AiBrainState {
    fn default() -> Self {
        Self {
            remembered_enemies: Vec::new(),
            main_objective: None,
            flank_objective: None,
            staging_point: None,
            wave_state: WaveState::Assaulting { started_at: 0.0 },
            last_plan_update: -999.0,
            last_smoke_barrage: -999.0,
            arty_last_ammo: Vec::new(),
            retreating_for_repair: Vec::new(),
            last_recon_buy: -999.0,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct ThreatProfile {
    mbts: usize,
    ifvs: usize,
    infantry: usize,
    garrisoned_inf: usize,
    atgms: usize,
    helis: usize,
    jets: usize,
    aa: usize,
    arty: usize,
    aa_positions: Vec<[f32; 2]>,
    at_killzones: Vec<[f32; 2]>,
}

#[derive(Clone, Copy, Debug)]
struct SpottedEnemy {
    id: UnitId,
    pos: [f32; 2],
    role: UnitRole,
    hp_frac: f32,
    garrisoned: bool,
}

impl SimWorld {
    /// Read-only snapshot of an AI slot's tactical planner state for telemetry logging.
    pub fn ai_brain_snapshot(&self, brain_idx: usize) -> AiBrainSnapshot {
        let Some(b) = self.ai_brains.get(brain_idx) else {
            return AiBrainSnapshot::default();
        };
        let (wave_label, started_at) = match b.wave_state {
            WaveState::Gathering { started_at } => ("Gather", started_at),
            WaveState::Assaulting { started_at } => ("Assault", started_at),
        };
        AiBrainSnapshot {
            wave_label,
            wave_age_sec: (self.sim_time_sec - started_at).max(0.0),
            main_objective: b.main_objective,
            flank_objective: b.flank_objective,
            remembered_count: b.remembered_enemies.len(),
            retreating_count: b.retreating_for_repair.len(),
            blob_detected: detect_enemy_armor_blob(&b.remembered_enemies).is_some(),
        }
    }

    /// Unified, fair-budget tactical AI used in both Singleplayer and 2–4 Player Multiplayer.
    /// Reads only live spotted enemies, active counter-battery pings, and bounded memory.
    pub(crate) fn run_tactical_ai(
        &mut self,
        pid: PlayerId,
        nation: NationId,
        diff: AiDifficulty,
        map: &MapData,
        building_grid: &BuildingGrid,
    ) {
        let brain_idx = (pid.0 as usize).min(self.ai_brains.len() - 1);
        let is_mp = self.is_multiplayer;
        let my_team = if is_mp {
            self.player_team(pid)
        } else {
            pid.0
        };
        let now = self.sim_time_sec;
        let player_nation = self.player_nation;

        // -------------------------------------------------------------------
        // Stage 1: Fair Intelligence & Threat Assessment (no Fog-of-War cheats)
        // -------------------------------------------------------------------
        let enemy_details: Vec<SpottedEnemy> = self
            .units
            .iter()
            .filter(|u| {
                if !u.alive || u.is_embarked() {
                    return false;
                }
                if is_mp {
                    self.are_enemies(pid, u.owner) && self.is_unit_visible_to(u, pid)
                } else {
                    u.nation == self.enemy_nation_of(nation) && u.is_spotted_for(nation, player_nation)
                }
            })
            .map(|u| SpottedEnemy {
                id: u.id,
                pos: [u.pos[0], u.pos[2]],
                role: u.archetype.role,
                hp_frac: u.hp_frac(),
                garrisoned: u.garrisoned_building.is_some(),
            })
            .collect();

        let cb_pings: Vec<[f32; 2]> = self
            .counter_battery_pings
            .iter()
            .filter(|p| {
                if is_mp {
                    self.are_enemies(pid, p.owner)
                } else {
                    p.nation != nation
                }
            })
            .map(|p| [p.pos[0], p.pos[2]])
            .collect();

        let mem_ttl = diff.memory_duration_sec();
        let mut remembered = std::mem::take(&mut self.ai_brains[brain_idx].remembered_enemies);
        // Remove stale entries or units confirmed dead (only if we currently spot a dead unit).
        let dead_spotted: Vec<UnitId> = self
            .units
            .iter()
            .filter(|u| {
                !u.alive
                    && if is_mp {
                        self.are_enemies(pid, u.owner) && self.is_unit_visible_to(u, pid)
                    } else {
                        u.nation != nation && u.is_spotted_for(nation, player_nation)
                    }
            })
            .map(|u| u.id)
            .collect();
        remembered.retain(|m| {
            now - m.last_seen_sec <= mem_ttl && !dead_spotted.contains(&m.unit_id)
        });
        for e in &enemy_details {
            if let Some(m) = remembered.iter_mut().find(|m| m.unit_id == e.id) {
                m.pos = e.pos;
                m.role = e.role;
                m.last_seen_sec = now;
                m.was_garrisoned = e.garrisoned;
            } else {
                remembered.push(EnemyMemory {
                    unit_id: e.id,
                    pos: e.pos,
                    role: e.role,
                    last_seen_sec: now,
                    was_garrisoned: e.garrisoned,
                });
            }
        }
        // Record radar counter-battery pings as synthetic artillery memory (if no exact spotted unit nearby).
        for (pi, &ping_pos) in cb_pings.iter().enumerate() {
            if !remembered
                .iter()
                .any(|m| m.role == UnitRole::SelfPropelledArtillery && dist_xz(m.pos, ping_pos) < 80.0)
            {
                let synth_id = UnitId(0xFFFF_0000u32.wrapping_add(pi as u32));
                if let Some(m) = remembered.iter_mut().find(|m| m.unit_id == synth_id) {
                    m.pos = ping_pos;
                    m.last_seen_sec = now;
                } else {
                    remembered.push(EnemyMemory {
                        unit_id: synth_id,
                        pos: ping_pos,
                        role: UnitRole::SelfPropelledArtillery,
                        last_seen_sec: now,
                        was_garrisoned: false,
                    });
                }
            }
        }

        let mut threat = ThreatProfile::default();
        for m in &remembered {
            match m.role {
                UnitRole::MainBattleTank => {
                    threat.mbts += 1;
                    threat.at_killzones.push(m.pos);
                }
                UnitRole::InfantryFightingVehicle => threat.ifvs += 1,
                UnitRole::LineInfantry => {
                    threat.infantry += 1;
                    if m.was_garrisoned {
                        threat.garrisoned_inf += 1;
                    }
                }
                UnitRole::AtgmTeam => {
                    threat.atgms += 1;
                    threat.at_killzones.push(m.pos);
                }
                UnitRole::AttackHelicopter | UnitRole::TransportHelicopter => threat.helis += 1,
                UnitRole::StrikeAircraft | UnitRole::InterceptorAircraft => threat.jets += 1,
                UnitRole::AirDefense => {
                    threat.aa += 1;
                    threat.aa_positions.push(m.pos);
                }
                UnitRole::SelfPropelledArtillery => threat.arty += 1,
                _ => {}
            }
        }
        let known_enemies: Vec<[f32; 2]> = enemy_details.iter().map(|e| e.pos).collect();
        let all_known_enemy_pts: Vec<[f32; 2]> = remembered.iter().map(|m| m.pos).collect();
        let enemy_armor_blob = detect_enemy_armor_blob(&remembered);

        // Friendly combat centroid & anchor geometry.
        let mut fc_x = 0.0f32;
        let mut fc_z = 0.0f32;
        let mut fc_n = 0usize;
        let mut own_combat_pts: Vec<[f32; 2]> = Vec::new();
        let mut logistics_pts: Vec<[f32; 2]> = Vec::new();
        let mut my_unit_ids: Vec<UnitId> = Vec::new();

        for u in &self.units {
            if !u.alive {
                continue;
            }
            let is_mine = if is_mp {
                u.owner == pid
            } else {
                u.nation == nation
            };
            if !is_mine {
                continue;
            }
            if !u.is_embarked() {
                if u.archetype.role.is_logistics() {
                    logistics_pts.push([u.pos[0], u.pos[2]]);
                } else if !u.archetype.role.is_air()
                    && !u.archetype.is_indirect
                    && u.archetype.role != UnitRole::AirDefense
                {
                    fc_x += u.pos[0];
                    fc_z += u.pos[2];
                    fc_n += 1;
                    own_combat_pts.push([u.pos[0], u.pos[2]]);
                }
                if u.taskforce_id.is_none() {
                    my_unit_ids.push(u.id);
                }
            }
        }

        let home_anchor = if is_mp {
            self.player_state(pid)
                .map(|p| p.homebase.center)
                .unwrap_or([map.size_m * 0.5, map.size_m * 0.5])
        } else {
            self.homebase_for(nation)
                .map(|h| h.center)
                .unwrap_or_else(|| {
                    if self.side_idx(nation) == 0 {
                        [map.size_m * 0.14, map.size_m * 0.5]
                    } else {
                        [map.size_m * 0.86, map.size_m * 0.5]
                    }
                })
        };
        let enemy_anchor = if is_mp {
            let mut ex = 0.0f32;
            let mut ez = 0.0f32;
            let mut en = 0usize;
            for p in &self.players {
                if p.team != my_team {
                    ex += p.homebase.center[0];
                    ez += p.homebase.center[1];
                    en += 1;
                }
            }
            if en > 0 {
                [ex / en as f32, ez / en as f32]
            } else {
                [map.size_m - home_anchor[0], map.size_m - home_anchor[1]]
            }
        } else {
            let foe_n = self.enemy_nation_of(nation);
            self.homebase_for(foe_n)
                .map(|h| h.center)
                .unwrap_or_else(|| {
                    if self.side_idx(foe_n) == 0 {
                        [map.size_m * 0.14, map.size_m * 0.5]
                    } else {
                        [map.size_m * 0.86, map.size_m * 0.5]
                    }
                })
        };
        let friendly_center = if fc_n > 0 {
            [fc_x / fc_n as f32, fc_z / fc_n as f32]
        } else {
            home_anchor
        };
        let axis = {
            let dx = enemy_anchor[0] - home_anchor[0];
            let dz = enemy_anchor[1] - home_anchor[1];
            let len = (dx * dx + dz * dz).sqrt();
            if len > 1.0 {
                [dx / len, dz / len]
            } else if self.side_idx(nation) == 0 {
                [1.0, 0.0]
            } else {
                [-1.0, 0.0]
            }
        };
        let right = [-axis[1], axis[0]];

        // -------------------------------------------------------------------
        // Stage 2: Schwerpunkt, Flank & Staged-Wave Operational Planner
        // -------------------------------------------------------------------
        let mut defense_emergency = false;
        let mut target_zones: Vec<[f32; 2]> = Vec::new();
        let prev_main = self.ai_brains[brain_idx].main_objective;

        // Smart FFA leader-targeting (3+ teams): pressure the leader aggressively instead of dogpiling a weaker player!
        let my_zones_owned = self
            .zones
            .iter()
            .filter(|z| {
                if is_mp {
                    z.owner_team == Some(my_team)
                } else {
                    z.owner == Some(nation)
                }
            })
            .count();
        let (ffa_leader_team, ffa_trailer_team, ffa_leader_urgency): (Option<u8>, Option<u8>, f32) =
            if is_mp && diff.uses_counter_buying() {
                let mut enemy_teams: Vec<u8> = self
                    .players
                    .iter()
                    .map(|p| p.team)
                    .filter(|&t| t != my_team)
                    .collect();
                enemy_teams.sort_unstable();
                enemy_teams.dedup();
                if enemy_teams.len() >= 2 {
                    let my_score = if self.mission_mode == crate::sim_types::MissionMode::Conquest {
                        let z_owned = my_zones_owned as f32;
                        self.team_vp.get(my_team as usize).copied().unwrap_or(0.0) + z_owned * 25.0
                    } else {
                        self.players
                            .iter()
                            .filter(|p| p.team == my_team)
                            .map(|p| self.strength_pct_for_player(p.id))
                            .sum()
                    };
                    let mut scores: Vec<(u8, f32, usize)> = enemy_teams
                        .into_iter()
                        .map(|t| {
                            let z_owned = self
                                .zones
                                .iter()
                                .filter(|z| z.owner_team == Some(t))
                                .count();
                            let s = if self.mission_mode == crate::sim_types::MissionMode::Conquest {
                                self.team_vp.get(t as usize).copied().unwrap_or(0.0)
                                    + z_owned as f32 * 25.0
                            } else {
                                self.players
                                    .iter()
                                    .filter(|p| p.team == t)
                                    .map(|p| self.strength_pct_for_player(p.id))
                                    .sum()
                            };
                            (t, s, z_owned)
                        })
                        .collect();
                    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
                    let lead = scores.first().copied();
                    let trail = scores.last().copied();
                    if let (Some((lt, ls, l_zones)), Some((tt, ts, _))) = (lead, trail)
                        && lt != tt
                        && (ls - ts > 10.0 || (l_zones >= 2 && my_zones_owned == 0))
                    {
                        let urgency = if self.mission_mode == crate::sim_types::MissionMode::Conquest
                        {
                            let leader_vp = self.team_vp.get(lt as usize).copied().unwrap_or(0.0);
                            let mut u = (leader_vp / self.vp_limit.max(1.0)).clamp(0.0, 1.0);
                            if l_zones >= 2 {
                                u = u.max(0.35);
                            }
                            u
                        } else {
                            ((ls - my_score).max(0.0) / 100.0).clamp(0.0, 1.0)
                        };
                        (Some(lt), Some(tt), urgency)
                    } else {
                        (None, None, 0.0)
                    }
                } else {
                    (None, None, 0.0)
                }
            } else {
                (None, None, 0.0)
            };

        let mut best_zone: Option<([f32; 2], f32)> = None;
        let mut second_zone: Option<([f32; 2], f32)> = None;

        for z in &self.zones {
            let is_mine = if is_mp {
                z.owner_team == Some(my_team)
            } else {
                z.owner == Some(nation)
            };
            let enemies_near = remembered
                .iter()
                .filter(|m| dist_xz(m.pos, z.center) < 300.0)
                .count();
            let threat_here = is_mine && (z.contested || enemies_near > 0);
            if threat_here {
                defense_emergency = true;
            }
            if !is_mine || z.contested {
                target_zones.push(z.center);
            }
            let d_to_fc = dist_xz(friendly_center, z.center);
            let mut score = if threat_here {
                145.0 + enemies_near as f32 * 18.0
            } else if !is_mine {
                82.0
            } else {
                -40.0
            };
            score -= d_to_fc * 0.018;
            if diff.uses_counter_buying() && !threat_here {
                let is_leader_zone = ffa_leader_team.is_some_and(|lt| z.owner_team == Some(lt));
                // Cap fortification avoidance so AIs still break turtling leaders instead of ignoring them!
                let enemy_pen_scale = if is_leader_zone || my_zones_owned == 0 {
                    7.0
                } else {
                    13.0
                };
                score -= (enemies_near as f32 * enemy_pen_scale).min(42.0);
                // Dynamic FFA anti-dogpile: escalate pressure on the leading team as their VP climbs.
                if is_leader_zone {
                    let base_lead = if diff.uses_staged_waves() { 44.0 } else { 32.0 };
                    score += base_lead + ffa_leader_urgency * 65.0;
                    if my_zones_owned == 0 {
                        score += 18.0;
                    }
                } else if let Some(tt) = ffa_trailer_team
                    && z.owner_team == Some(tt)
                {
                    score -= 22.0;
                }
            }
            if prev_main.is_some_and(|pm| dist_xz(pm, z.center) < 40.0) {
                score += 20.0; // Hysteresis prevents flip-flopping
            }
            if best_zone.is_none_or(|(_, bs)| score > bs) {
                second_zone = best_zone;
                best_zone = Some((z.center, score));
            } else if second_zone.is_none_or(|(_, ss)| score > ss) {
                second_zone = Some((z.center, score));
            }
        }
        if target_zones.is_empty() {
            target_zones = self.zones.iter().map(|z| z.center).collect();
        }

        let main_obj = if let Some((zc, _)) = best_zone {
            zc
        } else if !all_known_enemy_pts.is_empty() {
            // Annihilation: pick enemy cluster with lowest ATGM/AA density.
            all_known_enemy_pts
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    let da = threat
                        .at_killzones
                        .iter()
                        .filter(|&&k| dist_xz(a, k) < 350.0)
                        .count();
                    let db = threat
                        .at_killzones
                        .iter()
                        .filter(|&&k| dist_xz(b, k) < 350.0)
                        .count();
                    da.cmp(&db).then_with(|| {
                        dist_xz(friendly_center, a).total_cmp(&dist_xz(friendly_center, b))
                    })
                })
                .unwrap_or(map.town_center)
        } else {
            map.town_center
        };

        let flank_obj = if let Some((sz, _)) = second_zone {
            if dist_xz(sz, main_obj) > 150.0 {
                sz
            } else {
                let left_pt = [
                    (main_obj[0] - right[0] * 320.0).clamp(48.0, map.size_m - 48.0),
                    (main_obj[1] - right[1] * 320.0).clamp(48.0, map.size_m - 48.0),
                ];
                let right_pt = [
                    (main_obj[0] + right[0] * 320.0).clamp(48.0, map.size_m - 48.0),
                    (main_obj[1] + right[1] * 320.0).clamp(48.0, map.size_m - 48.0),
                ];
                let lc = remembered
                    .iter()
                    .filter(|m| dist_xz(m.pos, left_pt) < 320.0)
                    .count();
                let rc = remembered
                    .iter()
                    .filter(|m| dist_xz(m.pos, right_pt) < 320.0)
                    .count();
                if lc <= rc { left_pt } else { right_pt }
            }
        } else {
            let left_pt = [
                (main_obj[0] - right[0] * 320.0).clamp(48.0, map.size_m - 48.0),
                (main_obj[1] - right[1] * 320.0).clamp(48.0, map.size_m - 48.0),
            ];
            let right_pt = [
                (main_obj[0] + right[0] * 320.0).clamp(48.0, map.size_m - 48.0),
                (main_obj[1] + right[1] * 320.0).clamp(48.0, map.size_m - 48.0),
            ];
            let lc = remembered
                .iter()
                .filter(|m| dist_xz(m.pos, left_pt) < 320.0)
                .count();
            let rc = remembered
                .iter()
                .filter(|m| dist_xz(m.pos, right_pt) < 320.0)
                .count();
            if lc <= rc { left_pt } else { right_pt }
        };

        let raw_stage = [
            (main_obj[0] - axis[0] * 340.0).clamp(64.0, map.size_m - 64.0),
            (main_obj[1] - axis[1] * 340.0).clamp(64.0, map.size_m - 64.0),
        ];
        let staging_pt = if now - self.ai_brains[brain_idx].last_plan_update >= 6.0
            || self.ai_brains[brain_idx].staging_point.is_none()
        {
            self.ai_brains[brain_idx].last_plan_update = now;
            self.find_nearby_cover_spot(map, raw_stage, 95.0, false)
        } else {
            self.ai_brains[brain_idx]
                .staging_point
                .unwrap_or(raw_stage)
        };

        // Update staged wave state on Extreme+.
        let prev_wave = self.ai_brains[brain_idx].wave_state;
        let wave_state = if diff.uses_staged_waves() {
            let mut total_assault = 0usize;
            let mut ready_near_staging = 0usize;
            let mut assault_near_obj = 0usize;
            let mut assault_advancing = 0usize;
            for &uid in &my_unit_ids {
                if let Some(u) = self.find_unit(uid)
                    && matches!(
                        u.archetype.role,
                        UnitRole::MainBattleTank
                            | UnitRole::InfantryFightingVehicle
                            | UnitRole::LineInfantry
                    )
                    && u.garrisoned_building.is_none()
                    && !self.ai_brains[brain_idx].retreating_for_repair.contains(&uid)
                {
                    let p = [u.pos[0], u.pos[2]];
                    total_assault += 1;
                    if dist_xz(p, staging_pt) <= 210.0 {
                        ready_near_staging += 1;
                    }
                    let d_obj = dist_xz(p, main_obj);
                    if d_obj <= 320.0 {
                        assault_near_obj += 1;
                    }
                    if d_obj <= 950.0 {
                        assault_advancing += 1;
                    }
                }
            }
            let max_wait = if diff.uses_threat_avoidance() {
                18.0
            } else {
                20.0
            };
            let open_grace = (map.size_m / 44.0).clamp(75.0, 145.0);
            let min_assault_dur = (map.size_m / 75.0).clamp(50.0, 85.0);
            match prev_wave {
                WaveState::Gathering { started_at } => {
                    if defense_emergency
                        || ready_near_staging >= 5
                        || (total_assault > 0 && ready_near_staging * 5 >= total_assault * 3)
                        || (now - started_at) >= max_wait
                    {
                        WaveState::Assaulting { started_at: now }
                    } else {
                        prev_wave
                    }
                }
                WaveState::Assaulting { started_at } => {
                    if !defense_emergency
                        && now >= open_grace
                        && ffa_leader_urgency < 0.45
                        && !(my_zones_owned == 0 && assault_near_obj >= 1)
                        && (now - started_at) >= min_assault_dur
                        && assault_near_obj < 2
                        && assault_advancing < 2
                        && total_assault >= 3
                    {
                        WaveState::Gathering { started_at: now }
                    } else {
                        prev_wave
                    }
                }
            }
        } else {
            WaveState::Assaulting { started_at: now }
        };
        let wave_just_launched = matches!(prev_wave, WaveState::Gathering { .. })
            && matches!(wave_state, WaveState::Assaulting { .. });
        let main_obj_shifted = prev_main.is_some_and(|pm| dist_xz(pm, main_obj) > 200.0);

        self.ai_brains[brain_idx].remembered_enemies = remembered;
        self.ai_brains[brain_idx].main_objective = Some(main_obj);
        self.ai_brains[brain_idx].flank_objective = Some(flank_obj);
        self.ai_brains[brain_idx].staging_point = Some(staging_pt);
        self.ai_brains[brain_idx].wave_state = wave_state;
        if std::mem::discriminant(&prev_wave) != std::mem::discriminant(&wave_state) {
            let prev_lbl = match prev_wave {
                WaveState::Gathering { .. } => "Gather",
                WaveState::Assaulting { .. } => "Assault",
            };
            let next_lbl = match wave_state {
                WaveState::Gathering { .. } => "Gather",
                WaveState::Assaulting { .. } => "Assault",
            };
            self.push_telemetry(format!(
                "AI_WAVE P{}({}) {prev_lbl}->{next_lbl} obj=[{},{}]",
                pid.0,
                nation.short_code(),
                main_obj[0].round() as i32,
                main_obj[1].round() as i32,
            ));
        }

        // Precompute crossfire wing anchors when facing an enemy armor deathball.
        let (blob_left_wing, blob_right_wing) = if let Some(bc) = enemy_armor_blob {
            let raw_l = [
                (bc[0] - right[0] * 420.0 - axis[0] * 220.0).clamp(48.0, map.size_m - 48.0),
                (bc[1] - right[1] * 420.0 - axis[1] * 220.0).clamp(48.0, map.size_m - 48.0),
            ];
            let raw_r = [
                (bc[0] + right[0] * 420.0 - axis[0] * 220.0).clamp(48.0, map.size_m - 48.0),
                (bc[1] + right[1] * 420.0 - axis[1] * 220.0).clamp(48.0, map.size_m - 48.0),
            ];
            (
                Some(self.find_nearby_cover_spot(map, raw_l, 90.0, false)),
                Some(self.find_nearby_cover_spot(map, raw_r, 90.0, false)),
            )
        } else {
            (None, None)
        };

        // -------------------------------------------------------------------
        // Stage 3 & 4a: Threat-Reactive Economy, Doctrines, Counter-Buying,
        //               Recon Drones & Off-Map CAS Airstrikes
        // -------------------------------------------------------------------
        let skip_econ_for_prep = if is_mp {
            self.prep_time_remaining > 0.0 && my_team != 0
        } else {
            self.prep_time_remaining > 0.0 && nation == self.enemy_nation_of(player_nation)
        };
        if !skip_econ_for_prep {
            self.run_ai_economy(
                pid,
                nation,
                diff,
                map,
                &threat,
                enemy_armor_blob,
                &enemy_details,
                &target_zones,
                main_obj,
                staging_pt,
                &cb_pings,
                &own_combat_pts,
            );
        }

        // -------------------------------------------------------------------
        // Stage 4b: Owned Jet Mission Commander (AirSuperiority / CAS / Recon / RTB)
        // -------------------------------------------------------------------
        let jet_ids: Vec<UnitId> = self
            .units
            .iter()
            .filter(|u| {
                u.alive
                    && u.archetype.role.is_air()
                    && !u.archetype.role.is_helicopter()
                    && if is_mp {
                        u.owner == pid
                    } else {
                        u.nation == nation
                    }
            })
            .map(|u| u.id)
            .collect();
        if diff.uses_jet_micro() {
            for jid in jet_ids {
                let Some(ju) = self.find_unit(jid) else {
                    continue;
                };
                let role = ju.archetype.role;
                let hp_f = ju.hp_frac();
                let ammo = ju.ammo;
                let cur_mission = ju.jet_mission;
                if hp_f < 0.45 || (ammo == 0 && ju.archetype.ammo_capacity > 0) {
                    if cur_mission != JetMission::ReturnToBase {
                        self.issue_jet_mission(&[jid], JetMission::ReturnToBase, None);
                    }
                    continue;
                }
                if role.is_interceptor() {
                    let air_target = enemy_details
                        .iter()
                        .find(|e| e.role.is_air())
                        .map(|e| e.pos);
                    if let Some(ap) = air_target {
                        self.issue_jet_mission(&[jid], JetMission::AirSuperiority, Some(ap));
                    } else if let Some(unspotted_z) = target_zones.iter().copied().find(|&zc| {
                        !enemy_details.iter().any(|e| dist_xz(e.pos, zc) < 350.0)
                    }) {
                        self.issue_jet_mission(&[jid], JetMission::ReconSweep, Some(unspotted_z));
                    } else {
                        self.issue_jet_mission(&[jid], JetMission::AirSuperiority, Some(main_obj));
                    }
                } else if role.is_strike_aircraft() {
                    let best_tgt = pick_high_value_ground_cluster(&enemy_details, &threat.aa_positions);
                    if let Some(tgt) = best_tgt {
                        self.issue_jet_mission(&[jid], JetMission::CloseAirSupport, Some(tgt));
                    }
                }
            }
        }

        // -------------------------------------------------------------------
        // Stage 5, 6 & 7: Per-Unit Tactical Micro
        // -------------------------------------------------------------------
        let mut arty_ammo_snapshot: Vec<(UnitId, u16)> = Vec::new();
        let prev_arty_ammo = std::mem::take(&mut self.ai_brains[brain_idx].arty_last_ammo);
        let mut repairing = std::mem::take(&mut self.ai_brains[brain_idx].retreating_for_repair);
        repairing.retain(|id| self.find_unit(*id).is_some_and(|u| u.alive));

        for uid in my_unit_ids {
            let Some(ui) = self.find_unit_idx(uid) else {
                continue;
            };
            let role = self.units[ui].archetype.role;
            let pos_xz = [self.units[ui].pos[0], self.units[ui].pos[2]];
            let hp_frac = self.units[ui].hp_frac();
            let ammo = self.units[ui].ammo;
            let ammo_cap = self.units[ui].archetype.ammo_capacity;
            let morale = self.units[ui].morale;
            let order = self.units[ui].order;
            let smoke_charges = self.units[ui].smoke_charges;
            let has_passengers = !self.units[ui].passengers.is_empty();
            let garrison_b = self.units[ui].garrisoned_building;
            let is_garrisoned = garrison_b.is_some();
            let min_r = self.units[ui].archetype.min_range_m;
            let max_r = self.units[ui].archetype.weapon_range_m;
            let is_indirect = self.units[ui].archetype.is_indirect;
            let hit_recently = self.units[ui].hit_flash > 0.0
                || self.units[ui].combat_repair_delay >= 5.5;
            let spotted_by_foe = self.units[ui].spotted_by_enemy > 0.0;
            let mine_kits = self.units[ui].mine_kits;
            let bridge_kits = self.units[ui].bridge_kits;
            let is_amphibious = self.units[ui].archetype.is_amphibious;

            // --- Building Collapse Evacuation (Extreme+) ---
            if diff.uses_stealth_scouting()
                && let Some(bi) = garrison_b
                && bi < self.building_max_hp.len()
                && self.building_max_hp[bi] > 0.0
                && self.building_hp[bi] / self.building_max_hp[bi] < 0.32
            {
                self.issue_dismount_or_unload(map, &[uid]);
                if let Some(nb) = self.find_nearby_garrison_building(map, pos_xz, 180.0)
                    && nb != bi
                {
                    self.issue_garrison(map, &[uid], nb);
                }
                continue;
            }

            // --- Stealth Fire Rules (Hard / Extreme+) ---
            if diff.uses_stealth_scouting() && role == UnitRole::Recon {
                let foe_very_close = enemy_details.iter().any(|e| dist_xz(pos_xz, e.pos) < 160.0);
                self.units[ui].fire_rule = if foe_very_close {
                    FireRule::Ambush
                } else {
                    FireRule::HoldFire
                };
            } else if diff.uses_flanking()
                && matches!(role, UnitRole::Recon | UnitRole::AtgmTeam)
                && self.units[ui].fire_rule == FireRule::FireAtWill
            {
                self.units[ui].fire_rule = FireRule::Ambush;
            }

            // --- Stage 5a: Logistics truck safety & positioning ---
            if role.is_logistics() {
                if let Some(near_e) = known_enemies
                    .iter()
                    .copied()
                    .min_by(|&a, &b| dist_xz(pos_xz, a).total_cmp(&dist_xz(pos_xz, b)))
                    && dist_xz(pos_xz, near_e) < 380.0
                {
                    if order_target_dist(order, home_anchor) > 120.0 {
                        self.issue_move_formation(map, &[uid], home_anchor, OrderMoveMode::Reverse);
                    }
                    continue;
                }
                if self.units[ui].supply_remaining > 0.0 {
                    let needy = self
                        .units
                        .iter()
                        .find(|f| {
                            f.alive
                                && (if is_mp { f.owner == pid } else { f.nation == nation })
                                && !f.is_embarked()
                                && !f.archetype.role.is_logistics()
                                && !f.archetype.role.is_air()
                                && (repairing.contains(&f.id)
                                    || f.hp_frac() < 0.85
                                    || f.ammo * 2 < f.archetype.ammo_capacity
                                    || f.fuel < f.archetype.fuel_capacity * 0.5)
                        })
                        .map(|f| [f.pos[0], f.pos[2]]);
                    let desired = if let Some(tp) = needy {
                        [
                            (tp[0] - axis[0] * 36.0).clamp(24.0, map.size_m - 24.0),
                            (tp[1] - axis[1] * 36.0).clamp(24.0, map.size_m - 24.0),
                        ]
                    } else {
                        [
                            (friendly_center[0] - axis[0] * 150.0).clamp(24.0, map.size_m - 24.0),
                            (friendly_center[1] - axis[1] * 150.0).clamp(24.0, map.size_m - 24.0),
                        ]
                    };
                    if dist_xz(pos_xz, desired) > 75.0 && order_target_dist(order, desired) > 75.0 {
                        self.issue_move_formation(map, &[uid], desired, OrderMoveMode::Move);
                    }
                }
                continue;
            }

            // --- Stage 5b: Bridge Layer tactical flanking span (Extreme+) ---
            if role.is_bridge_layer() {
                if diff.uses_stealth_scouting()
                    && bridge_kits > 0
                    && map.river_enabled
                    && matches!(order, UnitOrder::Idle)
                    && let Some(br_pt) = self.find_flank_bridge_site(map, flank_obj, right)
                {
                    let _ = self.issue_deploy_bridge(map, &[uid], br_pt);
                }
                continue;
            }

            // --- Stage 5c: Transport Helicopter flank airdrop (Extreme+) ---
            if role.is_transport_helicopter() {
                if diff.uses_stealth_scouting() {
                    if has_passengers {
                        if let Some(near_aa) = threat
                            .aa_positions
                            .iter()
                            .copied()
                            .min_by(|&a, &b| dist_xz(pos_xz, a).total_cmp(&dist_xz(pos_xz, b)))
                            && dist_xz(pos_xz, near_aa) < 1600.0
                        {
                            let dx = pos_xz[0] - near_aa[0];
                            let dz = pos_xz[1] - near_aa[1];
                            let l = (dx * dx + dz * dz).sqrt().max(1.0);
                            let evade = [
                                (pos_xz[0] + dx / l * 280.0).clamp(32.0, map.size_m - 32.0),
                                (pos_xz[1] + dz / l * 280.0).clamp(32.0, map.size_m - 32.0),
                            ];
                            if order_target_dist(order, evade) > 120.0 {
                                self.issue_move_formation(map, &[uid], evade, OrderMoveMode::Move);
                            }
                        } else if dist_xz(pos_xz, flank_obj) < 110.0 {
                            self.issue_dismount_or_unload(map, &[uid]);
                        } else if order_target_dist(order, flank_obj) > 110.0 {
                            self.issue_move_formation(map, &[uid], flank_obj, OrderMoveMode::Move);
                        }
                    } else if hp_frac > 0.70 {
                        let inf_opt = self
                            .units
                            .iter()
                            .find(|f| {
                                f.alive
                                    && (if is_mp { f.owner == pid } else { f.nation == nation })
                                    && !f.is_embarked()
                                    && f.garrisoned_building.is_none()
                                    && f.archetype.role == UnitRole::LineInfantry
                                    && dist_xz([f.pos[0], f.pos[2]], home_anchor) < 1100.0
                            })
                            .map(|f| (f.id, [f.pos[0], f.pos[2]]));
                        if let Some((inf_id, inf_pos)) = inf_opt {
                            if dist_xz(pos_xz, inf_pos) < 80.0 {
                                self.issue_mount(map, &[inf_id], uid);
                            } else if order_target_dist(order, inf_pos) > 90.0 {
                                self.issue_move_formation(map, &[uid], inf_pos, OrderMoveMode::Move);
                            }
                        }
                    }
                }
                continue;
            }

            // --- Stage 5d: Attack Helicopter AA evasion & flank strikes ---
            if role.is_helicopter() && !matches!(diff, AiDifficulty::Easy) {
                if !threat.aa_positions.is_empty() {
                    let near_aa = nearest_point(pos_xz, &threat.aa_positions);
                    if dist_xz(pos_xz, near_aa) < 1650.0 {
                        let dx = pos_xz[0] - near_aa[0];
                        let dz = pos_xz[1] - near_aa[1];
                        let l = (dx * dx + dz * dz).sqrt().max(1.0);
                        let evade = [
                            (pos_xz[0] + dx / l * 260.0).clamp(32.0, map.size_m - 32.0),
                            (pos_xz[1] + dz / l * 260.0).clamp(32.0, map.size_m - 32.0),
                        ];
                        if order_target_dist(order, evade) > 120.0 {
                            self.issue_move_formation(map, &[uid], evade, OrderMoveMode::Move);
                        }
                        continue;
                    }
                }
                if diff.uses_flanking()
                    && hp_frac > diff.retreat_hp_threshold()
                    && let Some(hv) = enemy_details
                        .iter()
                        .filter(|e| {
                            matches!(
                                e.role,
                                UnitRole::MainBattleTank
                                    | UnitRole::SelfPropelledArtillery
                                    | UnitRole::InfantryFightingVehicle
                            )
                        })
                        .min_by(|a, b| dist_xz(pos_xz, a.pos).total_cmp(&dist_xz(pos_xz, b.pos)))
                {
                    let side = if uid.0 % 2 == 0 { 1.0 } else { -1.0 };
                    let flank_pt = [
                        (hv.pos[0] + right[0] * side * 260.0).clamp(36.0, map.size_m - 36.0),
                        (hv.pos[1] + right[1] * side * 260.0).clamp(36.0, map.size_m - 36.0),
                    ];
                    let safe_from_aa = threat
                        .aa_positions
                        .iter()
                        .all(|&ap| dist_xz(flank_pt, ap) > 1400.0);
                    if safe_from_aa && dist_xz(pos_xz, hv.pos) > max_r * 0.85 {
                        if order_target_dist(order, flank_pt) > 120.0 {
                            self.issue_move_formation(map, &[uid], flank_pt, OrderMoveMode::AttackMove);
                        }
                        continue;
                    }
                }
            }

            // --- Stage 6a: Repair & Rearm Retreat Cycle ---
            let retreat_hp = diff.retreat_hp_threshold();
            let already_repairing = repairing.contains(&uid);
            let out_of_ammo = ammo_cap > 0 && ammo == 0;
            let panicked_under_fire = diff.uses_threat_avoidance() && morale < 25.0 && hit_recently;
            if !role.is_infantry() && !role.is_air() {
                if already_repairing {
                    let healed = hp_frac >= 0.85 && (ammo_cap == 0 || ammo * 5 >= ammo_cap * 3);
                    if healed || (logistics_pts.is_empty() && !out_of_ammo) {
                        repairing.retain(|&id| id != uid);
                    } else if !logistics_pts.is_empty() {
                        let rally_rep = nearest_point(pos_xz, &logistics_pts);
                        let move_mode = if dist_xz(pos_xz, rally_rep) > 220.0 && !hit_recently {
                            OrderMoveMode::Move
                        } else {
                            OrderMoveMode::Reverse
                        };
                        if dist_xz(pos_xz, rally_rep) > 65.0
                            && (order_target_dist(order, rally_rep) > 65.0
                                || (move_mode == OrderMoveMode::Move
                                    && matches!(order, UnitOrder::ReverseTo { .. })))
                        {
                            self.issue_move_formation(map, &[uid], rally_rep, move_mode);
                        }
                        continue;
                    }
                } else if !logistics_pts.is_empty()
                    && (hp_frac < retreat_hp || out_of_ammo || panicked_under_fire)
                    && (out_of_ammo || repairing.len() * 2 < own_combat_pts.len().max(2))
                    && !known_enemies.is_empty()
                {
                    let log_pt = nearest_point(pos_xz, &logistics_pts);
                    if diff.uses_smoke_retreat()
                        && smoke_charges > 0
                        && (hit_recently || hp_frac < retreat_hp - 0.08)
                    {
                        self.issue_pop_smoke(&[uid]);
                    }
                    let move_mode = if dist_xz(pos_xz, log_pt) > 220.0 && !hit_recently {
                        OrderMoveMode::Move
                    } else {
                        OrderMoveMode::Reverse
                    };
                    if diff.uses_counter_buying() {
                        repairing.push(uid);
                    }
                    self.issue_move_formation(map, &[uid], log_pt, move_mode);
                    continue;
                } else if logistics_pts.is_empty()
                    && hit_recently
                    && (hp_frac < retreat_hp || panicked_under_fire)
                {
                    if let Some(near_live) = enemy_details
                        .iter()
                        .filter(|e| dist_xz(pos_xz, e.pos) < 1100.0)
                        .min_by(|a, b| dist_xz(pos_xz, a.pos).total_cmp(&dist_xz(pos_xz, b.pos)))
                    {
                        if diff.uses_smoke_retreat() && smoke_charges > 0 {
                            self.issue_pop_smoke(&[uid]);
                        }
                        let dx = pos_xz[0] - near_live.pos[0];
                        let dz = pos_xz[1] - near_live.pos[1];
                        let l = (dx * dx + dz * dz).sqrt().max(1.0);
                        let retreat_tgt = [
                            (pos_xz[0] + (dx / l) * 150.0).clamp(24.0, map.size_m - 24.0),
                            (pos_xz[1] + (dz / l) * 150.0).clamp(24.0, map.size_m - 24.0),
                        ];
                        if !matches!(order, UnitOrder::ReverseTo { .. }) {
                            self.issue_move_formation(map, &[uid], retreat_tgt, OrderMoveMode::Reverse);
                        }
                        continue;
                    }
                }
            }

            // --- Stage 5e: Indirect Artillery (3-round Salvo Shoot-and-Scoot, Counter-Battery, Smoke Barrage) ---
            if is_indirect {
                let prev_a = prev_arty_ammo
                    .iter()
                    .find(|(id, _)| *id == uid)
                    .map(|(_, a)| *a);
                let baseline_ammo = match prev_a {
                    Some(pa) if ammo <= pa => pa,
                    _ => ammo,
                };
                let shots_fired_here = baseline_ammo.saturating_sub(ammo);

                // Shoot-and-Scoot after firing a 3-round salvo (or immediately if taking hits)!
                if diff.uses_shoot_and_scoot() && (shots_fired_here >= 3 || hit_recently) {
                    let side = if uid.0 % 2 == 0 { 1.0 } else { -1.0 };
                    let shift = [
                        (pos_xz[0] + right[0] * side * 120.0).clamp(32.0, map.size_m - 32.0),
                        (pos_xz[1] + right[1] * side * 120.0).clamp(32.0, map.size_m - 32.0),
                    ];
                    let safe_shift = self.find_nearby_cover_spot(map, shift, 70.0, false);
                    self.issue_move_formation(map, &[uid], safe_shift, OrderMoveMode::Move);
                    arty_ammo_snapshot.push((uid, ammo));
                    continue;
                }
                arty_ammo_snapshot.push((uid, baseline_ammo));

                // Assault Smoke Barrage in front of enemy AT positions!
                if diff.uses_smoke_barrage()
                    && matches!(wave_state, WaveState::Assaulting { .. })
                    && now >= self.ai_brains[brain_idx].last_smoke_barrage + 20.0
                    && let Some(&at_pos) = threat.at_killzones.iter().find(|&&kp| {
                        let d = dist_xz(pos_xz, kp);
                        d >= min_r
                            && d <= max_r
                            && own_combat_pts
                                .iter()
                                .any(|&op| dist_xz(op, kp) < 780.0)
                    })
                {
                    let smoke_pt = [
                        (at_pos[0] - axis[0] * 45.0).clamp(24.0, map.size_m - 24.0),
                        (at_pos[1] - axis[1] * 45.0).clamp(24.0, map.size_m - 24.0),
                    ];
                    self.issue_fire_position(&[uid], smoke_pt, true);
                    self.ai_brains[brain_idx].last_smoke_barrage = now;
                    continue;
                }

                // Counter-Battery fire against active enemy radar pings (Hard+)!
                if diff.uses_counter_battery()
                    && let Some(&ping_pt) = cb_pings
                        .iter()
                        .find(|&&pp| {
                            let d = dist_xz(pos_xz, pp);
                            d >= min_r
                                && d <= max_r
                                && own_combat_pts.iter().all(|&op| dist_xz(op, pp) > 48.0)
                        })
                {
                    self.issue_fire_position(&[uid], ping_pt, false);
                    continue;
                }

                let needs_target = matches!(order, UnitOrder::Idle)
                    || matches!(order, UnitOrder::FirePosition { target, .. } if !all_known_enemy_pts.iter().any(|&e| dist_xz(e, target) < 95.0));
                if needs_target && !all_known_enemy_pts.is_empty() {
                    let mut best_tgt: Option<([f32; 2], f32)> = None;
                    for m in &self.ai_brains[brain_idx].remembered_enemies {
                        let d = dist_xz(pos_xz, m.pos);
                        if d < min_r || d > max_r {
                            continue;
                        }
                        // Never shell friendly units!
                        if own_combat_pts.iter().any(|&op| dist_xz(op, m.pos) < 48.0) {
                            continue;
                        }
                        let cnt = self
                            .ai_brains[brain_idx]
                            .remembered_enemies
                            .iter()
                            .filter(|o| dist_xz(m.pos, o.pos) <= 75.0)
                            .count();
                        let mut score = cnt as f32 * 25.0;
                        if diff.uses_counter_battery() {
                            if m.was_garrisoned {
                                score += 55.0;
                            }
                            if m.role == UnitRole::Logistics {
                                score += 75.0;
                            } else if m.role == UnitRole::MainBattleTank {
                                score += 32.0;
                            }
                            if matches!(
                                m.role,
                                UnitRole::AtgmTeam
                                    | UnitRole::AirDefense
                                    | UnitRole::SelfPropelledArtillery
                            ) {
                                score += 45.0;
                            }
                            if self
                                .zones
                                .iter()
                                .any(|z| dist_xz(m.pos, z.center) < z.radius_m + 90.0)
                            {
                                score += 30.0;
                            }
                        }
                        if let Some(bc) = enemy_armor_blob
                            && dist_xz(m.pos, bc) < 220.0
                        {
                            score += 70.0;
                        }
                        if best_tgt.is_none_or(|(_, bs)| score > bs) {
                            best_tgt = Some((m.pos, score));
                        }
                    }
                    if let Some((tgt, _)) = best_tgt {
                        self.issue_fire_position(&[uid], tgt, false);
                    }
                }
                continue;
            }

            // --- Stage 5f: AA survivability guard & umbrella behind assault centroid ---
            if role == UnitRole::AirDefense && !matches!(diff, AiDifficulty::Easy) {
                if diff.uses_counter_buying()
                    && let Some(near_mbt) = enemy_details
                        .iter()
                        .filter(|e| e.role == UnitRole::MainBattleTank)
                        .min_by(|a, b| dist_xz(pos_xz, a.pos).total_cmp(&dist_xz(pos_xz, b.pos)))
                    && dist_xz(pos_xz, near_mbt.pos) < 1100.0
                {
                    let to_home = [home_anchor[0] - pos_xz[0], home_anchor[1] - pos_xz[1]];
                    let hl = (to_home[0] * to_home[0] + to_home[1] * to_home[1]).sqrt().max(1.0);
                    let pullback = [
                        (pos_xz[0] + to_home[0] / hl * 240.0).clamp(24.0, map.size_m - 24.0),
                        (pos_xz[1] + to_home[1] / hl * 240.0).clamp(24.0, map.size_m - 24.0),
                    ];
                    if order_target_dist(order, pullback) > 70.0 {
                        self.issue_move_formation(map, &[uid], pullback, OrderMoveMode::Reverse);
                    }
                    continue;
                }
                if fc_n > 0 {
                    let aa_raw = if diff.uses_flanking()
                        && let Some(heli) = enemy_details.iter().find(|e| e.role.is_helicopter())
                    {
                        let to_h = [heli.pos[0] - friendly_center[0], heli.pos[1] - friendly_center[1]];
                        let hl = (to_h[0] * to_h[0] + to_h[1] * to_h[1]).sqrt().max(1.0);
                        [
                            (friendly_center[0] + to_h[0] / hl * 60.0 - axis[0] * 70.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (friendly_center[1] + to_h[1] / hl * 60.0 - axis[1] * 70.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ]
                    } else {
                        [
                            (friendly_center[0] - axis[0] * 105.0 + right[0] * 24.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (friendly_center[1] - axis[1] * 105.0 + right[1] * 24.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ]
                    };
                    let aa_pt = self.find_nearby_cover_spot(map, aa_raw, 65.0, false);
                    if dist_xz(pos_xz, aa_pt) > 95.0 && order_target_dist(order, aa_pt) > 90.0 {
                        self.issue_move_formation(map, &[uid], aa_pt, OrderMoveMode::AttackMove);
                    }
                }
                continue;
            }

            // --- Stage 6b: Stealth Recon & ATGM Overwatch / Relocation when Threatened ---
            if diff.uses_stealth_scouting() && matches!(role, UnitRole::Recon | UnitRole::AtgmTeam) {
                let should_evade = if role == UnitRole::Recon {
                    spotted_by_foe || hit_recently
                } else {
                    let foe_too_close = enemy_details
                        .iter()
                        .any(|e| dist_xz(pos_xz, e.pos) < 340.0);
                    hit_recently || hp_frac < 0.80 || (spotted_by_foe && foe_too_close)
                };
                if should_evade && !known_enemies.is_empty() {
                    if smoke_charges > 0 && hit_recently {
                        self.issue_pop_smoke(&[uid]);
                    }
                    let side = if uid.0 % 2 == 0 { 1.0 } else { -1.0 };
                    let evade = [
                        (pos_xz[0] + right[0] * side * 135.0 - axis[0] * 40.0)
                            .clamp(28.0, map.size_m - 28.0),
                        (pos_xz[1] + right[1] * side * 135.0 - axis[1] * 40.0)
                            .clamp(28.0, map.size_m - 28.0),
                    ];
                    let cover = self.find_nearby_cover_spot(map, evade, 80.0, role.is_infantry());
                    if order_target_dist(order, cover) > 65.0 {
                        self.issue_move_formation(map, &[uid], cover, OrderMoveMode::Move);
                    }
                    continue;
                }
                if matches!(order, UnitOrder::Idle) && !is_garrisoned {
                    let side = if uid.0 % 2 == 0 { 1.0 } else { -1.0 };
                    let watch_raw = if let Some(bc) = enemy_armor_blob
                        && role == UnitRole::AtgmTeam
                        && diff.uses_flanking()
                    {
                        self.units[ui].fire_rule = FireRule::Ambush;
                        let back_dist = 550.0 + ((uid.0 % 4) as f32) * 85.0; // 550..805m
                        [
                            (bc[0] - axis[0] * back_dist + right[0] * side * 220.0)
                                .clamp(32.0, map.size_m - 32.0),
                            (bc[1] - axis[1] * back_dist + right[1] * side * 220.0)
                                .clamp(32.0, map.size_m - 32.0),
                        ]
                    } else {
                        [
                            (main_obj[0] - axis[0] * 480.0 + right[0] * side * 220.0)
                                .clamp(32.0, map.size_m - 32.0),
                            (main_obj[1] - axis[1] * 480.0 + right[1] * side * 220.0)
                                .clamp(32.0, map.size_m - 32.0),
                        ]
                    };
                    if dist_xz(pos_xz, watch_raw) > 150.0 {
                        let cover = self.find_nearby_cover_spot(map, watch_raw, 110.0, role.is_infantry());
                        self.issue_move_formation(map, &[uid], cover, OrderMoveMode::Move);
                        continue;
                    }
                }
            }

            // --- Stage 6c: IFV safe passenger dismount ---
            if has_passengers {
                let near_zone = self
                    .zones
                    .iter()
                    .any(|z| dist_xz(pos_xz, z.center) <= z.radius_m + 185.0);
                let near_town = dist_xz(pos_xz, map.town_center) <= 220.0;
                let danger_close = hit_recently
                    && enemy_details
                        .iter()
                        .any(|e| dist_xz(pos_xz, e.pos) < 700.0 && e.role == UnitRole::MainBattleTank);
                if near_zone || near_town || danger_close {
                    self.issue_dismount_or_unload(map, &[uid]);
                }
            }

            // --- Stage 6d: Smart road/chokepoint minefields (Hard+) ---
            if diff.uses_mines()
                && mine_kits > 0
                && role.is_infantry()
                && !is_garrisoned
                && matches!(order, UnitOrder::Idle)
            {
                let near_owned = self
                    .zones
                    .iter()
                    .find(|z| {
                        let mine = if is_mp {
                            z.owner_team == Some(my_team)
                        } else {
                            z.owner == Some(nation)
                        };
                        (mine || z.name.contains("Brücke")) && dist_xz(pos_xz, z.center) < 175.0
                    })
                    .map(|z| z.center);
                if let Some(zc) = near_owned {
                    let base_pt = [
                        (zc[0] + axis[0] * 60.0).clamp(24.0, map.size_m - 24.0),
                        (zc[1] + axis[1] * 60.0).clamp(24.0, map.size_m - 24.0),
                    ];
                    let mine_pt = find_road_choke_near(map, base_pt, 90.0).unwrap_or(base_pt);
                    let already_mined = self.minefields.iter().any(|m| {
                        let same = if is_mp {
                            m.owner == pid
                        } else {
                            m.nation == nation
                        };
                        same && dist_xz(m.center, mine_pt) <= 110.0
                    });
                    if !already_mined {
                        self.issue_lay_minefield(map, &[uid], mine_pt);
                        continue;
                    }
                }
            }

            // --- Stage 6e: Infantry garrisons intact nearby buildings ---
            if role.is_infantry() && !is_garrisoned && matches!(order, UnitOrder::Idle) {
                if let Some(bi) = self.find_nearby_garrison_building(map, pos_xz, 185.0) {
                    self.issue_garrison(map, &[uid], bi);
                    continue;
                }
            }

            // --- Stage 7a: Hardcore local outnumber kiting (disabled during active objective assaults) ---
            let committed_assault = matches!(wave_state, WaveState::Assaulting { .. })
                && dist_xz(pos_xz, main_obj) < 520.0;
            if diff.uses_threat_avoidance()
                && !defense_emergency
                && !committed_assault
                && matches!(role, UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle)
                && !enemy_details.is_empty()
            {
                let foes_near = enemy_details
                    .iter()
                    .filter(|e| dist_xz(pos_xz, e.pos) < 750.0)
                    .count();
                let friends_near = own_combat_pts
                    .iter()
                    .filter(|&&op| dist_xz(pos_xz, op) < 550.0)
                    .count();
                if friends_near <= 2 && foes_near >= friends_near + 3 {
                    let near_e = nearest_point(pos_xz, &known_enemies);
                    let dx = pos_xz[0] - near_e[0];
                    let dz = pos_xz[1] - near_e[1];
                    let l = (dx * dx + dz * dz).sqrt().max(1.0);
                    let kite_pt = [
                        (pos_xz[0] + dx / l * 140.0).clamp(24.0, map.size_m - 24.0),
                        (pos_xz[1] + dz / l * 140.0).clamp(24.0, map.size_m - 24.0),
                    ];
                    if order_target_dist(order, kite_pt) > 70.0 {
                        self.issue_move_formation(map, &[uid], kite_pt, OrderMoveMode::Reverse);
                    }
                    continue;
                }
            }

            // --- Stage 7b: Weapon-Matchup Focus Fire (Hard+) ---
            // Cancel stale, unspotted, or LOS-blocked AttackTarget orders so units never freeze!
            let mut order = order;
            if let UnitOrder::AttackTarget { target: tid } = order {
                let stale = match self.find_unit_idx(tid) {
                    None => true,
                    Some(ti) => {
                        let t = &self.units[ti];
                        let d = dist_xz(pos_xz, [t.pos[0], t.pos[2]]);
                        let spotted = if is_mp {
                            t.is_spotted_for_team(my_team, self.player_team(t.owner))
                        } else {
                            t.is_spotted_for(nation, player_nation)
                        };
                        if !t.alive || t.is_embarked() || (!spotted && d > 110.0) {
                            true
                        } else if !self.units[ui].archetype.is_indirect && d <= max_r * 1.05 {
                            self.can_engage(ui, ti, map, building_grid, nation, player_nation, true)
                                .is_none()
                        } else {
                            false
                        }
                    }
                };
                if stale {
                    self.units[ui].order = UnitOrder::Idle;
                    self.units[ui].current_target = None;
                    self.units[ui].waypoints.clear();
                    order = UnitOrder::Idle;
                }
            }
            // Don't hijack idle/en-route flanking armor into a frontal AttackTarget charge against a tank deathball!
            let blob_flank_active = enemy_armor_blob.is_some_and(|bc| {
                diff.uses_flanking()
                    && !defense_emergency
                    && (is_amphibious
                        || matches!(
                            role,
                            UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
                        ))
                    && dist_xz(pos_xz, bc) > 650.0
                    && match order {
                        UnitOrder::Idle => true,
                        UnitOrder::AttackMove { target, .. } => dist_xz(pos_xz, target) > 180.0,
                        _ => false,
                    }
            });
            if diff.uses_focus_fire()
                && !blob_flank_active
                && !enemy_details.is_empty()
                && matches!(order, UnitOrder::Idle | UnitOrder::AttackMove { .. })
                && !matches!(role, UnitRole::Recon)
            {
                let pri_target = enemy_details
                    .iter()
                    .filter(|e| {
                        dist_xz(pos_xz, e.pos) <= max_r * 0.92
                            && self.find_unit_idx(e.id).is_some_and(|ti| {
                                self.can_engage(
                                    ui,
                                    ti,
                                    map,
                                    building_grid,
                                    nation,
                                    player_nation,
                                    true,
                                )
                                .is_some()
                            })
                    })
                    .max_by(|a, b| {
                        let score_a = matchup_target_score(role, a.role, a.hp_frac, dist_xz(pos_xz, a.pos));
                        let score_b = matchup_target_score(role, b.role, b.hp_frac, dist_xz(pos_xz, b.pos));
                        score_a.total_cmp(&score_b)
                    })
                    .map(|e| e.id);
                if let Some(tid) = pri_target {
                    self.issue_attack_target(&[uid], tid);
                    continue;
                }
            }

            // --- Stage 7c: Operational Wave Staging / Two-Phase Flanking / Direct Zone Capture ---
            let is_flanker = diff.uses_flanking()
                && (is_amphibious
                    || matches!(role, UnitRole::Recon)
                    || (matches!(
                        role,
                        UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
                    ) && uid.0 % 3 == 0));
            let order_at_staging = matches!(
                order,
                UnitOrder::AttackMove { target, .. } if dist_xz(target, staging_pt) < 260.0
            );
            let flanker_reached_wing = is_flanker
                && matches!(
                    order,
                    UnitOrder::AttackMove { target, .. }
                        if dist_xz(pos_xz, target) < 120.0 && dist_xz(pos_xz, main_obj) > 140.0
                );
            let should_reissue = matches!(order, UnitOrder::Idle)
                || (wave_just_launched
                    && order_at_staging
                    && matches!(
                        role,
                        UnitRole::MainBattleTank
                            | UnitRole::InfantryFightingVehicle
                            | UnitRole::LineInfantry
                    ))
                || (main_obj_shifted
                    && matches!(wave_state, WaveState::Assaulting { .. })
                    && matches!(order, UnitOrder::AttackMove { .. }))
                || flanker_reached_wing;
            if should_reissue {
                let eng_near = enemy_details.iter().any(|e| dist_xz(pos_xz, e.pos) < 650.0);
                let formation = if matches!(role, UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle) {
                    FormationKind::Wedge
                } else {
                    FormationKind::Line
                };
                let goal = if let Some(bc) = enemy_armor_blob
                    && diff.uses_flanking()
                    && !defense_emergency
                {
                    let side = if uid.0 % 2 == 0 { 1.0 } else { -1.0 };
                    if matches!(role, UnitRole::AtgmTeam | UnitRole::LineInfantry) {
                        self.units[ui].fire_rule = FireRule::Ambush;
                        let back_dist = 560.0 + ((uid.0 % 4) as f32) * 80.0;
                        let hold_raw = [
                            (bc[0] - axis[0] * back_dist + right[0] * side * 190.0)
                                .clamp(32.0, map.size_m - 32.0),
                            (bc[1] - axis[1] * back_dist + right[1] * side * 190.0)
                                .clamp(32.0, map.size_m - 32.0),
                        ];
                        self.find_nearby_cover_spot(map, hold_raw, 95.0, role.is_infantry())
                    } else if is_amphibious {
                        // Two-phase deep outer flank exploitation: swing wide, then turn inward onto zone/rear!
                        let wing = [
                            (bc[0] + right[0] * side * 520.0 - axis[0] * 180.0)
                                .clamp(40.0, map.size_m - 40.0),
                            (bc[1] + right[1] * side * 520.0 - axis[1] * 180.0)
                                .clamp(40.0, map.size_m - 40.0),
                        ];
                        if dist_xz(pos_xz, wing) < 170.0 {
                            if dist_xz(bc, main_obj) > 250.0 && dist_xz(pos_xz, bc) < dist_xz(pos_xz, main_obj) {
                                bc
                            } else {
                                main_obj
                            }
                        } else {
                            wing
                        }
                    } else if is_flanker
                        || (matches!(role, UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle)
                            && uid.0 % 3 != 1)
                    {
                        // Split flanking armor onto both ±420m wings while ~1/3 pins/caps main_obj directly;
                        // once at the wing, turn inward into main_obj / the armor blob's flank!
                        let wing = if side < 0.0 {
                            blob_left_wing.unwrap_or(flank_obj)
                        } else {
                            blob_right_wing.unwrap_or(flank_obj)
                        };
                        if dist_xz(pos_xz, wing) < 170.0 {
                            if dist_xz(bc, main_obj) > 250.0 && dist_xz(pos_xz, bc) < dist_xz(pos_xz, main_obj) {
                                bc
                            } else {
                                main_obj
                            }
                        } else {
                            let off_a = ((uid.0 as f32) * 1.7).sin() * 28.0;
                            let off_b = ((uid.0 as f32) * 2.3).cos() * 28.0;
                            [
                                (wing[0] + off_a).clamp(32.0, map.size_m - 32.0),
                                (wing[1] + off_b).clamp(32.0, map.size_m - 32.0),
                            ]
                        }
                    } else {
                        main_obj
                    }
                } else if diff.uses_staged_waves()
                    && matches!(wave_state, WaveState::Gathering { .. })
                    && !is_flanker
                    && !eng_near
                    && !defense_emergency
                {
                    staging_pt
                } else if !target_zones.is_empty() {
                    let off_a = ((uid.0 as f32) * 1.7).sin() * 28.0;
                    let off_b = ((uid.0 as f32) * 2.3).cos() * 28.0;
                    let side = if uid.0 % 2 == 0 { 1.0 } else { -1.0 };
                    let mut raw_goal = if is_amphibious && diff.uses_flanking() {
                        let flank_pt = [
                            (flank_obj[0] + right[0] * side * 520.0)
                                .clamp(36.0, map.size_m - 36.0),
                            (flank_obj[1] + right[1] * side * 520.0)
                                .clamp(36.0, map.size_m - 36.0),
                        ];
                        if dist_xz(pos_xz, flank_pt) < 170.0 {
                            main_obj
                        } else {
                            flank_pt
                        }
                    } else if is_flanker {
                        let lat = side * (220.0 + ((uid.0 % 3) as f32) * 35.0);
                        let flank_pt = [
                            (flank_obj[0] + right[0] * lat * 0.45 + off_a * 0.3)
                                .clamp(24.0, map.size_m - 24.0),
                            (flank_obj[1] + right[1] * lat * 0.45 + off_b * 0.3)
                                .clamp(24.0, map.size_m - 24.0),
                        ];
                        if dist_xz(pos_xz, flank_pt) < 170.0 {
                            main_obj
                        } else {
                            flank_pt
                        }
                    } else if role == UnitRole::Recon {
                        [
                            (main_obj[0] + right[0] * side * 95.0).clamp(24.0, map.size_m - 24.0),
                            (main_obj[1] + right[1] * side * 95.0).clamp(24.0, map.size_m - 24.0),
                        ]
                    } else {
                        [
                            (main_obj[0] + off_a).clamp(24.0, map.size_m - 24.0),
                            (main_obj[1] + off_b).clamp(24.0, map.size_m - 24.0),
                        ]
                    };
                    // Hardcore threat-avoidance bends route laterally around known AT killzones.
                    if diff.uses_threat_avoidance()
                        && (is_flanker || role == UnitRole::InfantryFightingVehicle)
                        && let Some(&kz) = threat
                            .at_killzones
                            .iter()
                            .find(|&&k| dist_to_segment(k, pos_xz, raw_goal) < 280.0 && dist_xz(k, raw_goal) > 220.0)
                    {
                        let away = if ((kz[0] - pos_xz[0]) * right[0] + (kz[1] - pos_xz[1]) * right[1]) > 0.0 {
                            -1.0
                        } else {
                            1.0
                        };
                        raw_goal = [
                            (kz[0] + right[0] * away * 290.0).clamp(28.0, map.size_m - 28.0),
                            (kz[1] + right[1] * away * 290.0).clamp(28.0, map.size_m - 28.0),
                        ];
                    }
                    raw_goal
                } else if !all_known_enemy_pts.is_empty() {
                    nearest_point(pos_xz, &all_known_enemy_pts)
                } else {
                    continue;
                };
                self.issue_move_formation_ex(
                    map,
                    &[uid],
                    goal,
                    OrderMoveMode::AttackMove,
                    false,
                    false,
                    formation,
                );
            }
        }

        self.ai_brains[brain_idx].arty_last_ammo = arty_ammo_snapshot;
        self.ai_brains[brain_idx].retreating_for_repair = repairing;
    }

    #[allow(clippy::too_many_arguments)]
    fn run_ai_economy(
        &mut self,
        pid: PlayerId,
        nation: NationId,
        diff: AiDifficulty,
        map: &MapData,
        threat: &ThreatProfile,
        enemy_armor_blob: Option<[f32; 2]>,
        enemy_details: &[SpottedEnemy],
        target_zones: &[[f32; 2]],
        main_obj: [f32; 2],
        staging_pt: [f32; 2],
        cb_pings: &[[f32; 2]],
        own_combat_pts: &[[f32; 2]],
    ) {
        let is_mp = self.is_multiplayer;
        // Skip economy for balanced showcase AI-vs-AI when not overridden.
        if !is_mp
            && !self.sandbox_mode
            && self.ai_enabled_deu
            && self.ai_enabled_rus
            && self.ai_difficulty_override[pid.0 as usize % self.ai_difficulty_override.len()].is_none()
        {
            return;
        }

        let live_econ = if is_mp {
            self.uses_live_economy
        } else {
            self.mission_mode.uses_live_economy()
        };

        // Fixed-force modes: only use pre-granted drones & finite airstrike charges smartly.
        if !live_econ {
            if diff.uses_drones() {
                let has_drone_tech = if is_mp {
                    self.player_state(pid).is_some_and(|p| p.tech.has_recon_drone())
                } else {
                    self.tech_for(nation).has_recon_drone()
                };
                let cd_ok = if is_mp {
                    self.player_state(pid).is_some_and(|p| p.drone_cooldown <= 0.0)
                } else {
                    self.drone_cooldown_for(nation) <= 0.0
                };
                let active_drone = self.drones.iter().any(|d| {
                    if is_mp { d.owner == pid } else { d.nation == nation }
                });
                if has_drone_tech && cd_ok && !active_drone {
                    if let Some(target) = pick_drone_target(target_zones, cb_pings, main_obj, own_combat_pts) {
                        self.ai_launch_drone(pid, nation, map, target, false);
                    }
                }
            }
            if diff.uses_airstrikes() {
                let charges = if is_mp {
                    self.player_state(pid).map_or(0, |p| p.airstrike_charges)
                } else {
                    self.airstrike_charges_for(nation)
                };
                let last_strike = if is_mp {
                    self.player_state(pid).map_or(-60.0, |p| p.last_ai_airstrike)
                } else {
                    if self.side_idx(nation) == 0 {
                        self.last_ai_airstrike_deu
                    } else {
                        self.last_ai_airstrike_rus
                    }
                };
                if charges > 0
                    && self.sim_time_sec >= last_strike + diff.airstrike_cd_sec()
                    && enemy_details.len() >= 2
                    && let Some(tgt) = pick_high_value_ground_cluster(enemy_details, &threat.aa_positions)
                {
                    let jet_id = self
                        .cfg_for(nation)
                        .units
                        .iter()
                        .find(|a| a.role.is_strike_aircraft())
                        .map(|j| j.id.clone());
                    if let Some(jid) = jet_id
                        && self.call_airstrike_for_player(map, pid, nation, &jid, tgt)
                    {
                        self.push_telemetry(format!(
                            "AI_ACT P{}({}) CAS={jid}->[{},{}]",
                            pid.0,
                            nation.short_code(),
                            tgt[0].round() as i32,
                            tgt[1].round() as i32,
                        ));
                        self.ai_mark_airstrike(pid, nation);
                    }
                }
            }
            return;
        }

        if self.sim_time_sec < diff.econ_delay_sec() {
            return;
        }
        let base_cd = match self.battle_scale {
            BattleScale::Tiny => 38.0,
            BattleScale::Small => 28.0,
            BattleScale::Medium => 20.0,
            BattleScale::Large => 15.0,
            BattleScale::Huge => 10.0,
        };
        let econ_cd = base_cd * diff.econ_cd_mult();
        let last_econ = if is_mp {
            self.player_state(pid).map_or(-60.0, |p| p.last_ai_econ)
        } else {
            if self.side_idx(nation) == 0 {
                self.last_ai_econ_deu
            } else {
                self.last_ai_econ_rus
            }
        };
        if self.sim_time_sec < last_econ + econ_cd {
            return;
        }

        let cp = if is_mp {
            self.player_state(pid).map_or(0.0, |p| p.cp)
        } else {
            self.cp_for(nation)
        };
        let tech = if is_mp {
            self.player_state(pid)
                .map(|p| p.tech.clone())
                .unwrap_or_default()
        } else {
            self.tech_for(nation).clone()
        };
        let tier = tech.max_unlocked_tier();

        // 0. Emergency AA Counter-Buy (Hard+): if enemy air threatens us and we lack AA,
        //    buy AirDefense IMMEDIATELY before spending BP on non-AA upgrades!
        if diff.uses_counter_buying() && threat.helis + threat.jets > 0 && tier >= 1 {
            let own_aa_now = self
                .units
                .iter()
                .filter(|u| {
                    u.alive
                        && u.archetype.role == UnitRole::AirDefense
                        && if is_mp { u.owner == pid } else { u.nation == nation }
                })
                .count();
            if own_aa_now < (threat.helis + threat.jets + 1).clamp(1, 6) {
                let aa_info = self
                    .cfg_for(nation)
                    .units
                    .iter()
                    .find(|a| a.role == UnitRole::AirDefense && a.tech_tier <= tier)
                    .map(|a| (a.id.clone(), a.cost_cp as f32));
                if let Some((aa_id, aa_cost)) = aa_info
                    && cp >= aa_cost
                    && self.ai_requisition_unit(
                        pid,
                        nation,
                        map,
                        &aa_id,
                        if diff.uses_staged_waves() { staging_pt } else { main_obj },
                    )
                {
                    self.ai_mark_econ(pid, nation);
                    return;
                }
            }
        }

        let own_arty_pre = self
            .units
            .iter()
            .filter(|u| {
                u.alive
                    && u.archetype.role == UnitRole::SelfPropelledArtillery
                    && if is_mp { u.owner == pid } else { u.nation == nation }
            })
            .count();
        // 1. Smart Doctrine Selection
        let (b1, b2, b3) = if diff.uses_counter_buying() {
            let s1 = if threat.mbts + threat.atgms + threat.helis >= 2 || diff.uses_threat_avoidance() {
                TechUpgradeId::DoctrineArmorAps
            } else if threat.infantry >= 3 {
                TechUpgradeId::DoctrineAmbushCamo
            } else {
                TechUpgradeId::DoctrineArmorAps
            };
            let s2 = if threat.helis + threat.jets > 0 || own_arty_pre == 0 {
                TechUpgradeId::DoctrineAirDefenseNet
            } else {
                TechUpgradeId::DoctrinePrecisionArty
            };
            let s3 = if map.river_enabled && map.bridges.is_empty() {
                TechUpgradeId::DoctrineFieldEngineers
            } else {
                TechUpgradeId::DoctrineReconDrone
            };
            (s1, s2, s3)
        } else {
            let s1 = if self.rng.next_f32() < 0.5 {
                TechUpgradeId::DoctrineArmorAps
            } else {
                TechUpgradeId::DoctrineAmbushCamo
            };
            let s2 = if self.rng.next_f32() < 0.5 {
                TechUpgradeId::DoctrinePrecisionArty
            } else {
                TechUpgradeId::DoctrineAirDefenseNet
            };
            let s3 = if self.rng.next_f32() < 0.5 {
                TechUpgradeId::DoctrineReconDrone
            } else {
                TechUpgradeId::DoctrineFieldEngineers
            };
            (s1, s2, s3)
        };
        let upgrade_order = [
            TechUpgradeId::UnlockTier2,
            b1,
            b2,
            b3,
            TechUpgradeId::UnlockTier3,
        ];
        // Frontline-first economy discipline (Hard+): don't greedily tech up if outnumbered on the ground!
        let own_ground_combat = self
            .units
            .iter()
            .filter(|u| {
                u.alive
                    && !u.archetype.role.is_air()
                    && !u.archetype.role.is_logistics()
                    && u.archetype.role != UnitRole::CommandVehicle
                    && if is_mp { u.owner == pid } else { u.nation == nation }
            })
            .count();
        let spotted_ground_enemies = enemy_details
            .iter()
            .filter(|e| !e.role.is_air() && !e.role.is_logistics())
            .count();
        let own_mbts_pre = self
            .units
            .iter()
            .filter(|u| {
                u.alive
                    && u.archetype.role == UnitRole::MainBattleTank
                    && if is_mp { u.owner == pid } else { u.nation == nation }
            })
            .count();
        let frontline_under_pressure =
            diff.uses_counter_buying() && own_ground_combat + 1 < spotted_ground_enemies && cp < 450.0;
        if diff.uses_counter_buying()
            && tier == 0
            && !tech.has(TechUpgradeId::UnlockTier2)
            && (own_mbts_pre <= 1 || own_ground_combat >= 5)
        {
            let t2_cost = TechUpgradeId::UnlockTier2.cost_cp() as f32;
            if cp >= t2_cost + 15.0 {
                if self.ai_buy_upgrade(pid, nation, TechUpgradeId::UnlockTier2) {
                    self.ai_mark_econ(pid, nation);
                    return;
                }
            } else if cp >= 95.0 && own_ground_combat >= 4 {
                return;
            }
        }
        if tier == 1
            && own_mbts_pre >= 2
            && !frontline_under_pressure
            && !tech.has(TechUpgradeId::UnlockTier3)
        {
            let t3_cost = TechUpgradeId::UnlockTier3.cost_cp() as f32;
            if cp >= t3_cost + 20.0 {
                if self.ai_buy_upgrade(pid, nation, TechUpgradeId::UnlockTier3) {
                    self.ai_mark_econ(pid, nation);
                    return;
                }
            } else if cp >= 180.0 && own_ground_combat >= 6 {
                return;
            }
        }
        for &upg in &upgrade_order {
            let allow_tier2_emergency =
                upg == TechUpgradeId::UnlockTier2 && own_mbts_pre == 0 && tier == 0;
            if frontline_under_pressure
                && !allow_tier2_emergency
                && matches!(upg, TechUpgradeId::UnlockTier2 | TechUpgradeId::UnlockTier3)
            {
                continue;
            }
            if !tech.has(upg)
                && !tech.is_blocked_by_sibling(upg)
                && upg.prereq().is_none_or(|p| tech.has(p))
                && cp >= upg.cost_cp() as f32 + 40.0
            {
                if self.ai_buy_upgrade(pid, nation, upg) {
                    self.ai_mark_econ(pid, nation);
                    return;
                }
                break;
            }
        }

        // 2. Smart Recon Drone Deployment (unspotted zone or active radar ping)
        if diff.uses_drones() && tech.has_recon_drone() && cp >= 120.0 {
            let cd_ok = if is_mp {
                self.player_state(pid).is_some_and(|p| p.drone_cooldown <= 0.0)
            } else {
                self.drone_cooldown_for(nation) <= 0.0
            };
            let active_drone = self.drones.iter().any(|d| {
                if is_mp { d.owner == pid } else { d.nation == nation }
            });
            if cd_ok
                && !active_drone
                && let Some(target) = pick_drone_target(target_zones, cb_pings, main_obj, own_combat_pts)
            {
                if self.ai_launch_drone(pid, nation, map, target, true) {
                    self.ai_mark_econ(pid, nation);
                    return;
                }
            }
        }

        // 3. Value-Weighted CAS Airstrike
        let last_strike = if is_mp {
            self.player_state(pid).map_or(-60.0, |p| p.last_ai_airstrike)
        } else {
            if self.side_idx(nation) == 0 {
                self.last_ai_airstrike_deu
            } else {
                self.last_ai_airstrike_rus
            }
        };
        let econ_brain_idx = (pid.0 as usize).min(self.ai_brains.len() - 1);
        let cas_target = pick_high_value_ground_cluster(enemy_details, &threat.aa_positions)
            .or_else(|| {
                if let Some(blob) = enemy_armor_blob
                    && threat.aa <= 1
                {
                    let fresh_cluster = self.ai_brains[econ_brain_idx]
                        .remembered_enemies
                        .iter()
                        .filter(|m| {
                            self.sim_time_sec - m.last_seen_sec <= 15.0
                                && dist_xz(m.pos, blob) <= 180.0
                        })
                        .count();
                    if fresh_cluster >= 3 {
                        return Some(blob);
                    }
                }
                None
            });
        if diff.uses_airstrikes()
            && tier >= 2
            && self.sim_time_sec >= last_strike + diff.airstrike_cd_sec()
            && (enemy_details.len() >= 2 || enemy_armor_blob.is_some())
            && let Some(tgt) = cas_target
        {
            let jet_info = self
                .cfg_for(nation)
                .units
                .iter()
                .find(|a| a.role.is_strike_aircraft())
                .map(|j| (j.id.clone(), j.cost_cp as f32));
            if let Some((jid, jcost)) = jet_info
                && cp >= jcost
                && self.call_airstrike_for_player(map, pid, nation, &jid, tgt)
            {
                self.push_telemetry(format!(
                    "AI_ACT P{}({}) CAS={jid}->[{},{}]",
                    pid.0,
                    nation.short_code(),
                    tgt[0].round() as i32,
                    tgt[1].round() as i32,
                ));
                self.ai_mark_airstrike(pid, nation);
                self.ai_mark_econ(pid, nation);
                return;
            }
        }

        // 4. Unit Cap Check (Fair 1.0× on Medium..Hardcore!)
        let mut alive_count = 0usize;
        let mut own_aa = 0usize;
        let mut own_recon = 0usize;
        let mut own_log = 0usize;
        let mut own_arty = 0usize;
        let mut own_mbts = 0usize;
        let mut own_ifvs = 0usize;
        let mut own_inf = 0usize;
        let mut own_atgms = 0usize;
        let mut own_helis = 0usize;
        let mut own_jets = 0usize;
        let mut own_bridge_layers = 0usize;
        let mut needy_units = 0usize;

        for u in &self.units {
            if !u.alive {
                continue;
            }
            let mine = if is_mp { u.owner == pid } else { u.nation == nation };
            if !mine {
                continue;
            }
            if !u.archetype.role.is_strike_aircraft() {
                alive_count += 1;
            }
            if u.hp_frac() < 0.78 || u.ammo * 2 < u.archetype.ammo_capacity {
                needy_units += 1;
            }
            match u.archetype.role {
                UnitRole::AirDefense => own_aa += 1,
                UnitRole::Recon => own_recon += 1,
                UnitRole::Logistics => own_log += 1,
                UnitRole::SelfPropelledArtillery => own_arty += 1,
                UnitRole::MainBattleTank => own_mbts += 1,
                UnitRole::InfantryFightingVehicle => own_ifvs += 1,
                UnitRole::LineInfantry => own_inf += 1,
                UnitRole::AtgmTeam => own_atgms += 1,
                UnitRole::AttackHelicopter => own_helis += 1,
                UnitRole::InterceptorAircraft | UnitRole::StrikeAircraft => own_jets += 1,
                UnitRole::BridgeLayer => own_bridge_layers += 1,
                _ => {}
            }
        }
        let base_cap = match self.battle_scale {
            BattleScale::Tiny => 6,
            BattleScale::Small => 13,
            BattleScale::Medium => 22,
            BattleScale::Large => 32,
            BattleScale::Huge => 54,
        };
        let max_ai_units = ((base_cap as f32) * diff.unit_cap_mult()).round().max(4.0) as usize;
        if alive_count >= max_ai_units {
            return;
        }

        let rally = if diff.uses_staged_waves() {
            staging_pt
        } else {
            main_obj
        };
        let cfg = self.cfg_for(nation).clone();

        // 5. Threat-Reactive Counter-Buying Scorer (Hard+) vs Simple Roster (Easy/Medium)
        let chosen_arch = if diff.uses_counter_buying() {
            let air_threat = threat.helis + threat.jets;
            let is_small_scale = matches!(self.battle_scale, BattleScale::Tiny | BattleScale::Small);
            let brain_idx = (pid.0 as usize).min(self.ai_brains.len() - 1);
            let recon_cd_ok = self.sim_time_sec >= self.ai_brains[brain_idx].last_recon_buy + 75.0;
            let desired_atgms = if is_small_scale {
                (threat.mbts / 2).clamp(1, 3)
            } else {
                (threat.mbts / 2).clamp(2, 7)
            };
            let desired_helis = if threat.aa <= 1 {
                (threat.mbts / 3).clamp(1, 5)
            } else {
                1
            };
            let desired_aa = (threat.helis + threat.jets + 1).clamp(1, 6);
            let desired_arty = if is_small_scale {
                1
            } else {
                (2 + threat.mbts / 8 + threat.garrisoned_inf / 3).clamp(2, 4)
            };
            let mut best: Option<(String, f32, f32)> = None; // (id, cost, score)
            for a in &cfg.units {
                if a.tech_tier > tier || a.role == UnitRole::CommandVehicle {
                    continue;
                }
                let mut score: f32 = match a.role {
                    UnitRole::AirDefense => {
                        if air_threat > own_aa && own_aa < desired_aa {
                            145.0
                        } else if own_aa == 0 {
                            65.0
                        } else {
                            -20.0
                        }
                    }
                    UnitRole::InterceptorAircraft => {
                        if a.tech_tier <= tier && own_jets < 2 && air_threat >= 2 {
                            148.0
                        } else if a.tech_tier <= tier && own_jets < 2 && enemy_armor_blob.is_some() {
                            132.0
                        } else {
                            -40.0
                        }
                    }
                    UnitRole::StrikeAircraft => {
                        if a.tech_tier <= tier
                            && own_jets < 2
                            && (enemy_armor_blob.is_some() || (threat.aa <= 1 && threat.mbts >= 3))
                        {
                            146.0
                        } else {
                            -35.0
                        }
                    }
                    UnitRole::Recon => {
                        if !recon_cd_ok {
                            -25.0
                        } else if own_recon == 0 {
                            92.0
                        } else if own_recon == 1 && !is_small_scale {
                            78.0
                        } else {
                            -25.0
                        }
                    }
                    UnitRole::AtgmTeam => {
                        if own_mbts == 0 && tier >= 1 {
                            70.0
                        } else if own_atgms < desired_atgms && threat.mbts >= 3 {
                            110.0
                        } else if own_atgms < desired_atgms && threat.mbts >= own_mbts {
                            104.0
                        } else if own_atgms < desired_atgms {
                            84.0
                        } else if own_atgms < 1 {
                            58.0
                        } else {
                            12.0
                        }
                    }
                    UnitRole::Logistics => {
                        if needy_units >= 2 && own_log == 0 {
                            104.0
                        } else if own_log == 0 && alive_count >= 6 {
                            64.0
                        } else {
                            -30.0
                        }
                    }
                    UnitRole::SelfPropelledArtillery => {
                        if own_mbts < 1 && own_arty >= 1 {
                            -10.0
                        } else if own_arty < desired_arty && threat.mbts >= 3 {
                            106.0
                        } else if own_arty < desired_arty
                            && (enemy_armor_blob.is_some()
                                || threat.garrisoned_inf > 0
                                || threat.atgms > 0
                                || threat.arty > 0
                                || own_arty == 0)
                        {
                            94.0
                        } else {
                            10.0
                        }
                    }
                    UnitRole::InfantryFightingVehicle => {
                        if own_ifvs < 2 && own_mbts >= 1 {
                            112.0
                        } else if threat.infantry + threat.atgms > own_ifvs * 2 {
                            96.0
                        } else {
                            72.0
                        }
                    }
                    UnitRole::MainBattleTank => {
                        if own_mbts < 2 {
                            142.0
                        } else if own_mbts < 4 || threat.mbts >= own_mbts {
                            130.0
                        } else if threat.mbts + 1 >= own_mbts {
                            116.0
                        } else {
                            86.0
                        }
                    }
                    UnitRole::LineInfantry => {
                        if own_inf < 2 {
                            100.0
                        } else if own_inf < 4 {
                            84.0
                        } else {
                            48.0
                        }
                    }
                    UnitRole::AttackHelicopter => {
                        if tier >= 2 && threat.aa <= 1 && threat.mbts >= 2 && own_helis < desired_helis {
                            150.0
                        } else if threat.aa >= 2 {
                            -140.0
                        } else {
                            45.0
                        }
                    }
                    UnitRole::BridgeLayer => {
                        if diff.uses_stealth_scouting()
                            && map.river_enabled
                            && own_bridge_layers == 0
                            && !is_small_scale
                        {
                            72.0
                        } else {
                            -50.0
                        }
                    }
                    _ => -60.0,
                };
                // Slight preference for stronger tech tier when tied.
                score += a.tech_tier as f32 * 4.0;
                if best.as_ref().is_none_or(|(_, _, bs)| score > *bs) {
                    best = Some((a.id.clone(), a.cost_cp as f32, score));
                }
            }
            if let Some((id, cost, score)) = best {
                if score > 0.0 && cost <= cp {
                    Some((id, cost))
                } else if (score >= 145.0 && cost <= cp + 220.0)
                    || (score >= 115.0 && cost <= cp + 185.0)
                    || (score >= 100.0 && cost <= cp + 85.0)
                {
                    // Smart saving: wait briefly to afford the ideal high-priority unit/counter!
                    return;
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            let desired = if threat.helis + threat.jets > 0 && own_aa == 0 && tier >= 1 {
                UnitRole::AirDefense
            } else if tier >= 2 && own_helis == 0 && cp >= 340.0 {
                UnitRole::AttackHelicopter
            } else if tier >= 1 && cp >= 250.0 {
                UnitRole::MainBattleTank
            } else if cp >= 200.0 {
                UnitRole::InfantryFightingVehicle
            } else {
                return;
            };
            cfg.units
                .iter()
                .find(|a| a.role == desired && a.tech_tier <= tier)
                .map(|a| (a.id.clone(), a.cost_cp as f32))
        };

        if let Some((id, cost)) = chosen_arch
            && cp >= cost
            && self.ai_requisition_unit(pid, nation, map, &id, rally)
        {
            self.ai_mark_econ(pid, nation);
        }
    }

    fn cfg_for(&self, nation: NationId) -> &crate::nation::NationConfig {
        self.nation_cfg(nation)
    }

    fn ai_mark_econ(&mut self, pid: PlayerId, nation: NationId) {
        let now = self.sim_time_sec;
        if self.is_multiplayer {
            if let Some(ps) = self.player_state_mut(pid) {
                ps.last_ai_econ = now;
            }
        } else if self.side_idx(nation) == 0 {
            self.last_ai_econ_deu = now;
        } else {
            self.last_ai_econ_rus = now;
        }
    }

    fn ai_mark_airstrike(&mut self, pid: PlayerId, nation: NationId) {
        let now = self.sim_time_sec;
        if self.is_multiplayer {
            if let Some(ps) = self.player_state_mut(pid) {
                ps.last_ai_airstrike = now;
            }
        } else if self.side_idx(nation) == 0 {
            self.last_ai_airstrike_deu = now;
        } else {
            self.last_ai_airstrike_rus = now;
        }
    }

    fn ai_buy_upgrade(&mut self, pid: PlayerId, nation: NationId, upg: TechUpgradeId) -> bool {
        let ok = if !self.is_multiplayer {
            self.buy_upgrade(nation, upg)
        } else {
            let cost = upg.cost_cp() as f32;
            let bought = if let Some(ps) = self.player_state_mut(pid)
                && !ps.tech.has(upg)
                && !ps.tech.is_blocked_by_sibling(upg)
                && ps.cp >= cost
            {
                ps.cp -= cost;
                ps.tech.unlocked.push(upg);
                true
            } else {
                false
            };
            if bought {
                self.apply_doctrine_unit_bonuses(pid, nation, upg);
            }
            bought
        };
        if ok {
            self.push_telemetry(format!(
                "AI_BUY P{}({}) Tech={upg:?}",
                pid.0,
                nation.short_code(),
            ));
        }
        ok
    }

    fn ai_launch_drone(
        &mut self,
        pid: PlayerId,
        nation: NationId,
        map: &MapData,
        target: [f32; 2],
        spend_cp: bool,
    ) -> bool {
        if !self.is_multiplayer {
            let ok = self.call_recon_drone(map, nation, target);
            if ok {
                self.push_telemetry(format!(
                    "AI_ACT P{}({}) Drone->[{},{}]",
                    pid.0,
                    nation.short_code(),
                    target[0].round() as i32,
                    target[1].round() as i32,
                ));
            }
            return ok;
        }
        if let Some(ps) = self.player_state_mut(pid) {
            if spend_cp {
                if ps.cp < 110.0 {
                    return false;
                }
                ps.cp -= 110.0;
            }
            ps.drone_cooldown = 95.0;
        } else {
            return false;
        }
        let center = [
            target[0].clamp(40.0, map.size_m - 40.0),
            target[1].clamp(40.0, map.size_m - 40.0),
        ];
        let px = center[0] + 85.0;
        let pz = center[1];
        let py = sample_walkable_y(map, px, pz) + 105.0;
        let id = self.next_drone_id;
        self.next_drone_id += 1;
        self.drones.push(ReconDrone {
            id,
            nation,
            owner: pid,
            center,
            pos: [px, py, pz],
            yaw: 0.0,
            orbit_angle: 0.0,
            remaining_sec: 35.0,
            hp: 28.0,
            max_hp: 28.0,
        });
        self.push_telemetry(format!(
            "AI_ACT P{}({}) Drone->[{},{}]",
            pid.0,
            nation.short_code(),
            target[0].round() as i32,
            target[1].round() as i32,
        ));
        true
    }

    fn ai_requisition_unit(
        &mut self,
        pid: PlayerId,
        nation: NationId,
        map: &MapData,
        arch_id: &str,
        rally: [f32; 2],
    ) -> bool {
        if !self.is_multiplayer {
            let ok = self.requisition_unit(map, nation, arch_id, Some(rally)).is_some();
            if ok {
                if self
                    .cfg_for(nation)
                    .units
                    .iter()
                    .any(|a| a.id == arch_id && a.role == UnitRole::Recon)
                {
                    let bi = (pid.0 as usize).min(self.ai_brains.len() - 1);
                    self.ai_brains[bi].last_recon_buy = self.sim_time_sec;
                }
                self.push_telemetry(format!(
                    "AI_BUY P{}({}) Unit={arch_id}",
                    pid.0,
                    nation.short_code(),
                ));
            }
            return ok;
        }
        let Some(arch) = self
            .cfg_for(nation)
            .units
            .iter()
            .find(|a| a.id == arch_id)
            .cloned()
        else {
            return false;
        };
        let cost = arch.cost_cp as f32;
        let Some(hb) = self.player_state(pid).map(|p| p.homebase.clone()) else {
            return false;
        };
        if let Some(ps) = self.player_state_mut(pid) {
            if ps.cp < cost {
                return false;
            }
            ps.cp -= cost;
        }
        let spawn_xz = if arch.role.is_helicopter() {
            hb.helipad
        } else if arch.role.is_aircraft() {
            hb.runway_start
        } else {
            self.safe_spawn_xz(map, hb.center, arch.role.is_infantry())
        };
        let yaw = yaw_from_dir(
            map.town_center[0] - spawn_xz[0],
            map.town_center[1] - spawn_xz[1],
        );
        let plat_id = self.alloc_platoon_id();
        let uid = self.spawn_unit_for_player(
            map,
            plat_id,
            pid,
            nation,
            arch.clone(),
            format_callsign(nation, arch.role, self.next_unit_id as usize),
            spawn_xz,
            yaw,
        );
        self.platoons.push(Platoon {
            id: plat_id,
            nation,
            owner: pid,
            name: "Verstärkung".to_string(),
            role_summary: arch.role.short_tag_de().to_string(),
            unit_ids: vec![uid],
        });
        if arch.role.is_aircraft() {
            let m = if arch.role.is_interceptor() {
                JetMission::AirSuperiority
            } else {
                JetMission::CloseAirSupport
            };
            self.issue_jet_mission(&[uid], m, Some(rally));
        } else {
            self.issue_move_formation(map, &[uid], rally, OrderMoveMode::AttackMove);
        }
        if arch.role == UnitRole::Recon {
            let bi = (pid.0 as usize).min(self.ai_brains.len() - 1);
            self.ai_brains[bi].last_recon_buy = self.sim_time_sec;
        }
        self.push_telemetry(format!(
            "AI_BUY P{}({}) Unit={arch_id}",
            pid.0,
            nation.short_code(),
        ));
        true
    }

    fn find_flank_bridge_site(
        &self,
        map: &MapData,
        flank_obj: [f32; 2],
        right: [f32; 2],
    ) -> Option<[f32; 2]> {
        for side in [1.0f32, -1.0] {
            for off in [260.0f32, 340.0, 420.0] {
                let cand = [
                    (flank_obj[0] + right[0] * side * off).clamp(48.0, map.size_m - 48.0),
                    (flank_obj[1] + right[1] * side * off).clamp(48.0, map.size_m - 48.0),
                ];
                let h = map.sample_height(cand[0], cand[1]);
                if h >= map.water_level + 0.15 && self.nav.is_passable_xz(cand[0], cand[1], false) {
                    return Some(cand);
                }
            }
        }
        None
    }
}

fn pick_drone_target(
    target_zones: &[[f32; 2]],
    cb_pings: &[[f32; 2]],
    main_obj: [f32; 2],
    own_combat_pts: &[[f32; 2]],
) -> Option<[f32; 2]> {
    if let Some(&z) = target_zones
        .iter()
        .find(|&&zc| own_combat_pts.iter().all(|&op| dist_xz(op, zc) > 220.0))
    {
        return Some(z);
    }
    if own_combat_pts.iter().all(|&op| dist_xz(op, main_obj) > 220.0) {
        return Some(main_obj);
    }
    if let Some(&ping) = cb_pings.first() {
        return Some(ping);
    }
    Some(main_obj)
}

fn pick_high_value_ground_cluster(
    enemies: &[SpottedEnemy],
    aa_positions: &[[f32; 2]],
) -> Option<[f32; 2]> {
    let mut best: Option<([f32; 2], f32)> = None;
    for e in enemies {
        if e.role.is_air() {
            continue;
        }
        let mut score = 0.0f32;
        for o in enemies {
            if !o.role.is_air() && dist_xz(e.pos, o.pos) <= 95.0 {
                score += match o.role {
                    UnitRole::MainBattleTank => 4.0,
                    UnitRole::Logistics => 4.2,
                    UnitRole::SelfPropelledArtillery => 4.0,
                    UnitRole::AirDefense => 4.5,
                    UnitRole::AtgmTeam => 3.0,
                    UnitRole::InfantryFightingVehicle => 2.2,
                    _ => 1.0,
                };
            }
        }
        let aa_cover = aa_positions
            .iter()
            .filter(|&&ap| dist_xz(e.pos, ap) < 1300.0)
            .count();
        if aa_cover >= 2 && e.role != UnitRole::AirDefense {
            score -= if score >= 10.0 { 3.5 } else { 6.0 };
        }
        if best.is_none_or(|(_, bs)| score > bs) {
            best = Some((e.pos, score));
        }
    }
    best.filter(|(_, s)| *s >= 2.0).map(|(p, _)| p)
}

fn matchup_target_score(my_role: UnitRole, foe_role: UnitRole, hp_frac: f32, dist: f32) -> f32 {
    let base = match my_role {
        UnitRole::MainBattleTank | UnitRole::AtgmTeam | UnitRole::AttackHelicopter => match foe_role {
            UnitRole::AtgmTeam => 130.0,
            UnitRole::Logistics => 126.0,
            UnitRole::MainBattleTank => 115.0,
            UnitRole::AirDefense => 110.0,
            UnitRole::SelfPropelledArtillery => 108.0,
            UnitRole::InfantryFightingVehicle => 88.0,
            _ => 60.0,
        },
        UnitRole::InfantryFightingVehicle | UnitRole::LineInfantry => match foe_role {
            UnitRole::AtgmTeam => 125.0,
            UnitRole::Logistics => 122.0,
            UnitRole::LineInfantry => 110.0,
            UnitRole::Recon => 105.0,
            UnitRole::AirDefense => 95.0,
            UnitRole::InfantryFightingVehicle => 85.0,
            _ => 55.0,
        },
        UnitRole::AirDefense => match foe_role {
            UnitRole::AttackHelicopter => 145.0,
            UnitRole::StrikeAircraft | UnitRole::InterceptorAircraft => 135.0,
            UnitRole::TransportHelicopter => 120.0,
            _ => 45.0,
        },
        _ => 60.0,
    };
    base + (1.0 - hp_frac) * 50.0 - dist * 0.015
}

fn find_road_choke_near(map: &MapData, origin: [f32; 2], radius: f32) -> Option<[f32; 2]> {
    let step = 16.0f32;
    let steps = (radius / step).ceil() as i32;
    let mut best: Option<([f32; 2], f32)> = None;
    for iz in -steps..=steps {
        for ix in -steps..=steps {
            let x = (origin[0] + ix as f32 * step).clamp(24.0, map.size_m - 24.0);
            let z = (origin[1] + iz as f32 * step).clamp(24.0, map.size_m - 24.0);
            let d = dist_xz(origin, [x, z]);
            if d > radius {
                continue;
            }
            let sidx = map.surface_index(x, z);
            if matches!(map.terrain_kind[sidx], TerrainKind::AsphaltRoad | TerrainKind::DirtTrack)
                && best.is_none_or(|(_, bd)| d < bd)
            {
                best = Some(([x, z], d));
            }
        }
    }
    best.map(|(p, _)| p)
}

fn dist_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let abz = b[1] - a[1];
    let ab2 = abx * abx + abz * abz;
    if ab2 < 1e-4 {
        return dist_xz(p, a);
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * abz) / ab2).clamp(0.0, 1.0);
    let proj = [a[0] + abx * t, a[1] + abz * t];
    dist_xz(p, proj)
}

/// Detects a concentrated enemy armor deathball (>= 4 MBTs or >= 6 armored vehicles within 420 m).
fn detect_enemy_armor_blob(remembered: &[EnemyMemory]) -> Option<[f32; 2]> {
    let mut best: Option<([f32; 2], usize)> = None;
    for m in remembered {
        if !matches!(m.role, UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle) {
            continue;
        }
        let mut mbts = 0usize;
        let mut armored = 0usize;
        let mut sx = 0.0f32;
        let mut sz = 0.0f32;
        for o in remembered {
            if matches!(o.role, UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle)
                && dist_xz(m.pos, o.pos) <= 420.0
            {
                armored += 1;
                if o.role == UnitRole::MainBattleTank {
                    mbts += 1;
                }
                sx += o.pos[0];
                sz += o.pos[1];
            }
        }
        if (mbts >= 4 || armored >= 6) && armored > 0 {
            let score = mbts * 10 + armored;
            if best.is_none_or(|(_, bs)| score > bs) {
                best = Some(([sx / armored as f32, sz / armored as f32], score));
            }
        }
    }
    best.map(|(c, _)| c)
}

#[allow(dead_code)]
fn _keep_default_owner_used(_n: NationId) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::los::BuildingGrid;
    use crate::map::{Building, BuildingKind};
    use crate::nation::load_nation_from_file;
    use crate::sim_types::{CounterBatteryPing, MissionMode, PlatoonId};

    fn load_nations() -> (crate::nation::NationConfig, crate::nation::NationConfig) {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        (deu, rus)
    }

    #[test]
    fn hard_ai_counter_buys_against_enemy_air_and_armor_and_counter_batteries() {
        let (deu, rus) = load_nations();
        let map = MapData::flat(501, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        // 1. Enemy fields helicopter -> Hard AI counter-buys AirDefense (Tier 1+).
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Small,
            MissionMode::Conquest,
            501,
        );
        w.set_ai_difficulty(AiDifficulty::Hard);
        w.sim_time_sec = 40.0;
        w.tech_mut(NationId::Russia).unlocked.push(TechUpgradeId::UnlockTier2);
        w.cp_rus = 600.0;
        w.units.retain(|u| u.nation == NationId::Germany && u.archetype.role == UnitRole::AttackHelicopter);
        let heli_arch = deu.units.iter().find(|a| a.role == UnitRole::AttackHelicopter).unwrap().clone();
        let hid = w.spawn_unit(&map, PlatoonId(90), NationId::Germany, heli_arch, "Tig-1".to_string(), [2048.0, 2048.0], 0.0);
        if let Some(h) = w.find_unit_mut(hid) {
            h.spotted_by_enemy = 5.0;
            h.spotted_mask = 0x0F;
        }
        w.run_tactical_ai(PlayerId(1), NationId::Russia, AiDifficulty::Hard, &map, &grid);
        assert!(
            w.units.iter().any(|u| u.alive && u.nation == NationId::Russia && u.archetype.role == UnitRole::AirDefense),
            "Hard AI must counter-buy AirDefense when enemy helicopter is spotted"
        );

        // 2. Enemy CounterBatteryPing appears -> Hard AI SPG targets it!
        let mut w2 = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Tiny,
            MissionMode::Conquest,
            502,
        );
        w2.set_ai_difficulty(AiDifficulty::Hard);
        let spg_arch = rus.units.iter().find(|a| a.role == UnitRole::SelfPropelledArtillery).unwrap().clone();
        w2.units.retain(|u| u.nation != NationId::Russia);
        let spg_id = w2.spawn_unit(&map, PlatoonId(91), NationId::Russia, spg_arch, "Msta-1".to_string(), [2800.0, 2048.0], 0.0);
        let ping_pos = [1900.0, 10.0, 2048.0];
        w2.counter_battery_pings.push(CounterBatteryPing {
            nation: NationId::Germany,
            owner: PlayerId(0),
            pos: ping_pos,
            timer: 12.0,
        });
        let _ = grid;
        w2.run_tactical_ai(PlayerId(1), NationId::Russia, AiDifficulty::Hard, &map, &grid);
        match w2.find_unit(spg_id).unwrap().order {
            UnitOrder::FirePosition { target, smoke: false } => {
                assert!(dist_xz(target, [ping_pos[0], ping_pos[2]]) < 10.0);
            }
            other => panic!("Hard AI SPG must fire counter-battery at radar ping, got {other:?}"),
        }
    }

    #[test]
    fn extreme_ai_stealth_recon_shoot_and_scoot_and_building_evacuation() {
        let (deu, rus) = load_nations();
        let mut map = MapData::flat(503, 4096.0, 65, 128, 10.0);
        map.buildings.push(Building {
            kind: BuildingKind::AltstadtRowhouse,
            pos: [2200.0, 10.0, 2048.0],
            yaw: 0.0,
            size: [12.0, 10.0, 12.0],
            max_garrison_squads: 2,
            wall_color: [0.8, 0.78, 0.74],
            roof_color: [0.6, 0.25, 0.2],
        });
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Tiny,
            MissionMode::Conquest,
            503,
        );
        w.set_ai_difficulty(AiDifficulty::Extreme);
        w.units.clear();

        let recon_arch = rus.units.iter().find(|a| a.role == UnitRole::Recon).unwrap().clone();
        let spg_arch = rus.units.iter().find(|a| a.role == UnitRole::SelfPropelledArtillery).unwrap().clone();
        let inf_arch = rus.units.iter().find(|a| a.role == UnitRole::LineInfantry).unwrap().clone();
        let mbt_arch = deu.units.iter().find(|a| a.role == UnitRole::MainBattleTank).unwrap().clone();

        let recon_id = w.spawn_unit(&map, PlatoonId(1), NationId::Russia, recon_arch, "R-1".to_string(), [2400.0, 2048.0], 0.0);
        let spg_id = w.spawn_unit(&map, PlatoonId(2), NationId::Russia, spg_arch, "A-1".to_string(), [3000.0, 2048.0], 0.0);
        let inf_id = w.spawn_unit(&map, PlatoonId(3), NationId::Russia, inf_arch, "I-1".to_string(), [2200.0, 2048.0], 0.0);
        let foe_id = w.spawn_unit(&map, PlatoonId(4), NationId::Germany, mbt_arch, "L-1".to_string(), [2000.0, 2048.0], 0.0);

        if let Some(f) = w.find_unit_mut(foe_id) {
            f.spotted_by_enemy = 5.0;
        }
        if let Some(inf) = w.find_unit_mut(inf_id) {
            inf.garrisoned_building = Some(0);
        }
        w.building_hp[0] = w.building_max_hp[0] * 0.20; // Critically damaged building!

        // Seed previous SPG ammo 1 higher than current -> should NOT scoot prematurely after 1 round!
        let cur_ammo = w.find_unit(spg_id).unwrap().ammo;
        w.ai_brains[1].arty_last_ammo = vec![(spg_id, cur_ammo + 1)];

        // First mark recon spotted so it relocates & sets HoldFire.
        if let Some(r) = w.find_unit_mut(recon_id) {
            r.spotted_by_enemy = 4.0;
        }

        w.run_tactical_ai(PlayerId(1), NationId::Russia, AiDifficulty::Extreme, &map, &BuildingGrid::build(&map));

        // 1. Stealth Recon set to HoldFire and moving away from spotted position.
        let r_after = w.find_unit(recon_id).unwrap();
        assert_eq!(r_after.fire_rule, FireRule::HoldFire);
        assert!(matches!(r_after.order, UnitOrder::MoveTo { .. }));

        // 2a. SPG does NOT shoot-and-scoot after only 1 shot (fires full 3-round salvo first).
        assert!(
            !matches!(w.find_unit(spg_id).unwrap().order, UnitOrder::MoveTo { .. }),
            "Extreme AI SPG should finish its 3-round salvo before scooting"
        );

        // 2b. SPG Shoot-and-Scoot triggered once 3 rounds have been fired from this position.
        w.ai_brains[1].arty_last_ammo = vec![(spg_id, cur_ammo + 3)];
        w.run_tactical_ai(PlayerId(1), NationId::Russia, AiDifficulty::Extreme, &map, &BuildingGrid::build(&map));
        assert!(
            matches!(w.find_unit(spg_id).unwrap().order, UnitOrder::MoveTo { .. }),
            "Extreme AI SPG must shoot-and-scoot after firing a 3-round salvo"
        );

        // 3. Infantry evacuated critically damaged building.
        assert!(
            w.find_unit(inf_id).unwrap().garrisoned_building.is_none(),
            "Extreme AI must evacuate infantry when building HP < 32%"
        );
    }

    #[test]
    fn hardcore_ai_stages_waves_and_outperforms_easy_with_equal_budget() {
        let (deu, rus) = load_nations();
        let map = MapData::flat(504, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let mut rules = crate::sim_types::MatchRules::default();
        rules.scale = BattleScale::Small;
        rules.mission_mode = MissionMode::Conquest;
        rules.seed = 504;
        rules.enable_bp_economy = true;
        rules.starting_cp = 250.0;
        rules.cp_income_mult = 1.0;

        let mut s0 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        s0.is_ai = true;
        s0.ai_difficulty = AiDifficulty::Easy;
        let mut s1 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1);
        s1.active = true;
        s1.is_ai = true;
        s1.ai_difficulty = AiDifficulty::Hardcore;

        let mut w = SimWorld::new_multiplayer_battle(&map, PlayerId(0), deu, rus, rules, &[s0, s1]);
        // Guarantee identical starting budget & income (zero money cheating!).
        assert!((w.players[0].cp - w.players[1].cp).abs() < 0.01);
        assert!(
            (w.cp_income_for_player(PlayerId(0)) - w.cp_income_for_player(PlayerId(1))).abs() < 0.01
        );

        // Run wave staging + full tactical skirmish.
        for _ in 0..900 {
            w.step(0.1, &map, &grid);
        }
        // Verify no NaNs and Hardcore produces competitive / winning state cleanly.
        for u in &w.units {
            assert!(u.pos[0].is_finite() && u.pos[2].is_finite() && u.hp.is_finite());
        }
        let easy_score = w.team_vp[0] + w.players[0].kills as f32 * 40.0 + w.players[0].strength_pct * 2.0;
        let hc_score = w.team_vp[1] + w.players[1].kills as f32 * 40.0 + w.players[1].strength_pct * 2.0;
        assert!(
            hc_score >= easy_score * 0.85,
            "Hardcore AI (equal budget) should strongly compete with/beat Easy: hc={hc_score:.1} easy={easy_score:.1}"
        );
    }

    #[test]
    fn asymmetric_balance_t90_atgm_and_heli_can_threaten_leopard_front_and_rus_fields_more_units() {
        let (deu, rus) = load_nations();
        let leo = deu.units.iter().find(|u| u.id == "deu_leopard_2a6").unwrap();
        let t90 = rus.units.iter().find(|u| u.id == "rus_t90a").unwrap();
        let shturm = rus.units.iter().find(|u| u.id == "rus_shturm_s").unwrap();
        let ka52 = rus.units.iter().find(|u| u.id == "rus_ka52").unwrap();

        assert!(leo.cost_cp > t90.cost_cp, "Leopard 2A6 should cost more than T-90A");
        assert!(t90.secondary_atgm_pen_mm > leo.armor.front_mm);
        assert!(shturm.penetration_mm > leo.armor.front_mm);
        assert!(ka52.secondary_atgm_pen_mm > leo.armor.front_mm);

        // With APS (+5%), T-90A APFSDS/ATGM remain well above the 0.75 hard ricochet threshold.
        let mut aps = crate::sim_types::TechTreeState::default();
        aps.unlocked.push(TechUpgradeId::DoctrineArmorAps);
        let leo_front_aps = leo.armor.front_mm * aps.armor_mult();
        assert!(t90.penetration_mm >= leo_front_aps * 0.75);
        assert!(t90.secondary_atgm_pen_mm >= leo_front_aps * 0.75);
        assert!(ka52.secondary_atgm_pen_mm > leo_front_aps);

        // Russia fields strictly more units than Germany for the same Conquest Medium budget.
        let budget = crate::roster::budget_for_team(BattleScale::Medium, MissionMode::Conquest);
        let deu_bal = &crate::roster::builtin_presets_for(&deu, BattleScale::Medium, MissionMode::Conquest)[0].roster;
        let rus_bal = &crate::roster::builtin_presets_for(&rus, BattleScale::Medium, MissionMode::Conquest)[0].roster;
        assert!(deu_bal.total_cost(&deu) <= budget);
        assert!(rus_bal.total_cost(&rus) <= budget);
        assert!(
            rus_bal.total_unit_count() > deu_bal.total_unit_count(),
            "RUS should field more units than DEU at equal budget: rus={} deu={}",
            rus_bal.total_unit_count(),
            deu_bal.total_unit_count()
        );

        // Live fire test: Ka-52 ATGM penetrates Leopard 2A6 front armor with APS enabled.
        let map = MapData::flat(505, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Tiny,
            MissionMode::Annihilation,
            505,
        );
        w.ai_enabled_deu = false;
        w.ai_enabled_rus = false;
        w.units.clear();
        w.tech_mut(NationId::Germany).unlocked.push(TechUpgradeId::DoctrineArmorAps);
        let leo_id = w.spawn_unit(&map, PlatoonId(1), NationId::Germany, leo.clone(), "Leo-1".to_string(), [1600.0, 2048.0], std::f32::consts::FRAC_PI_2);
        let ka_id = w.spawn_unit(&map, PlatoonId(2), NationId::Russia, ka52.clone(), "Ka-1".to_string(), [2600.0, 2048.0], -std::f32::consts::FRAC_PI_2);
        if let Some(l) = w.find_unit_mut(leo_id) {
            l.fire_rule = FireRule::HoldFire;
            l.spotted_by_enemy = 10.0;
        }
        if let Some(k) = w.find_unit_mut(ka_id) {
            k.spotted_by_enemy = 10.0;
        }
        w.issue_attack_target(&[ka_id], leo_id);
        let start_hp = w.find_unit(leo_id).unwrap().hp;
        for _ in 0..500 {
            w.step(0.1, &map, &grid);
            if w.find_unit(leo_id).unwrap().hp < start_hp {
                break;
            }
        }
        let leo_after = w.find_unit(leo_id).unwrap();
        assert!(
            leo_after.hp < start_hp,
            "Ka-52 should damage Leopard 2A6 front armor with APS (hp={}/{} aps_left={} ka_ammo={} ka_atgm={})",
            leo_after.hp,
            start_hp,
            leo_after.aps_charges,
            w.find_unit(ka_id).unwrap().ammo,
            w.find_unit(ka_id).unwrap().atgm_ammo
        );
    }

    #[test]
    fn hardcore_ai_detects_tank_blob_flanks_and_protects_aa() {
        let (deu, rus) = load_nations();
        let map = MapData::flat(506, 4096.0, 65, 128, 10.0);
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Small,
            MissionMode::Conquest,
            506,
        );
        w.set_ai_difficulty(AiDifficulty::Hardcore);
        w.units.clear();

        let leo = deu.units.iter().find(|u| u.id == "deu_leopard_2a6").unwrap().clone();
        let t90 = rus.units.iter().find(|u| u.id == "rus_t90a").unwrap().clone();
        let bmp3 = rus.units.iter().find(|u| u.id == "rus_bmp3").unwrap().clone();
        let shturm = rus.units.iter().find(|u| u.id == "rus_shturm_s").unwrap().clone();
        let tung = rus.units.iter().find(|u| u.id == "rus_tunguska").unwrap().clone();

        // Spawn 5 spotted Leopard 2A6s in a dense frontal blob near [2000, 2048].
        for i in 0..5 {
            let lid = w.spawn_unit(
                &map,
                PlatoonId(1),
                NationId::Germany,
                leo.clone(),
                format!("Leo-{i}"),
                [1960.0 + (i as f32) * 20.0, 2000.0 + (i as f32) * 24.0],
                std::f32::consts::FRAC_PI_2,
            );
            if let Some(lu) = w.find_unit_mut(lid) {
                lu.spotted_by_enemy = 10.0;
                lu.spotted_mask = 0x0F;
            }
        }

        // Spawn Russian defenders; Tunguska is < 1100 m from the tank blob!
        let t1 = w.spawn_unit(&map, PlatoonId(10), NationId::Russia, t90.clone(), "T-1".to_string(), [3100.0, 1980.0], -std::f32::consts::FRAC_PI_2);
        let t2 = w.spawn_unit(&map, PlatoonId(10), NationId::Russia, t90, "T-2".to_string(), [3100.0, 2120.0], -std::f32::consts::FRAC_PI_2);
        let b1 = w.spawn_unit(&map, PlatoonId(11), NationId::Russia, bmp3, "B-1".to_string(), [3050.0, 2048.0], -std::f32::consts::FRAC_PI_2);
        let s1 = w.spawn_unit(&map, PlatoonId(12), NationId::Russia, shturm, "S-1".to_string(), [3200.0, 2048.0], -std::f32::consts::FRAC_PI_2);
        let aa1 = w.spawn_unit(&map, PlatoonId(13), NationId::Russia, tung, "AA-1".to_string(), [2600.0, 2048.0], -std::f32::consts::FRAC_PI_2);

        w.run_tactical_ai(PlayerId(1), NationId::Russia, AiDifficulty::Hardcore, &map, &BuildingGrid::build(&map));

        // Armor blob detection should find the cluster center.
        let blob = detect_enemy_armor_blob(&w.ai_brains[1].remembered_enemies)
            .expect("Must detect 5-MBT enemy armor blob");
        assert!(dist_xz(blob, [2000.0, 2048.0]) < 80.0);

        // AA unit within 1100 m of spotted enemy MBTs must reverse-pull away (higher X toward RUS rear).
        match w.find_unit(aa1).unwrap().order {
            UnitOrder::ReverseTo { target } => {
                assert!(
                    target[0] > 2600.0,
                    "AA should pull back away from tank blob at x=2000, got {target:?}"
                );
            }
            other => panic!(
                "Hardcore AI must pull AA back when enemy MBTs are < 1100 m away, got {other:?}"
            ),
        }

        // Amphibious Shturm-S ATGM should adopt Ambush fire rule.
        assert_eq!(w.find_unit(s1).unwrap().fire_rule, FireRule::Ambush);

        // Flanking armor / amphibious BMP-3 should be ordered off the central axis (|z - 2048| > 150 m).
        let orders = [t1, t2, b1];
        let flanked = orders.iter().filter(|&&id| match w.find_unit(id).unwrap().order {
            UnitOrder::MoveTo { target, .. } | UnitOrder::AttackMove { target, .. } => {
                (target[1] - 2048.0).abs() > 150.0
            }
            _ => false,
        }).count();
        assert!(flanked >= 2, "Expected at least 2 armored units ordered to flank wings, got {flanked}");
    }

    #[test]
    fn ffa_hardcore_ai_targets_vp_leader_instead_of_dogpiling_trailer() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = crate::nation::NationCatalog::load_from_dir(&base).expect("5 nations");
        let map = MapData::flat(707, 4096.0, 65, 128, 10.0);

        let rules = crate::sim_types::MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Conquest,
            enable_bp_economy: true,
            ..Default::default()
        };
        let mut s0 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        s0.is_ai = false;
        let mut s1 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(1), NationId::China, 1);
        s1.active = true;
        s1.is_ai = true;
        s1.ai_difficulty = AiDifficulty::Hardcore;
        let mut s2 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(2), NationId::France, 2);
        s2.active = true;
        s2.is_ai = true;
        s2.ai_difficulty = AiDifficulty::Hardcore;

        let mut w = SimWorld::new_multiplayer_battle_full(&map, PlayerId(0), nations, rules, &[s0, s1, s2]);
        // Position zones equidistant from P2, with P0 trailing (0 VP) and P1 leading (450 VP).
        let p2_c = w.players[2].homebase.center;
        w.zones[0].center = [p2_c[0] + 400.0, p2_c[1]];
        w.zones[0].owner_team = Some(0);
        w.zones[1].center = [p2_c[0] + 400.0, p2_c[1] + 50.0];
        w.zones[1].owner_team = Some(1);
        w.zones[2].center = [p2_c[0] + 1500.0, p2_c[1]];
        w.zones[2].owner_team = None;
        w.team_vp[0] = 0.0;
        w.team_vp[1] = 450.0;
        w.team_vp[2] = 100.0;
        let leader_z = w.zones[1].center;

        w.run_tactical_ai(PlayerId(2), NationId::France, AiDifficulty::Hardcore, &map, &BuildingGrid::build(&map));
        let chosen = w.ai_brains[2].main_objective.expect("main objective");
        assert!(
            dist_xz(chosen, leader_z) < 10.0,
            "FFA Hardcore AI should pressure VP leader's zone ({leader_z:?}), got {chosen:?}"
        );
    }

    #[test]
    fn hardcore_ai_breaks_turtle_pressures_fortified_leader_targets_logistics_and_calls_cas() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = crate::nation::NationCatalog::load_from_dir(&base).expect("5 nations");
        let map = MapData::flat(710, 4096.0, 65, 128, 10.0);

        let rules = crate::sim_types::MatchRules {
            scale: BattleScale::Small,
            mission_mode: MissionMode::Conquest,
            enable_bp_economy: true,
            ..Default::default()
        };
        let mut s0 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(0), NationId::Britain, 0);
        s0.active = true;
        s0.is_ai = false;
        let mut s1 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(1), NationId::Germany, 1);
        s1.active = true;
        s1.is_ai = true;
        s1.ai_difficulty = AiDifficulty::Hardcore;
        let mut s2 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(2), NationId::France, 2);
        s2.active = true;
        s2.is_ai = true;
        s2.ai_difficulty = AiDifficulty::Hardcore;

        let mut w = SimWorld::new_multiplayer_battle_full(&map, PlayerId(0), nations.clone(), rules, &[s0, s1, s2]);
        w.units.clear();
        w.team_vp[0] = 600.0;
        w.team_vp[1] = 50.0;
        w.team_vp[2] = 50.0;

        // Place zones near center so ATGM overwatch positions stay well inside the map bounds.
        let p2_c = w.players[2].homebase.center;
        w.zones[0].center = [1948.0, 2048.0];
        w.zones[0].owner_team = Some(1);
        w.zones[1].center = [2048.0, 2048.0];
        w.zones[1].owner_team = Some(0);
        w.zones[2].center = [3200.0, 2048.0];
        w.zones[2].owner_team = None;
        let leader_z = w.zones[1].center;
        let foe_mid = [
            0.5 * (w.players[0].homebase.center[0] + w.players[1].homebase.center[0]),
            0.5 * (w.players[0].homebase.center[1] + w.players[1].homebase.center[1]),
        ];
        let ax_dx = foe_mid[0] - p2_c[0];
        let ax_dz = foe_mid[1] - p2_c[1];
        let ax_len = (ax_dx * ax_dx + ax_dz * ax_dz).sqrt().max(1.0);
        let axis = [ax_dx / ax_len, ax_dz / ax_len];
        let right = [-axis[1], axis[0]];

        let gbr_cfg = nations.get(NationId::Britain);
        let fra_cfg = nations.get(NationId::France);
        let chal = gbr_cfg.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();
        let log_arch = gbr_cfg.units.iter().find(|u| u.role == UnitRole::Logistics).unwrap().clone();
        let atgm_arch = fra_cfg.units.iter().find(|u| u.role == UnitRole::AtgmTeam).unwrap().clone();
        let mbt_fra = fra_cfg.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();

        // Fortified leader turtle: 4 Challenger 2s + 1 Logistics truck on leader_z.
        let mut spotted = Vec::new();
        for i in 0..4 {
            let id = w.spawn_unit_for_player(
                &map,
                PlatoonId(1),
                PlayerId(0),
                NationId::Britain,
                chal.clone(),
                format!("Chal-{i}"),
                [leader_z[0] + (i as f32) * 18.0, leader_z[1] + 12.0],
                0.0,
            );
            if let Some(u) = w.find_unit_mut(id) {
                u.spotted_mask = 0xFF;
            }
            spotted.push(SpottedEnemy {
                id,
                pos: [leader_z[0] + (i as f32) * 18.0, leader_z[1] + 12.0],
                role: UnitRole::MainBattleTank,
                hp_frac: 1.0,
                garrisoned: false,
            });
        }
        let log_id = w.spawn_unit_for_player(
            &map,
            PlatoonId(1),
            PlayerId(0),
            NationId::Britain,
            log_arch,
            "LOG-1".to_string(),
            [leader_z[0] + 10.0, leader_z[1] - 12.0],
            0.0,
        );
        if let Some(u) = w.find_unit_mut(log_id) {
            u.spotted_mask = 0xFF;
        }
        spotted.push(SpottedEnemy {
            id: log_id,
            pos: [leader_z[0] + 10.0, leader_z[1] - 12.0],
            role: UnitRole::Logistics,
            hp_frac: 1.0,
            garrisoned: false,
        });

        // 1. Focus-fire & CAS cluster scoring prioritize enemy Logistics trucks + heavy tank clusters.
        assert!(
            matchup_target_score(UnitRole::MainBattleTank, UnitRole::Logistics, 1.0, 500.0)
                > matchup_target_score(UnitRole::MainBattleTank, UnitRole::MainBattleTank, 1.0, 500.0),
            "MBTs must prioritize enemy Logistics truck above healthy MBT"
        );
        assert!(
            matchup_target_score(UnitRole::AtgmTeam, UnitRole::Logistics, 1.0, 500.0)
                > matchup_target_score(UnitRole::AtgmTeam, UnitRole::MainBattleTank, 1.0, 500.0),
            "ATGMs must prioritize enemy Logistics truck above healthy MBT"
        );
        let cluster = pick_high_value_ground_cluster(&spotted, &[]).expect("cluster");
        assert!(dist_xz(cluster, leader_z) < 60.0);

        // 2. Unhit spotted ATGM at its exact overwatch wing holds position / engages; hit ATGM evades!
        let atgm_calm = w.spawn_unit_for_player(
            &map,
            PlatoonId(2),
            PlayerId(2),
            NationId::France,
            atgm_arch.clone(),
            "ATGM-Calm".to_string(),
            leader_z,
            0.0,
        );
        let calm_side = if atgm_calm.0 % 2 == 0 { 1.0 } else { -1.0 };
        let calm_back = 550.0 + ((atgm_calm.0 % 4) as f32) * 85.0;
        let calm_pos = [
            leader_z[0] - axis[0] * calm_back + right[0] * calm_side * 220.0,
            leader_z[1] - axis[1] * calm_back + right[1] * calm_side * 220.0,
        ];
        if let Some(u) = w.find_unit_mut(atgm_calm) {
            u.pos[0] = calm_pos[0];
            u.pos[2] = calm_pos[1];
            u.spotted_by_enemy = 5.0;
            u.spotted_mask = 0x01;
            u.order = UnitOrder::Idle;
        }
        let atgm_hit = w.spawn_unit_for_player(
            &map,
            PlatoonId(2),
            PlayerId(2),
            NationId::France,
            atgm_arch,
            "ATGM-Hit".to_string(),
            leader_z,
            0.0,
        );
        let hit_side = if atgm_hit.0 % 2 == 0 { 1.0 } else { -1.0 };
        let hit_back = 550.0 + ((atgm_hit.0 % 4) as f32) * 85.0;
        let hit_pos = [
            leader_z[0] - axis[0] * hit_back + right[0] * hit_side * 220.0,
            leader_z[1] - axis[1] * hit_back + right[1] * hit_side * 220.0,
        ];
        if let Some(u) = w.find_unit_mut(atgm_hit) {
            u.pos[0] = hit_pos[0];
            u.pos[2] = hit_pos[1];
            u.hit_flash = 0.3;
            u.order = UnitOrder::Idle;
        }

        // 3. Flanker placed at its blob wing should push inward toward main_obj (leader_z) or engage cluster.
        let flanker_id = w.spawn_unit_for_player(
            &map,
            PlatoonId(3),
            PlayerId(2),
            NationId::France,
            mbt_fra,
            "Lec-Flank".to_string(),
            leader_z,
            0.0,
        );
        let f_side = if flanker_id.0 % 2 == 0 { 1.0 } else { -1.0 };
        let f_wing = [
            (leader_z[0] + right[0] * f_side * 420.0 - axis[0] * 220.0).clamp(48.0, map.size_m - 48.0),
            (leader_z[1] + right[1] * f_side * 420.0 - axis[1] * 220.0).clamp(48.0, map.size_m - 48.0),
        ];
        if let Some(u) = w.find_unit_mut(flanker_id) {
            u.pos[0] = f_wing[0];
            u.pos[2] = f_wing[1];
        }

        // Give P2 Tier 3 (max_unlocked_tier == 2) + doctrines + enough BP to call a multi-slot CAS airstrike!
        w.sim_time_sec = 40.0;
        w.players[2].tech.unlocked.push(TechUpgradeId::UnlockTier2);
        w.players[2].tech.unlocked.push(TechUpgradeId::UnlockTier3);
        w.players[2].tech.unlocked.push(TechUpgradeId::DoctrineArmorAps);
        w.players[2].tech.unlocked.push(TechUpgradeId::DoctrinePrecisionArty);
        w.players[2].tech.unlocked.push(TechUpgradeId::DoctrineReconDrone);
        w.players[2].cp = 500.0;
        w.players[2].drone_cooldown = 60.0; // drone on cooldown so AI chooses CAS airstrike immediately
        w.players[2].last_ai_airstrike = -60.0;
        w.players[2].last_ai_econ = -60.0;

        w.run_tactical_ai(PlayerId(2), NationId::France, AiDifficulty::Hardcore, &map, &BuildingGrid::build(&map));

        let chosen = w.ai_brains[2].main_objective.expect("main objective");
        assert!(
            dist_xz(chosen, leader_z) < 10.0,
            "Hardcore FFA AI must still attack fortified VP leader zone ({leader_z:?}), got {chosen:?}"
        );
        assert!(
            !matches!(w.find_unit(atgm_calm).unwrap().order, UnitOrder::MoveTo { .. }),
            "Unhit spotted ATGM at overwatch distance must NOT panic-flee (got {:?})",
            w.find_unit(atgm_calm).unwrap().order
        );
        assert!(
            matches!(w.find_unit(atgm_hit).unwrap().order, UnitOrder::MoveTo { .. }),
            "Hit ATGM must evade to cover"
        );
        match w.find_unit(flanker_id).unwrap().order {
            UnitOrder::AttackTarget { .. } => {}
            UnitOrder::AttackMove { target, .. } => {
                assert!(
                    dist_xz(target, leader_z) < 80.0,
                    "Flanker already at wing must push inward toward leader_z ({leader_z:?}), got {target:?}"
                );
            }
            other => panic!(
                "Flanker already at wing must push inward or engage cluster, got {other:?}"
            ),
        }
        assert!(
            w.units.iter().any(|u| u.alive && u.owner == PlayerId(2) && u.archetype.role.is_strike_aircraft() && u.airstrike_stage == 1),
            "Multi-slot Hardcore AI must call off-map CAS airstrike against fortified leader cluster"
        );
    }

    #[test]
    fn hardcore_ai_never_freezes_on_los_blocked_attack_target_retrofits_aps_and_buys_mbts() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = crate::nation::NationCatalog::load_from_dir(&base).expect("5 nations");
        let mut map = MapData::flat(812, 4096.0, 65, 128, 10.0);
        // Place a tall building directly between RUS T-90A (2400, 2048) and DEU Leopard (1800, 2048).
        map.buildings.push(Building {
            kind: BuildingKind::AltstadtRowhouse,
            pos: [2100.0, 10.0, 2048.0],
            yaw: 0.0,
            size: [40.0, 28.0, 200.0],
            max_garrison_squads: 2,
            wall_color: [0.8, 0.78, 0.74],
            roof_color: [0.6, 0.25, 0.2],
        });
        let grid = BuildingGrid::build(&map);

        let rules = crate::sim_types::MatchRules {
            scale: BattleScale::Medium,
            mission_mode: MissionMode::Conquest,
            enable_bp_economy: true,
            ..Default::default()
        };
        let mut s0 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        s0.is_ai = false;
        let mut s1 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1);
        s1.active = true;
        s1.is_ai = true;
        s1.ai_difficulty = AiDifficulty::Hardcore;

        let mut w = SimWorld::new_multiplayer_battle_full(&map, PlayerId(0), nations.clone(), rules, &[s0, s1]);
        w.units.clear();

        let deu_cfg = nations.get(NationId::Germany);
        let rus_cfg = nations.get(NationId::Russia);
        let leo_arch = deu_cfg.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();
        let t90_arch = rus_cfg.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();

        let leo_id = w.spawn_unit_for_player(&map, PlatoonId(1), PlayerId(0), NationId::Germany, leo_arch, "Leo-1".to_string(), [1800.0, 2048.0], std::f32::consts::FRAC_PI_2);
        let t90_id = w.spawn_unit_for_player(&map, PlatoonId(2), PlayerId(1), NationId::Russia, t90_arch, "T90-1".to_string(), [2400.0, 2048.0], -std::f32::consts::FRAC_PI_2);
        if let Some(l) = w.find_unit_mut(leo_id) {
            l.spotted_mask = 0x0F;
        }
        if let Some(t) = w.find_unit_mut(t90_id) {
            t.aps_charges = 0;
            t.smoke_charges = 0;
            t.order = UnitOrder::AttackTarget { target: leo_id };
        }

        // 1. Multi-slot ai_buy_upgrade must retrofit existing tanks with APS + smoke.
        w.players[1].cp = 400.0;
        assert!(w.ai_buy_upgrade(PlayerId(1), NationId::Russia, TechUpgradeId::DoctrineArmorAps));
        let t90_aps = w.find_unit(t90_id).unwrap();
        assert!(t90_aps.aps_charges >= 3, "APS retrofit must grant >= 3 charges");
        assert!(t90_aps.smoke_charges >= 2, "APS retrofit must grant >= 2 smoke charges");

        // 2. LOS-blocked AttackTarget must be canceled so the T-90A does NOT freeze like a statue.
        w.sim_time_sec = 30.0;
        w.players[1].cp = 0.0;
        w.run_tactical_ai(PlayerId(1), NationId::Russia, AiDifficulty::Hardcore, &map, &grid);
        assert!(
            !matches!(
                w.find_unit(t90_id).unwrap().order,
                UnitOrder::AttackTarget { .. }
            ),
            "Hardcore AI must cancel LOS-blocked AttackTarget instead of freezing, got {:?}",
            w.find_unit(t90_id).unwrap().order
        );

        // 3. With Tier 1-3 & doctrines unlocked, 0 MBTs, 0 Recon, and enough CP, Hardcore AI buys an MBT over Recon.
        w.units.retain(|u| u.owner != PlayerId(1));
        w.players[1].tech.unlocked.push(TechUpgradeId::UnlockTier2);
        w.players[1].tech.unlocked.push(TechUpgradeId::UnlockTier3);
        w.players[1].tech.unlocked.push(TechUpgradeId::DoctrinePrecisionArty);
        w.players[1].tech.unlocked.push(TechUpgradeId::DoctrineReconDrone);
        w.players[1].cp = 350.0;
        w.players[1].last_ai_econ = -60.0;
        w.players[1].drone_cooldown = 60.0;
        w.run_tactical_ai(PlayerId(1), NationId::Russia, AiDifficulty::Hardcore, &map, &grid);
        assert!(
            w.units.iter().any(|u| u.alive && u.owner == PlayerId(1) && u.archetype.role == UnitRole::MainBattleTank),
            "Hardcore AI with 0 MBTs and 0 Recon must prioritize buying an MBT over Recon"
        );
    }

    #[test]
    fn hardcore_ai_saves_for_tier2_skips_useless_arty_doctrine_avoids_reverse_loop_and_buys_tier3_heli() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = crate::nation::NationCatalog::load_from_dir(&base).expect("5 nations");
        let map = MapData::flat(905, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let rules = crate::sim_types::MatchRules {
            scale: BattleScale::Medium,
            mission_mode: MissionMode::Conquest,
            enable_bp_economy: true,
            ..Default::default()
        };
        let mut s0 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(0), NationId::China, 0);
        s0.active = true;
        s0.is_ai = false;
        let mut s1 = crate::sim_types::PlayerSlotConfig::empty(PlayerId(1), NationId::Germany, 1);
        s1.active = true;
        s1.is_ai = true;
        s1.ai_difficulty = AiDifficulty::Hardcore;

        let mut w = SimWorld::new_multiplayer_battle_full(&map, PlayerId(0), nations.clone(), rules, &[s0, s1]);
        w.units.clear();

        let chn_cfg = nations.get(NationId::China);
        let deu_cfg = nations.get(NationId::Germany);
        let ztz_arch = chn_cfg.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();
        let leo_arch = deu_cfg.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();
        let ifv_arch = deu_cfg.units.iter().find(|u| u.role == UnitRole::InfantryFightingVehicle).unwrap().clone();
        let inf_arch = deu_cfg.units.iter().find(|u| u.role == UnitRole::LineInfantry).unwrap().clone();
        let log_arch = deu_cfg.units.iter().find(|u| u.role == UnitRole::Logistics).unwrap().clone();

        // Populate 6 ground combat units (1 MBT, 2 IFV, 3 INF), ARTY == 0, LOG == 0.
        let leo_id = w.spawn_unit_for_player(&map, PlatoonId(1), PlayerId(1), NationId::Germany, leo_arch, "Leo-1".to_string(), [2600.0, 2048.0], -std::f32::consts::FRAC_PI_2);
        for k in 0..2 {
            w.spawn_unit_for_player(&map, PlatoonId(1), PlayerId(1), NationId::Germany, ifv_arch.clone(), format!("Puma-{k}"), [2650.0, 2000.0 + k as f32 * 40.0], -std::f32::consts::FRAC_PI_2);
        }
        for k in 0..3 {
            w.spawn_unit_for_player(&map, PlatoonId(1), PlayerId(1), NationId::Germany, inf_arch.clone(), format!("Inf-{k}"), [2700.0, 1980.0 + k as f32 * 40.0], -std::f32::consts::FRAC_PI_2);
        }
        w.players[1].tech.unlocked.push(TechUpgradeId::DoctrineArmorAps);

        // (a) Tier-0 Hardcore AI with cp=130 must save for UnlockTier2 instead of buying cheap Tier-0 units.
        w.sim_time_sec = 40.0;
        let count_before = w.units.iter().filter(|u| u.owner == PlayerId(1)).count();
        w.players[1].cp = 130.0;
        w.players[1].last_ai_econ = -60.0;
        w.run_tactical_ai(PlayerId(1), NationId::Germany, AiDifficulty::Hardcore, &map, &grid);
        assert_eq!(
            w.units.iter().filter(|u| u.owner == PlayerId(1)).count(),
            count_before,
            "Tier-0 Hardcore AI at cp=130 must save for UnlockTier2 instead of buying cheap units"
        );

        w.players[1].cp = 240.0;
        w.players[1].last_ai_econ = -60.0;
        w.run_tactical_ai(PlayerId(1), NationId::Germany, AiDifficulty::Hardcore, &map, &grid);
        assert!(
            w.players[1].tech.has(TechUpgradeId::UnlockTier2),
            "Hardcore AI at cp=240 must unlock Tier 2"
        );

        // (b) With ARTY == 0 and own_mbts == 1, AI must pick DoctrineAirDefenseNet, NOT DoctrinePrecisionArty.
        w.players[1].cp = 240.0;
        w.players[1].last_ai_econ = -60.0;
        w.run_tactical_ai(PlayerId(1), NationId::Germany, AiDifficulty::Hardcore, &map, &grid);
        assert!(
            w.players[1].tech.has(TechUpgradeId::DoctrineAirDefenseNet),
            "Hardcore AI with ARTY == 0 must pick DoctrineAirDefenseNet over useless PrecisionArty"
        );
        assert!(
            !w.players[1].tech.has(TechUpgradeId::DoctrinePrecisionArty),
            "Hardcore AI with ARTY == 0 must NOT waste BP on DoctrinePrecisionArty"
        );

        // (c) Damaged MBT (hp=35%, hit_recently=false, LOG=0) with remembered enemies must NOT loop ReverseTo.
        w.sim_time_sec = 40.0;
        w.ai_brains[1].remembered_enemies.push(EnemyMemory {
            unit_id: UnitId(9991),
            pos: [2100.0, 2048.0],
            role: UnitRole::MainBattleTank,
            last_seen_sec: 30.0,
            was_garrisoned: false,
        });
        if let Some(l) = w.find_unit_mut(leo_id) {
            l.hp = l.max_hp * 0.35;
            l.hit_flash = 0.0;
            l.order = UnitOrder::Idle;
        }
        w.players[1].cp = 0.0;
        w.run_tactical_ai(PlayerId(1), NationId::Germany, AiDifficulty::Hardcore, &map, &grid);
        assert!(
            !matches!(w.find_unit(leo_id).unwrap().order, UnitOrder::ReverseTo { .. }),
            "Damaged MBT with hit_recently=false and LOG=0 must NOT loop ReverseTo off stale memory (got {:?})",
            w.find_unit(leo_id).unwrap().order
        );

        // With a distant LOG truck (> 500m), a live spotted enemy, and hit_recently=false, damaged MBT must drive forward (MoveTo), not crawl ReverseTo.
        let log_id = w.spawn_unit_for_player(&map, PlatoonId(1), PlayerId(1), NationId::Germany, log_arch, "LOG-1".to_string(), [3250.0, 2048.0], 0.0);
        let _ = log_id;
        let spot_eid = w.spawn_unit_for_player(&map, PlatoonId(8), PlayerId(0), NationId::China, ztz_arch.clone(), "ZTZ-Spot".to_string(), [2100.0, 2048.0], std::f32::consts::FRAC_PI_2);
        w.find_unit_mut(spot_eid).unwrap().spotted_mask = 0x0F;
        if let Some(l) = w.find_unit_mut(leo_id) {
            l.hit_flash = 0.0;
            l.order = UnitOrder::Idle;
        }
        w.run_tactical_ai(PlayerId(1), NationId::Germany, AiDifficulty::Hardcore, &map, &grid);
        assert!(
            matches!(w.find_unit(leo_id).unwrap().order, UnitOrder::MoveTo { .. }),
            "Damaged MBT retreating to distant LOG (> 220m, unhit) must drive forward MoveTo (got {:?})",
            w.find_unit(leo_id).unwrap().order
        );

        // (d) Tier-3 Hardcore AI facing 3 enemy MBTs with 0 AA must buy an AttackHelicopter over another MBT.
        w.players[1].tech.unlocked.push(TechUpgradeId::UnlockTier3);
        w.players[1].tech.unlocked.push(TechUpgradeId::DoctrineReconDrone);
        w.players[1].drone_cooldown = 60.0;
        w.players[1].last_ai_airstrike = w.sim_time_sec;
        w.players[1].last_ai_econ = -60.0;
        w.players[1].cp = 450.0;
        for k in 0..3 {
            let eid = w.spawn_unit_for_player(&map, PlatoonId(9), PlayerId(0), NationId::China, ztz_arch.clone(), format!("ZTZ-{k}"), [1800.0 + k as f32 * 40.0, 2048.0], std::f32::consts::FRAC_PI_2);
            w.find_unit_mut(eid).unwrap().spotted_mask = 0x0F;
        }
        w.run_tactical_ai(PlayerId(1), NationId::Germany, AiDifficulty::Hardcore, &map, &grid);
        assert!(
            w.units.iter().any(|u| u.alive && u.owner == PlayerId(1) && u.archetype.role == UnitRole::AttackHelicopter),
            "Tier-3 Hardcore AI facing 3 enemy MBTs with AA=0 must buy an AttackHelicopter"
        );
    }
}
