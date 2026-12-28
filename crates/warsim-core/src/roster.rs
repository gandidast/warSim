use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::nation::{NationConfig, NationId, UnitRole};
use crate::sim_types::{BattleScale, MissionMode, TechUpgradeId};

pub const CUSTOM_PRESETS_PATH: &str = "data/presets/custom_teams.ron";

pub const MAX_GROUND_COUNT_PER_TYPE: u8 = 24;
pub const MAX_HELI_COUNT_PER_TYPE: u8 = 6;
pub const MAX_AIRSTRIKE_SORTIES: u8 = 5;

pub fn budget_for_team(scale: BattleScale, mode: MissionMode) -> u32 {
    if mode == MissionMode::Assault {
        match scale {
            BattleScale::Tiny => 950,
            BattleScale::Small => 2400,
            BattleScale::Medium => 3800,
            BattleScale::Large => 5600,
            BattleScale::Huge => 10200,
        }
    } else {
        match scale {
            BattleScale::Tiny => 750,
            BattleScale::Small => 2000,
            BattleScale::Medium => 3200,
            BattleScale::Large => 4800,
            BattleScale::Huge => 8500,
        }
    }
}

pub fn max_count_for_role(role: UnitRole) -> u8 {
    match role {
        UnitRole::AttackHelicopter => MAX_HELI_COUNT_PER_TYPE,
        UnitRole::TransportHelicopter => 4,
        UnitRole::InterceptorAircraft => 4,
        UnitRole::BridgeLayer => 3,
        UnitRole::StrikeAircraft => MAX_AIRSTRIKE_SORTIES,
        _ => MAX_GROUND_COUNT_PER_TYPE,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterEntry {
    pub archetype_id: String,
    pub count: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamRoster {
    pub nation: NationId,
    pub entries: Vec<RosterEntry>,
    #[serde(default)]
    pub airstrike_sorties: u8,
    #[serde(default)]
    pub doctrines: Vec<TechUpgradeId>,
}

impl TeamRoster {
    pub fn empty(nation: NationId) -> Self {
        Self {
            nation,
            entries: Vec::new(),
            airstrike_sorties: 0,
            doctrines: Vec::new(),
        }
    }

    pub fn count_of(&self, arch_id: &str) -> u8 {
        self.entries
            .iter()
            .find(|e| e.archetype_id == arch_id)
            .map_or(0, |e| e.count)
    }

    pub fn set_count(&mut self, arch_id: &str, count: u8) {
        if count == 0 {
            self.entries.retain(|e| e.archetype_id != arch_id);
            return;
        }
        if let Some(e) = self.entries.iter_mut().find(|e| e.archetype_id == arch_id) {
            e.count = count;
        } else {
            self.entries.push(RosterEntry {
                archetype_id: arch_id.to_string(),
                count,
            });
        }
    }

    pub fn total_cost(&self, cfg: &NationConfig) -> u32 {
        let units_cost: u32 = self
            .entries
            .iter()
            .filter_map(|e| {
                cfg.units
                    .iter()
                    .find(|a| a.id == e.archetype_id && !a.role.is_strike_aircraft())
                    .map(|a| a.cost_cp * e.count as u32)
            })
            .sum();
        let strike_cost = cfg
            .units
            .iter()
            .find(|a| a.role.is_strike_aircraft())
            .map_or(0, |a| a.cost_cp * self.airstrike_sorties as u32);
        units_cost + strike_cost
    }

    pub fn total_unit_count(&self) -> usize {
        self.entries.iter().map(|e| e.count as usize).sum()
    }

    pub fn combat_unit_count(&self, cfg: &NationConfig) -> usize {
        self.entries
            .iter()
            .filter_map(|e| {
                cfg.units
                    .iter()
                    .find(|a| a.id == e.archetype_id)
                    .filter(|a| !a.role.is_logistics() && !a.role.is_strike_aircraft())
                    .map(|_| e.count as usize)
            })
            .sum()
    }

    pub fn toggle_doctrine(&mut self, upg: TechUpgradeId) {
        if matches!(upg, TechUpgradeId::UnlockTier2 | TechUpgradeId::UnlockTier3) {
            return;
        }
        if let Some(pos) = self.doctrines.iter().position(|&d| d == upg) {
            self.doctrines.remove(pos);
            return;
        }
        if let Some(sib) = upg.exclusive_with() {
            self.doctrines.retain(|&d| d != sib);
        }
        self.doctrines.push(upg);
    }

    pub fn has_doctrine(&self, upg: TechUpgradeId) -> bool {
        self.doctrines.contains(&upg)
    }

    pub fn role_summary_de(&self, cfg: &NationConfig) -> String {
        let mut counts: Vec<(UnitRole, usize)> = Vec::new();
        for e in &self.entries {
            if e.count == 0 {
                continue;
            }
            if let Some(arch) = cfg.units.iter().find(|a| a.id == e.archetype_id) {
                if let Some((_, c)) = counts.iter_mut().find(|(r, _)| *r == arch.role) {
                    *c += e.count as usize;
                } else {
                    counts.push((arch.role, e.count as usize));
                }
            }
        }
        let mut parts: Vec<String> = counts
            .into_iter()
            .map(|(r, c)| format!("{c} {}", r.short_tag_de()))
            .collect();
        if self.airstrike_sorties > 0 {
            parts.push(format!("{} CAS", self.airstrike_sorties));
        }
        if parts.is_empty() {
            "Keine Einheiten".to_string()
        } else {
            parts.join(" · ")
        }
    }

    /// Trims the roster until `total_cost(cfg) <= budget`, preserving at least 1 combat unit.
    pub fn trim_to_budget(&mut self, cfg: &NationConfig, budget: u32) {
        while self.total_cost(cfg) > budget {
            if self.airstrike_sorties > 0 {
                self.airstrike_sorties -= 1;
                continue;
            }
            // Prefer trimming the most expensive unit that still leaves >= 1 combat unit.
            let candidate = self
                .entries
                .iter()
                .enumerate()
                .filter_map(|(idx, e)| {
                    if e.count == 0 {
                        return None;
                    }
                    let arch = cfg.units.iter().find(|a| a.id == e.archetype_id)?;
                    let is_combat = !arch.role.is_logistics() && !arch.role.is_strike_aircraft();
                    if is_combat && self.combat_unit_count(cfg) <= 1 {
                        return None;
                    }
                    Some((idx, arch.cost_cp, e.count))
                })
                .max_by_key(|&(_, cost, cnt)| (cost, cnt));
            let Some((idx, _, _)) = candidate else {
                break;
            };
            self.entries[idx].count = self.entries[idx].count.saturating_sub(1);
            if self.entries[idx].count == 0 {
                self.entries.remove(idx);
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeamPreset {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub builtin: bool,
    pub roster: TeamRoster,
}

fn find_id(cfg: &NationConfig, role: UnitRole) -> Option<&str> {
    cfg.units
        .iter()
        .find(|u| u.role == role)
        .map(|u| u.id.as_str())
}

fn add_role(roster: &mut TeamRoster, cfg: &NationConfig, role: UnitRole, count: u8) {
    if count == 0 {
        return;
    }
    if let Some(id) = find_id(cfg, role) {
        let cur = roster.count_of(id);
        roster.set_count(id, cur.saturating_add(count).min(max_count_for_role(role)));
    }
}

pub fn builtin_presets_for(
    cfg: &NationConfig,
    scale: BattleScale,
    mode: MissionMode,
) -> Vec<TeamPreset> {
    let budget = budget_for_team(scale, mode);
    let is_assault = mode == MissionMode::Assault;

    // 1. Ausgewogen
    let mut bal = TeamRoster::empty(cfg.id);
    match scale {
        BattleScale::Tiny => {
            add_role(&mut bal, cfg, UnitRole::MainBattleTank, 1);
            add_role(&mut bal, cfg, UnitRole::InfantryFightingVehicle, 1);
            add_role(&mut bal, cfg, UnitRole::LineInfantry, 1);
            add_role(&mut bal, cfg, UnitRole::Recon, 1);
            add_role(&mut bal, cfg, UnitRole::AtgmTeam, 1);
            if is_assault {
                add_role(&mut bal, cfg, UnitRole::LineInfantry, 1);
                add_role(&mut bal, cfg, UnitRole::Logistics, 1);
            }
        }
        BattleScale::Small => {
            add_role(&mut bal, cfg, UnitRole::MainBattleTank, 3);
            add_role(&mut bal, cfg, UnitRole::InfantryFightingVehicle, 2);
            add_role(&mut bal, cfg, UnitRole::LineInfantry, 2);
            add_role(&mut bal, cfg, UnitRole::Recon, 2);
            add_role(&mut bal, cfg, UnitRole::SelfPropelledArtillery, 1);
            add_role(&mut bal, cfg, UnitRole::AtgmTeam, 1);
            add_role(&mut bal, cfg, UnitRole::Logistics, 1);
            if is_assault {
                add_role(&mut bal, cfg, UnitRole::AirDefense, 1);
                bal.airstrike_sorties = 1;
            }
        }
        BattleScale::Medium => {
            add_role(&mut bal, cfg, UnitRole::MainBattleTank, 4);
            add_role(&mut bal, cfg, UnitRole::InfantryFightingVehicle, 4);
            add_role(&mut bal, cfg, UnitRole::LineInfantry, 4);
            add_role(&mut bal, cfg, UnitRole::Recon, 2);
            add_role(&mut bal, cfg, UnitRole::SelfPropelledArtillery, 2);
            add_role(&mut bal, cfg, UnitRole::AirDefense, 1);
            add_role(&mut bal, cfg, UnitRole::AtgmTeam, 2);
            add_role(&mut bal, cfg, UnitRole::Logistics, 1);
            add_role(&mut bal, cfg, UnitRole::BridgeLayer, 1);
            if is_assault {
                add_role(&mut bal, cfg, UnitRole::AttackHelicopter, 1);
                bal.airstrike_sorties = 1;
            }
        }
        BattleScale::Large => {
            add_role(&mut bal, cfg, UnitRole::MainBattleTank, 6);
            add_role(&mut bal, cfg, UnitRole::InfantryFightingVehicle, 6);
            add_role(&mut bal, cfg, UnitRole::LineInfantry, 6);
            add_role(&mut bal, cfg, UnitRole::Recon, 3);
            add_role(&mut bal, cfg, UnitRole::SelfPropelledArtillery, 3);
            add_role(&mut bal, cfg, UnitRole::AirDefense, 2);
            add_role(&mut bal, cfg, UnitRole::AtgmTeam, 2);
            add_role(&mut bal, cfg, UnitRole::Logistics, 1);
            add_role(&mut bal, cfg, UnitRole::BridgeLayer, 1);
            if is_assault {
                add_role(&mut bal, cfg, UnitRole::AttackHelicopter, 1);
                bal.airstrike_sorties = 1;
            }
        }
        BattleScale::Huge => {
            add_role(&mut bal, cfg, UnitRole::MainBattleTank, 10);
            add_role(&mut bal, cfg, UnitRole::InfantryFightingVehicle, 10);
            add_role(&mut bal, cfg, UnitRole::LineInfantry, 10);
            add_role(&mut bal, cfg, UnitRole::Recon, 4);
            add_role(&mut bal, cfg, UnitRole::SelfPropelledArtillery, 4);
            add_role(&mut bal, cfg, UnitRole::AirDefense, 3);
            add_role(&mut bal, cfg, UnitRole::AtgmTeam, 4);
            add_role(&mut bal, cfg, UnitRole::Logistics, 2);
            add_role(&mut bal, cfg, UnitRole::BridgeLayer, 2);
            add_role(&mut bal, cfg, UnitRole::AttackHelicopter, 2);
            add_role(&mut bal, cfg, UnitRole::TransportHelicopter, 1);
            add_role(&mut bal, cfg, UnitRole::InterceptorAircraft, 1);
            if is_assault {
                add_role(&mut bal, cfg, UnitRole::MainBattleTank, 2);
                bal.airstrike_sorties = 2;
            }
        }
    }
    bal.doctrines = vec![
        TechUpgradeId::DoctrineArmorAps,
        TechUpgradeId::DoctrinePrecisionArty,
        TechUpgradeId::DoctrineFieldEngineers,
    ];
    bal.trim_to_budget(cfg, budget);
    top_up_to_budget(
        &mut bal,
        cfg,
        budget,
        &[
            UnitRole::MainBattleTank,
            UnitRole::InfantryFightingVehicle,
            UnitRole::AtgmTeam,
            UnitRole::LineInfantry,
            UnitRole::AirDefense,
            UnitRole::SelfPropelledArtillery,
            UnitRole::Recon,
        ],
    );

    // 2. Panzerkeil
    let mut armor = TeamRoster::empty(cfg.id);
    match scale {
        BattleScale::Tiny => {
            add_role(&mut armor, cfg, UnitRole::MainBattleTank, 2);
            add_role(&mut armor, cfg, UnitRole::InfantryFightingVehicle, 1);
            add_role(&mut armor, cfg, UnitRole::LineInfantry, 1);
            if is_assault {
                add_role(&mut armor, cfg, UnitRole::Recon, 1);
                add_role(&mut armor, cfg, UnitRole::Logistics, 1);
            }
        }
        BattleScale::Small => {
            add_role(&mut armor, cfg, UnitRole::MainBattleTank, 5);
            add_role(&mut armor, cfg, UnitRole::InfantryFightingVehicle, 2);
            add_role(&mut armor, cfg, UnitRole::LineInfantry, 2);
            add_role(&mut armor, cfg, UnitRole::AirDefense, 1);
            add_role(&mut armor, cfg, UnitRole::Recon, 1);
            add_role(&mut armor, cfg, UnitRole::Logistics, 1);
            if is_assault {
                add_role(&mut armor, cfg, UnitRole::MainBattleTank, 1);
                add_role(&mut armor, cfg, UnitRole::SelfPropelledArtillery, 1);
            }
        }
        BattleScale::Medium => {
            add_role(&mut armor, cfg, UnitRole::MainBattleTank, 7);
            add_role(&mut armor, cfg, UnitRole::InfantryFightingVehicle, 4);
            add_role(&mut armor, cfg, UnitRole::LineInfantry, 3);
            add_role(&mut armor, cfg, UnitRole::AirDefense, 2);
            add_role(&mut armor, cfg, UnitRole::Recon, 1);
            add_role(&mut armor, cfg, UnitRole::Logistics, 2);
            if is_assault {
                add_role(&mut armor, cfg, UnitRole::MainBattleTank, 2);
                add_role(&mut armor, cfg, UnitRole::SelfPropelledArtillery, 1);
            }
        }
        BattleScale::Large => {
            add_role(&mut armor, cfg, UnitRole::MainBattleTank, 10);
            add_role(&mut armor, cfg, UnitRole::InfantryFightingVehicle, 6);
            add_role(&mut armor, cfg, UnitRole::LineInfantry, 4);
            add_role(&mut armor, cfg, UnitRole::AirDefense, 2);
            add_role(&mut armor, cfg, UnitRole::SelfPropelledArtillery, 1);
            add_role(&mut armor, cfg, UnitRole::Recon, 2);
            add_role(&mut armor, cfg, UnitRole::Logistics, 2);
            if is_assault {
                add_role(&mut armor, cfg, UnitRole::MainBattleTank, 2);
                bal_bonus_cas(&mut armor, 1);
            }
        }
        BattleScale::Huge => {
            add_role(&mut armor, cfg, UnitRole::MainBattleTank, 16);
            add_role(&mut armor, cfg, UnitRole::InfantryFightingVehicle, 10);
            add_role(&mut armor, cfg, UnitRole::LineInfantry, 6);
            add_role(&mut armor, cfg, UnitRole::AirDefense, 3);
            add_role(&mut armor, cfg, UnitRole::SelfPropelledArtillery, 2);
            add_role(&mut armor, cfg, UnitRole::Recon, 3);
            add_role(&mut armor, cfg, UnitRole::Logistics, 3);
            add_role(&mut armor, cfg, UnitRole::BridgeLayer, 1);
            if is_assault {
                add_role(&mut armor, cfg, UnitRole::MainBattleTank, 3);
                bal_bonus_cas(&mut armor, 2);
            }
        }
    }
    armor.doctrines = vec![
        TechUpgradeId::DoctrineArmorAps,
        TechUpgradeId::DoctrinePrecisionArty,
        TechUpgradeId::DoctrineFieldEngineers,
    ];
    armor.trim_to_budget(cfg, budget);
    top_up_to_budget(
        &mut armor,
        cfg,
        budget,
        &[
            UnitRole::MainBattleTank,
            UnitRole::InfantryFightingVehicle,
            UnitRole::AirDefense,
            UnitRole::AtgmTeam,
            UnitRole::LineInfantry,
            UnitRole::Logistics,
        ],
    );

    // 3. Jäger & Hinterhalt
    let mut ambush = TeamRoster::empty(cfg.id);
    match scale {
        BattleScale::Tiny => {
            add_role(&mut ambush, cfg, UnitRole::AtgmTeam, 2);
            add_role(&mut ambush, cfg, UnitRole::Recon, 1);
            add_role(&mut ambush, cfg, UnitRole::LineInfantry, 2);
            add_role(&mut ambush, cfg, UnitRole::InfantryFightingVehicle, 1);
            if is_assault {
                add_role(&mut ambush, cfg, UnitRole::AtgmTeam, 1);
                add_role(&mut ambush, cfg, UnitRole::Recon, 1);
            }
        }
        BattleScale::Small => {
            add_role(&mut ambush, cfg, UnitRole::AtgmTeam, 4);
            add_role(&mut ambush, cfg, UnitRole::Recon, 3);
            add_role(&mut ambush, cfg, UnitRole::LineInfantry, 4);
            add_role(&mut ambush, cfg, UnitRole::InfantryFightingVehicle, 2);
            add_role(&mut ambush, cfg, UnitRole::SelfPropelledArtillery, 1);
            add_role(&mut ambush, cfg, UnitRole::MainBattleTank, 1);
            add_role(&mut ambush, cfg, UnitRole::Logistics, 1);
            if is_assault {
                add_role(&mut ambush, cfg, UnitRole::SelfPropelledArtillery, 1);
                add_role(&mut ambush, cfg, UnitRole::AirDefense, 1);
            }
        }
        BattleScale::Medium => {
            add_role(&mut ambush, cfg, UnitRole::AtgmTeam, 5);
            add_role(&mut ambush, cfg, UnitRole::Recon, 4);
            add_role(&mut ambush, cfg, UnitRole::LineInfantry, 6);
            add_role(&mut ambush, cfg, UnitRole::InfantryFightingVehicle, 3);
            add_role(&mut ambush, cfg, UnitRole::SelfPropelledArtillery, 2);
            add_role(&mut ambush, cfg, UnitRole::MainBattleTank, 2);
            add_role(&mut ambush, cfg, UnitRole::AirDefense, 1);
            add_role(&mut ambush, cfg, UnitRole::Logistics, 1);
            if is_assault {
                bal_bonus_cas(&mut ambush, 1);
                add_role(&mut ambush, cfg, UnitRole::AtgmTeam, 1);
            }
        }
        BattleScale::Large => {
            add_role(&mut ambush, cfg, UnitRole::AtgmTeam, 7);
            add_role(&mut ambush, cfg, UnitRole::Recon, 5);
            add_role(&mut ambush, cfg, UnitRole::LineInfantry, 8);
            add_role(&mut ambush, cfg, UnitRole::InfantryFightingVehicle, 5);
            add_role(&mut ambush, cfg, UnitRole::SelfPropelledArtillery, 3);
            add_role(&mut ambush, cfg, UnitRole::MainBattleTank, 3);
            add_role(&mut ambush, cfg, UnitRole::AirDefense, 2);
            add_role(&mut ambush, cfg, UnitRole::Logistics, 2);
            if is_assault {
                bal_bonus_cas(&mut ambush, 1);
                add_role(&mut ambush, cfg, UnitRole::MainBattleTank, 1);
            }
        }
        BattleScale::Huge => {
            add_role(&mut ambush, cfg, UnitRole::AtgmTeam, 10);
            add_role(&mut ambush, cfg, UnitRole::Recon, 6);
            add_role(&mut ambush, cfg, UnitRole::LineInfantry, 12);
            add_role(&mut ambush, cfg, UnitRole::InfantryFightingVehicle, 8);
            add_role(&mut ambush, cfg, UnitRole::SelfPropelledArtillery, 4);
            add_role(&mut ambush, cfg, UnitRole::MainBattleTank, 5);
            add_role(&mut ambush, cfg, UnitRole::AirDefense, 3);
            add_role(&mut ambush, cfg, UnitRole::Logistics, 3);
            if is_assault {
                bal_bonus_cas(&mut ambush, 2);
                add_role(&mut ambush, cfg, UnitRole::MainBattleTank, 2);
            }
        }
    }
    ambush.doctrines = vec![
        TechUpgradeId::DoctrineAmbushCamo,
        TechUpgradeId::DoctrinePrecisionArty,
        TechUpgradeId::DoctrineReconDrone,
    ];
    ambush.trim_to_budget(cfg, budget);
    top_up_to_budget(
        &mut ambush,
        cfg,
        budget,
        &[
            UnitRole::AtgmTeam,
            UnitRole::LineInfantry,
            UnitRole::InfantryFightingVehicle,
            UnitRole::MainBattleTank,
            UnitRole::SelfPropelledArtillery,
            UnitRole::Recon,
        ],
    );

    // 4. Luftsturm & Feuer
    let mut air = TeamRoster::empty(cfg.id);
    match scale {
        BattleScale::Tiny => {
            add_role(&mut air, cfg, UnitRole::AttackHelicopter, 1);
            add_role(&mut air, cfg, UnitRole::InfantryFightingVehicle, 1);
            add_role(&mut air, cfg, UnitRole::LineInfantry, 1);
            add_role(&mut air, cfg, UnitRole::Recon, 1);
            add_role(&mut air, cfg, UnitRole::Logistics, 1);
            if is_assault {
                add_role(&mut air, cfg, UnitRole::AtgmTeam, 1);
                bal_bonus_cas(&mut air, 1);
            }
        }
        BattleScale::Small => {
            add_role(&mut air, cfg, UnitRole::AttackHelicopter, 1);
            bal_bonus_cas(&mut air, if is_assault { 2 } else { 1 });
            add_role(&mut air, cfg, UnitRole::MainBattleTank, 2);
            add_role(&mut air, cfg, UnitRole::InfantryFightingVehicle, 2);
            add_role(&mut air, cfg, UnitRole::LineInfantry, 2);
            add_role(&mut air, cfg, UnitRole::Recon, 2);
            add_role(&mut air, cfg, UnitRole::AirDefense, 1);
            add_role(&mut air, cfg, UnitRole::SelfPropelledArtillery, 1);
            add_role(&mut air, cfg, UnitRole::Logistics, 1);
        }
        BattleScale::Medium => {
            add_role(&mut air, cfg, UnitRole::AttackHelicopter, 2);
            add_role(&mut air, cfg, UnitRole::TransportHelicopter, 1);
            add_role(&mut air, cfg, UnitRole::InterceptorAircraft, 1);
            bal_bonus_cas(&mut air, 2);
            add_role(&mut air, cfg, UnitRole::MainBattleTank, 3);
            add_role(&mut air, cfg, UnitRole::InfantryFightingVehicle, 3);
            add_role(&mut air, cfg, UnitRole::LineInfantry, 3);
            add_role(&mut air, cfg, UnitRole::Recon, 2);
            add_role(&mut air, cfg, UnitRole::AirDefense, 2);
            add_role(&mut air, cfg, UnitRole::SelfPropelledArtillery, 2);
            add_role(&mut air, cfg, UnitRole::Logistics, 1);
        }
        BattleScale::Large => {
            add_role(&mut air, cfg, UnitRole::AttackHelicopter, 3);
            add_role(&mut air, cfg, UnitRole::TransportHelicopter, 1);
            add_role(&mut air, cfg, UnitRole::InterceptorAircraft, 1);
            bal_bonus_cas(&mut air, 3);
            add_role(&mut air, cfg, UnitRole::MainBattleTank, 5);
            add_role(&mut air, cfg, UnitRole::InfantryFightingVehicle, 4);
            add_role(&mut air, cfg, UnitRole::LineInfantry, 4);
            add_role(&mut air, cfg, UnitRole::Recon, 3);
            add_role(&mut air, cfg, UnitRole::AirDefense, 2);
            add_role(&mut air, cfg, UnitRole::SelfPropelledArtillery, 3);
            add_role(&mut air, cfg, UnitRole::Logistics, 2);
        }
        BattleScale::Huge => {
            add_role(&mut air, cfg, UnitRole::AttackHelicopter, 5);
            add_role(&mut air, cfg, UnitRole::TransportHelicopter, 2);
            add_role(&mut air, cfg, UnitRole::InterceptorAircraft, 2);
            bal_bonus_cas(&mut air, 4);
            add_role(&mut air, cfg, UnitRole::MainBattleTank, 8);
            add_role(&mut air, cfg, UnitRole::InfantryFightingVehicle, 6);
            add_role(&mut air, cfg, UnitRole::LineInfantry, 6);
            add_role(&mut air, cfg, UnitRole::Recon, 4);
            add_role(&mut air, cfg, UnitRole::AirDefense, 3);
            add_role(&mut air, cfg, UnitRole::SelfPropelledArtillery, 4);
            add_role(&mut air, cfg, UnitRole::Logistics, 3);
        }
    }
    air.doctrines = vec![
        TechUpgradeId::DoctrineArmorAps,
        TechUpgradeId::DoctrineAirDefenseNet,
        TechUpgradeId::DoctrineReconDrone,
    ];
    air.trim_to_budget(cfg, budget);
    top_up_to_budget(
        &mut air,
        cfg,
        budget,
        &[
            UnitRole::AttackHelicopter,
            UnitRole::MainBattleTank,
            UnitRole::AirDefense,
            UnitRole::SelfPropelledArtillery,
            UnitRole::InfantryFightingVehicle,
            UnitRole::AtgmTeam,
        ],
    );

    vec![
        TeamPreset {
            name: "Ausgewogen".to_string(),
            description: "Klassischer Verbund aus KPz, SPz, Infanterie, Aufklärung, Artillerie & Logistik.".to_string(),
            builtin: true,
            roster: bal,
        },
        TeamPreset {
            name: "Panzerkeil".to_string(),
            description: "Schwerer Panzerdurchbruch mit APS, Flak-Schutz & Gefechtspionieren.".to_string(),
            builtin: true,
            roster: armor,
        },
        TeamPreset {
            name: "Jäger & Hinterhalt".to_string(),
            description: "Tarnung, Panzerabwehr, Infanterie-Hinterhalt & Aufklärungsdrohne.".to_string(),
            builtin: true,
            roster: ambush,
        },
        TeamPreset {
            name: "Luftsturm & Feuer".to_string(),
            description: "Kampfhubschrauber, CAS-Luftschläge, Artillerie & Flak-Netzwerk.".to_string(),
            builtin: true,
            roster: air,
        },
    ]
}

fn bal_bonus_cas(roster: &mut TeamRoster, n: u8) {
    roster.airstrike_sorties = roster.airstrike_sorties.saturating_add(n).min(MAX_AIRSTRIKE_SORTIES);
}

fn top_up_to_budget(
    roster: &mut TeamRoster,
    cfg: &NationConfig,
    budget: u32,
    priorities: &[UnitRole],
) {
    let mut progress = true;
    while progress {
        progress = false;
        for &role in priorities {
            let remaining = budget.saturating_sub(roster.total_cost(cfg));
            let Some(arch) = cfg.units.iter().find(|u| u.role == role) else {
                continue;
            };
            if arch.cost_cp <= remaining {
                let cur = roster.count_of(&arch.id);
                if cur < max_count_for_role(role) {
                    roster.set_count(&arch.id, cur + 1);
                    progress = true;
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct PresetFile {
    presets: Vec<TeamPreset>,
}

pub fn load_custom_presets(path: impl AsRef<Path>) -> Vec<TeamPreset> {
    let Ok(text) = std::fs::read_to_string(path.as_ref()) else {
        return Vec::new();
    };
    let Ok(parsed) = ron::from_str::<PresetFile>(&text) else {
        return Vec::new();
    };
    parsed
        .presets
        .into_iter()
        .map(|mut p| {
            p.builtin = false;
            p
        })
        .collect()
}

pub fn save_custom_presets(
    path: impl AsRef<Path>,
    presets: &[TeamPreset],
) -> Result<(), String> {
    let p = path.as_ref();
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create preset dir {}: {e}", parent.display()))?;
        }
    }
    let custom: Vec<TeamPreset> = presets
        .iter()
        .filter(|pr| !pr.builtin)
        .cloned()
        .collect();
    let payload = PresetFile { presets: custom };
    let pretty = ron::ser::PrettyConfig::new()
        .depth_limit(4)
        .separate_tuple_members(true);
    let text = ron::ser::to_string_pretty(&payload, pretty)
        .map_err(|e| format!("Failed to serialize team presets: {e}"))?;
    std::fs::write(p, text).map_err(|e| format!("Failed to write {}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nation::NationCatalog;

    #[test]
    fn team_roster_presets_budget_and_roundtrip_persistence() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = NationCatalog::load_from_dir(&base).expect("load 5 nations");
        let deu = nations.get(NationId::Germany);
        let rus = nations.get(NationId::Russia);
        let gbr = nations.get(NationId::Britain);

        for &mode in MissionMode::all() {
            assert!(budget_for_team(BattleScale::Tiny, mode) < budget_for_team(BattleScale::Small, mode));
            assert!(budget_for_team(BattleScale::Small, mode) < budget_for_team(BattleScale::Medium, mode));
            assert!(budget_for_team(BattleScale::Medium, mode) < budget_for_team(BattleScale::Large, mode));
            assert!(budget_for_team(BattleScale::Large, mode) < budget_for_team(BattleScale::Huge, mode));
        }

        for cfg in nations.all() {
            for &scale in BattleScale::all() {
                for &mode in MissionMode::all() {
                    let budget = budget_for_team(scale, mode);
                    let presets = builtin_presets_for(cfg, scale, mode);
                    assert_eq!(presets.len(), 4);
                    for pr in &presets {
                        let cost = pr.roster.total_cost(cfg);
                        assert!(
                            cost <= budget,
                            "Preset '{}' for {:?} {:?} {:?} exceeded budget: {} > {}",
                            pr.name,
                            cfg.id,
                            scale,
                            mode,
                            cost,
                            budget
                        );
                        assert!(
                            pr.roster.combat_unit_count(cfg) > 0,
                            "Preset '{}' must have >= 1 combat unit",
                            pr.name
                        );
                    }
                }
            }
        }

        // Asymmetric quantity-vs-quality invariant: RUS fields more total units than GBR at equal budget.
        let rus_bal = &builtin_presets_for(rus, BattleScale::Medium, MissionMode::Conquest)[0];
        let gbr_bal = &builtin_presets_for(gbr, BattleScale::Medium, MissionMode::Conquest)[0];
        let rus_count: usize = rus_bal.roster.entries.iter().map(|e| e.count as usize).sum();
        let gbr_count: usize = gbr_bal.roster.entries.iter().map(|e| e.count as usize).sum();
        assert!(
            rus_count > gbr_count,
            "Expected RUS ({rus_count}) to field more units than GBR ({gbr_count}) at equal Medium Conquest budget"
        );

        // Roundtrip persistence in temp directory.
        let tmp_path = std::env::temp_dir().join("warsim_test_custom_presets.ron");
        let mut custom = builtin_presets_for(deu, BattleScale::Medium, MissionMode::Assault)[0].clone();
        custom.name = "Mein Sturmverband".to_string();
        custom.builtin = false;
        custom.roster.airstrike_sorties = 2;
        save_custom_presets(&tmp_path, &[custom.clone()]).expect("save presets");
        let loaded = load_custom_presets(&tmp_path);
        let _ = std::fs::remove_file(&tmp_path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Mein Sturmverband");
        assert!(!loaded[0].builtin);
        assert_eq!(loaded[0].roster.airstrike_sorties, 2);
        assert_eq!(loaded[0].roster.entries, custom.roster.entries);
    }
}
