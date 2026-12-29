pub mod ai;
pub mod los;
pub mod map;
pub mod nation;
pub mod net_types;
pub mod rng;
pub mod roster;
pub mod sim;
pub mod sim_types;
pub mod telemetry;

pub use los::{LosField, LosResult, BuildingGrid, check_los, check_los_damaged, compute_los_field};
pub use map::{
    Biome, Bridge, Building, BuildingKind, HomebaseSite, MapData, MapType, PlazaRect,
    PlazaSurface, PropInstance, PropKind, RoadSegment, TerrainKind, TreeInstance, TreeKind,
};
pub use nation::{
    ArmorProfile, CountryBadgeStyle, Era, FlagPattern, NationCatalog, NationConfig, NationId,
    UnitArchetype, UnitRole, load_nation_from_file, load_nation_from_str,
};
pub use net_types::{NetUnit, NetWorldSnapshot, PlayerCommand};
pub use rng::SimRng;
pub use roster::{
    CUSTOM_PRESETS_PATH, MAX_AIRSTRIKE_SORTIES, MAX_GROUND_COUNT_PER_TYPE,
    MAX_HELI_COUNT_PER_TYPE, RosterEntry, TeamPreset, TeamRoster, budget_for_team,
    builtin_presets_for, load_custom_presets, max_count_for_role, save_custom_presets,
};
pub use ai::AiBrainSnapshot;
pub use sim::{ArmorArc, NavGrid, NavMode, SimWorld, armor_arc, segment_hits_smoke};
pub use telemetry::{
    BattleLogRecorder, MAX_AUTO_LOGS, SNAPSHOT_INTERVAL_SEC, default_battle_log_dir,
    prune_old_auto_logs, saved_battle_log_dir,
};
pub use sim_types::{
    AiDifficulty, BattleOutcome, BattleScale, BattleStats, CaptureZone, CaptureZoneId,
    CombatLogEntry, CommanderStance, CommanderTaskforce, CounterBatteryPing, ExplosionEvent,
    ExplosionKind, FireRule, FormationKind, JetMission, MAX_PLAYERS, MapSizePreset, MatchRules,
    Minefield, MissionMode, MoraleState, OrderMoveMode, PLAYER_ACCENT_COLORS, Platoon, PlatoonId,
    PlayerId, PlayerSlotConfig, Projectile, ProjectileKind, ReconDrone, SimHudView,
    SimPlayerState, SimUnit, SmokeCloud, TaskforceId, TechTreeState, TechUpgradeId, TempBridge,
    UnitId, UnitOrder, WeatherKind, WeatherPreference, is_on_any_bridge_deck,
    is_on_any_bridge_or_ramp, is_on_bridge_deck, player_color, sample_walkable_normal,
    sample_walkable_normal_with_temp, sample_walkable_y, sample_walkable_y_with_temp,
};
