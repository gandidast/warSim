use crate::nation::NationId;
use crate::sim_types::{
    BattleOutcome, BattleStats, CaptureZone, CombatLogEntry, CommanderStance, CommanderTaskforce,
    CounterBatteryPing, ExplosionEvent, FireRule, FormationKind, JetMission, MAX_PLAYERS,
    Minefield, OrderMoveMode, Platoon, PlayerId, Projectile, ReconDrone, SimPlayerState,
    SmokeCloud, TaskforceId, TechUpgradeId, TempBridge, UnitId, UnitOrder, WeatherKind,
};
use serde::{Deserialize, Serialize};

/// Authoritative player action sent from any LAN client (or local host) to the host `SimWorld`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum PlayerCommand {
    MoveFormation {
        unit_ids: Vec<UnitId>,
        target_xz: [f32; 2],
        mode: OrderMoveMode,
        append: bool,
        converge_on_point: bool,
        formation: FormationKind,
    },
    AttackTarget {
        unit_ids: Vec<UnitId>,
        target_id: UnitId,
    },
    FirePosition {
        unit_ids: Vec<UnitId>,
        target_xz: [f32; 2],
        smoke: bool,
    },
    PopSmoke {
        unit_ids: Vec<UnitId>,
    },
    Mount {
        unit_ids: Vec<UnitId>,
        transport_id: UnitId,
    },
    UnloadOrDismount {
        unit_ids: Vec<UnitId>,
    },
    Garrison {
        unit_ids: Vec<UnitId>,
        building_idx: usize,
    },
    Stop {
        unit_ids: Vec<UnitId>,
    },
    CycleFireRule {
        unit_ids: Vec<UnitId>,
    },
    LayMinefield {
        unit_ids: Vec<UnitId>,
        target_xz: [f32; 2],
    },
    DeployBridge {
        unit_ids: Vec<UnitId>,
        target_xz: [f32; 2],
    },
    JetMission {
        unit_ids: Vec<UnitId>,
        mission: JetMission,
        target_xz: Option<[f32; 2]>,
    },
    BuyUpgrade(TechUpgradeId),
    RequisitionUnit {
        archetype_id: String,
        rally_xz: Option<[f32; 2]>,
    },
    CallAirstrike {
        archetype_id: String,
        target_xz: [f32; 2],
    },
    CallReconDrone {
        target_xz: [f32; 2],
    },
    AssignTaskforce {
        slot: usize,
        unit_ids: Vec<UnitId>,
        stance: CommanderStance,
        objective_xz: [f32; 2],
    },
    SetTaskforceStance {
        tf_id: TaskforceId,
        stance: CommanderStance,
    },
    SetTaskforceObjective {
        tf_id: TaskforceId,
        objective_xz: [f32; 2],
    },
    RemoveUnitFromTaskforce(UnitId),
    AutoOrganizeTaskforces,
    AssignUnassignedToTaskforces,
    DisbandAllTaskforces,
    DisbandTaskforce(TaskforceId),
    SkipPrepTime,
    SetSimSpeed(f32),
    DirectControlStep {
        unit_id: UnitId,
        move_fwd: f32,
        turn_right: f32,
        climb: f32,
        aim_yaw: f32,
        aim_pitch: f32,
        fire_primary: bool,
        fire_secondary: bool,
        dt: f32,
    },
}

/// Compact network unit representation storing `archetype_id` instead of the full archetype struct.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetUnit {
    pub id: UnitId,
    pub platoon_id: crate::sim_types::PlatoonId,
    pub nation: NationId,
    pub owner: PlayerId,
    pub archetype_id: String,
    pub callsign: String,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub hull_yaw: f32,
    pub turret_yaw: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub morale: f32,
    pub ammo: u16,
    pub atgm_ammo: u8,
    pub fuel: f32,
    pub smoke_charges: u8,
    pub recoil: f32,
    pub hit_flash: f32,
    pub alive: bool,
    pub wreck_smoke_timer: f32,
    pub garrisoned_building: Option<usize>,
    pub loaded_in: Option<UnitId>,
    pub passengers: Vec<UnitId>,
    pub order: UnitOrder,
    pub waypoints: Vec<[f32; 2]>,
    pub current_target: Option<UnitId>,
    pub spotted_by_player: f32,
    pub spotted_by_enemy: f32,
    pub spotted_mask: u8,
    pub firing_reveal_timer: f32,
    pub last_known_pos: Option<[f32; 3]>,
    pub last_known_timer: f32,
    pub kills: u32,
    pub altitude_m: f32,
    pub rotor_angle: f32,
    pub flares: u8,
    pub supply_remaining: f32,
    pub taskforce_id: Option<TaskforceId>,
    pub airstrike_stage: u8,
    pub airstrike_target: Option<[f32; 2]>,
    pub fire_rule: FireRule,
    pub stationary_sec: f32,
    pub concealed_level: u8,
    pub aps_charges: u8,
    pub mine_kits: u8,
    pub bridge_kits: u8,
    pub pending_air_unload: bool,
    pub cur_speed_mps: f32,
    pub jet_mission: JetMission,
    pub bank_angle: f32,
    pub afterburner: f32,
    pub player_override: bool,
}

/// Complete authoritative world state snapshot broadcast from host to LAN clients (~15 Hz).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetWorldSnapshot {
    pub tick_seq: u64,
    pub sim_time_sec: f32,
    pub match_duration_sec: f32,
    pub prep_time_remaining: f32,
    pub defense_timer_sec: f32,
    pub vp_limit: f32,
    pub team_vp: [f32; MAX_PLAYERS],
    pub outcome: BattleOutcome,
    pub stats: BattleStats,
    pub weather: WeatherKind,
    pub weather_blend: f32,
    pub fog_of_war_enabled: bool,
    pub uses_live_economy: bool,
    pub sim_speed: f32,
    pub players: Vec<SimPlayerState>,
    pub units: Vec<NetUnit>,
    pub platoons: Vec<Platoon>,
    pub taskforces: Vec<CommanderTaskforce>,
    pub zones: Vec<CaptureZone>,
    pub projectiles: Vec<Projectile>,
    pub smoke_clouds: Vec<SmokeCloud>,
    pub explosions: Vec<ExplosionEvent>,
    pub minefields: Vec<Minefield>,
    pub temp_bridges: Vec<TempBridge>,
    pub drones: Vec<ReconDrone>,
    pub counter_battery_pings: Vec<CounterBatteryPing>,
    /// Only damaged/destroyed buildings `(building_idx, hp)`.
    pub damaged_buildings: Vec<(u32, f32)>,
    pub combat_log: Vec<CombatLogEntry>,
}
