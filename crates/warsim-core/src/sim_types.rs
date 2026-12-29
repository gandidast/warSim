use crate::map::{Biome, HomebaseSite, MapData, MapType};
use crate::nation::{NationId, UnitArchetype};
use crate::roster::TeamRoster;
use serde::{Deserialize, Serialize};

pub const MAX_PLAYERS: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlayerId(pub u8);

pub const PLAYER_ACCENT_COLORS: [[f32; 3]; MAX_PLAYERS] = [
    [0.95, 0.78, 0.20], // P0: Gold / Brass
    [0.90, 0.25, 0.24], // P1: Crimson Red
    [0.24, 0.74, 0.96], // P2: Tactical Cyan-Blue
    [0.28, 0.84, 0.48], // P3: Emerald Green
    [0.76, 0.44, 0.96], // P4: Violet
    [0.98, 0.56, 0.18], // P5: Amber-Orange
];

#[inline]
pub fn player_color(id: PlayerId) -> [f32; 3] {
    PLAYER_ACCENT_COLORS[(id.0 as usize) % MAX_PLAYERS]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchRules {
    pub mission_mode: MissionMode,
    pub biome: Biome,
    pub map_type: MapType,
    pub map_size: MapSizePreset,
    pub scale: BattleScale,
    pub seed: u64,
    pub weather_pref: WeatherPreference,
    pub lighting_preset_idx: u8,
    pub fog_of_war: bool,
    pub enable_bp_economy: bool,
    pub starting_cp: f32,
    pub cp_income_mult: f32,
    pub vp_limit: f32,
    pub match_duration_min: u16,
    pub allow_custom_rosters: bool,
    pub tech_unlocked_start: u8,
}

impl Default for MatchRules {
    fn default() -> Self {
        Self {
            mission_mode: MissionMode::Conquest,
            biome: Biome::CentralEuropeSummer,
            map_type: MapType::RiverValley,
            map_size: MapSizePreset::Km4,
            scale: BattleScale::Medium,
            seed: 42,
            weather_pref: WeatherPreference::Dynamic,
            lighting_preset_idx: 0,
            fog_of_war: true,
            enable_bp_economy: true,
            starting_cp: 250.0,
            cp_income_mult: 1.0,
            vp_limit: 1000.0,
            match_duration_min: 20,
            allow_custom_rosters: true,
            tech_unlocked_start: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerSlotConfig {
    pub id: PlayerId,
    pub active: bool,
    pub name: String,
    pub nation: NationId,
    pub team: u8,
    pub color: [f32; 3],
    pub is_ai: bool,
    pub ai_difficulty: AiDifficulty,
    pub ready: bool,
    pub roster: TeamRoster,
    pub roster_name: String,
}

impl PlayerSlotConfig {
    pub fn empty(id: PlayerId, nation: NationId, team: u8) -> Self {
        Self {
            id,
            active: false,
            name: format!("Slot {}", id.0 + 1),
            nation,
            team,
            color: player_color(id),
            is_ai: false,
            ai_difficulty: AiDifficulty::Medium,
            ready: false,
            roster: TeamRoster::empty(nation),
            roster_name: "Ausgewogen".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimPlayerState {
    pub id: PlayerId,
    pub name: String,
    pub nation: NationId,
    pub team: u8,
    pub color: [f32; 3],
    pub is_ai: bool,
    pub ai_difficulty: AiDifficulty,
    pub cp: f32,
    pub cp_income_per_sec: f32,
    pub vp: f32,
    pub tech: TechTreeState,
    pub airstrike_charges: u8,
    pub drone_cooldown: f32,
    pub initial_hp: f32,
    pub strength_pct: f32,
    pub kills: u32,
    pub losses: u32,
    pub homebase: HomebaseSite,
    pub last_ai_airstrike: f32,
    pub last_ai_econ: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnitId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlatoonId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CaptureZoneId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TaskforceId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MissionMode {
    #[default]
    Conquest,
    Annihilation,
    Defense,
    Assault,
}

impl MissionMode {
    pub fn label_de(self) -> &'static str {
        match self {
            Self::Conquest => "Eroberung",
            Self::Annihilation => "Schlacht",
            Self::Defense => "Verteidigung",
            Self::Assault => "Angriff",
        }
    }

    pub fn desc_de(self) -> &'static str {
        match self {
            Self::Conquest => "3 Zonen halten bis 1000 SP — Start-Team + laufender Nachschub",
            Self::Annihilation => "Vernichtungsschlacht — Start-Team + laufender Nachschub & Techtree",
            Self::Defense => "Feste Streitmacht (kein Nachschub) — 90 s Aufbau, dann Zonen bis Zeitablauf halten!",
            Self::Assault => "Feste Streitmacht (+20% Budget, kein Nachschub) — Alle 3 Zonen unter Zeitdruck erobern!",
        }
    }

    pub fn uses_live_economy(self) -> bool {
        matches!(self, Self::Conquest | Self::Annihilation)
    }

    pub fn match_duration_for(self, scale: BattleScale) -> f32 {
        match self {
            Self::Assault => match scale {
                BattleScale::Tiny => 420.0,
                BattleScale::Small => 600.0,
                BattleScale::Medium => 720.0,
                BattleScale::Large => 900.0,
                BattleScale::Huge => 1200.0,
            },
            Self::Defense => match scale {
                BattleScale::Tiny => 360.0,
                BattleScale::Small => 480.0,
                BattleScale::Medium => 600.0,
                BattleScale::Large => 720.0,
                BattleScale::Huge => 900.0,
            },
            Self::Conquest | Self::Annihilation => {
                if scale == BattleScale::Huge {
                    1500.0
                } else {
                    1200.0
                }
            }
        }
    }

    pub fn all() -> &'static [MissionMode] {
        &[Self::Conquest, Self::Annihilation, Self::Defense, Self::Assault]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MapSizePreset {
    #[default]
    Km4,
    Km6,
}

impl MapSizePreset {
    pub fn meters(self) -> f32 {
        match self {
            Self::Km4 => 4096.0,
            Self::Km6 => 6144.0,
        }
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::Km4 => "4×4 km (Standard)",
            Self::Km6 => "6×6 km (Groß + Luftbasis)",
        }
    }

    pub fn all() -> &'static [MapSizePreset] {
        &[Self::Km4, Self::Km6]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AiDifficulty {
    Easy,
    #[default]
    Medium,
    Hard,
    Extreme,
    Hardcore,
}

impl AiDifficulty {
    pub fn all() -> &'static [AiDifficulty] {
        &[
            Self::Easy,
            Self::Medium,
            Self::Hard,
            Self::Extreme,
            Self::Hardcore,
        ]
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::Easy => "Leicht",
            Self::Medium => "Mittel",
            Self::Hard => "Schwer",
            Self::Extreme => "Extrem",
            Self::Hardcore => "Hardcore",
        }
    }

    pub fn desc_de(self) -> &'static str {
        match self {
            Self::Easy => "Ruhiger Gegner (0,78× BP, direkte Vorstöße, keine Luftschläge) — ideal zum Einstieg.",
            Self::Medium => "100% faires Budget (kein Geld-Cheat) — solide Verbundwaffen, FlaK-Schirm, Häuserkampf & Nebel-Rückzug.",
            Self::Hard => "100% faires Budget (kein Geld-Cheat) — Konter-Käufe, Schwerpunkt & Flanken, Konterbatterie, Hinterhalte & Drohnen.",
            Self::Extreme => "100% faires Budget (kein Geld-Cheat) — gesammelte Angriffswellen, Shoot-and-Scoot-Artillerie, Nebelwände & Stealth-Aufklärer.",
            Self::Hardcore => "100% faires Budget (kein Geld-Cheat) — Meister-Kommandeur: Bedrohungs-Heatmap, FFA-Fokus auf Führende & koordiniertes Timing.",
        }
    }

    pub fn cp_income_mult(self) -> f32 {
        match self {
            Self::Easy => 0.78,
            Self::Medium | Self::Hard | Self::Extreme | Self::Hardcore => 1.00,
        }
    }

    pub fn start_cp_bonus(self) -> f32 {
        0.0
    }

    pub fn ai_interval_sec(self) -> f32 {
        match self {
            Self::Easy => 2.4,
            Self::Medium => 1.45,
            Self::Hard => 0.95,
            Self::Extreme => 0.65,
            Self::Hardcore => 0.45,
        }
    }

    pub fn econ_delay_sec(self) -> f32 {
        match self {
            Self::Easy => 36.0,
            Self::Medium => 18.0,
            Self::Hard => 10.0,
            Self::Extreme => 5.0,
            Self::Hardcore => 2.0,
        }
    }

    pub fn econ_cd_mult(self) -> f32 {
        match self {
            Self::Easy => 1.50,
            Self::Medium => 1.00,
            Self::Hard => 0.85,
            Self::Extreme => 0.72,
            Self::Hardcore => 0.62,
        }
    }

    pub fn unit_cap_mult(self) -> f32 {
        match self {
            Self::Easy => 0.80,
            Self::Medium | Self::Hard | Self::Extreme | Self::Hardcore => 1.00,
        }
    }

    pub fn retreat_hp_threshold(self) -> f32 {
        match self {
            Self::Easy => 0.25,
            Self::Medium => 0.38,
            Self::Hard => 0.42,
            Self::Extreme => 0.45,
            Self::Hardcore => 0.46,
        }
    }

    pub fn uses_smoke_retreat(self) -> bool {
        !matches!(self, Self::Easy)
    }

    pub fn uses_flanking(self) -> bool {
        matches!(self, Self::Hard | Self::Extreme | Self::Hardcore)
    }

    pub fn uses_focus_fire(self) -> bool {
        matches!(self, Self::Hard | Self::Extreme | Self::Hardcore)
    }

    pub fn uses_airstrikes(self) -> bool {
        !matches!(self, Self::Easy)
    }

    pub fn airstrike_cd_sec(self) -> f32 {
        match self {
            Self::Easy => 999.0,
            Self::Medium => 65.0,
            Self::Hard => 45.0,
            Self::Extreme => 34.0,
            Self::Hardcore => 26.0,
        }
    }

    pub fn uses_drones(self) -> bool {
        matches!(self, Self::Hard | Self::Extreme | Self::Hardcore)
    }

    pub fn uses_mines(self) -> bool {
        matches!(self, Self::Hard | Self::Extreme | Self::Hardcore)
    }

    pub fn uses_counter_buying(self) -> bool {
        matches!(self, Self::Hard | Self::Extreme | Self::Hardcore)
    }

    pub fn uses_counter_battery(self) -> bool {
        matches!(self, Self::Hard | Self::Extreme | Self::Hardcore)
    }

    pub fn uses_jet_micro(self) -> bool {
        matches!(self, Self::Hard | Self::Extreme | Self::Hardcore)
    }

    pub fn uses_staged_waves(self) -> bool {
        matches!(self, Self::Extreme | Self::Hardcore)
    }

    pub fn uses_shoot_and_scoot(self) -> bool {
        matches!(self, Self::Extreme | Self::Hardcore)
    }

    pub fn uses_smoke_barrage(self) -> bool {
        matches!(self, Self::Extreme | Self::Hardcore)
    }

    pub fn uses_stealth_scouting(self) -> bool {
        matches!(self, Self::Extreme | Self::Hardcore)
    }

    pub fn uses_threat_avoidance(self) -> bool {
        matches!(self, Self::Hardcore)
    }

    pub fn memory_duration_sec(self) -> f32 {
        match self {
            Self::Easy => 8.0,
            Self::Medium => 18.0,
            Self::Hard => 35.0,
            Self::Extreme => 50.0,
            Self::Hardcore => 70.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum JetMission {
    #[default]
    AirSuperiority,
    CloseAirSupport,
    ReconSweep,
    ReturnToBase,
}

impl JetMission {
    pub fn all() -> &'static [JetMission] {
        &[
            Self::AirSuperiority,
            Self::CloseAirSupport,
            Self::ReconSweep,
            Self::ReturnToBase,
        ]
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::AirSuperiority => "Lufthoheit",
            Self::CloseAirSupport => "CAS-Angriff",
            Self::ReconSweep => "Aufklärung",
            Self::ReturnToBase => "RTB Basis",
        }
    }

    pub fn short_de(self) -> &'static str {
        match self {
            Self::AirSuperiority => "Lufthoheit",
            Self::CloseAirSupport => "CAS",
            Self::ReconSweep => "Scout",
            Self::ReturnToBase => "RTB",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FormationKind {
    #[default]
    Line,
    Wedge,
    Column,
    Box,
}

impl FormationKind {
    pub fn all() -> &'static [FormationKind] {
        &[Self::Line, Self::Wedge, Self::Column, Self::Box]
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::Line => "Linie",
            Self::Wedge => "Keil",
            Self::Column => "Kolonne",
            Self::Box => "Box",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Line => Self::Wedge,
            Self::Wedge => Self::Column,
            Self::Column => Self::Box,
            Self::Box => Self::Line,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommanderStance {
    Assault,
    Defend,
    Flank,
    ReconScreen,
    FireSupport,
}

impl CommanderStance {
    pub fn label_de(self) -> &'static str {
        match self {
            Self::Assault => "Angriff",
            Self::Defend => "Halten",
            Self::Flank => "Flanke",
            Self::ReconScreen => "Aufkl.",
            Self::FireSupport => "Feuer",
        }
    }

    pub fn desc_de(self) -> &'static str {
        match self {
            Self::Assault => "Panzerkeil vorn, SPz laden Infanterie am Ziel ab, Flak & Logistik folgen.",
            Self::Defend => "Abwehrlinie mit Frontpanzerung zum Feind, Häuser besetzen & Minen legen.",
            Self::Flank => "Zweistufiges Flankenmanöver über seitlichen Wegpunkt in die Feindseite.",
            Self::ReconScreen => "Aufklärung & Panzerjäger suchen Walddeckung im Hinterhalt-Modus.",
            Self::FireSupport => "Artillerie & Helis halten Abstand und schlagen Feind-Cluster aus der Deckung.",
        }
    }

    pub fn all() -> &'static [CommanderStance] {
        &[
            Self::Assault,
            Self::Defend,
            Self::Flank,
            Self::ReconScreen,
            Self::FireSupport,
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommanderTaskforce {
    pub id: TaskforceId,
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub name: String,
    pub stance: CommanderStance,
    pub objective_xz: [f32; 2],
    pub unit_ids: Vec<UnitId>,
    pub status_text: String,
    #[serde(default)]
    pub role_label: String,
    #[serde(default)]
    pub target_zone: Option<CaptureZoneId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FireRule {
    #[default]
    FireAtWill,
    Ambush,
    HoldFire,
}

impl FireRule {
    pub fn label_de(self) -> &'static str {
        match self {
            Self::FireAtWill => "Feuer frei",
            Self::Ambush => "Hinterhalt",
            Self::HoldFire => "Feuer halten",
        }
    }

    pub fn short_de(self) -> &'static str {
        match self {
            Self::FireAtWill => "FREI",
            Self::Ambush => "HINT",
            Self::HoldFire => "HALT",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::FireAtWill => Self::Ambush,
            Self::Ambush => Self::HoldFire,
            Self::HoldFire => Self::FireAtWill,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WeatherKind {
    #[default]
    Clear,
    LightRain,
    DenseFog,
    Storm,
}

impl WeatherKind {
    pub fn all() -> &'static [WeatherKind] {
        &[Self::Clear, Self::LightRain, Self::DenseFog, Self::Storm]
    }

    pub fn label_de(self, biome: Biome) -> &'static str {
        let winter = biome == Biome::AlpineWinter;
        match self {
            Self::Clear => "Klar",
            Self::LightRain => if winter { "Leichter Schnee" } else { "Nieselregen" },
            Self::DenseFog => "Dichter Nebel",
            Self::Storm => if winter { "Schneesturm" } else { "Unwetter" },
        }
    }

    pub fn visibility_mult(self) -> f32 {
        match self {
            Self::Clear => 1.0,
            Self::LightRain => 0.86,
            Self::DenseFog => 0.56,
            Self::Storm => 0.48,
        }
    }

    pub fn fog_density_mult(self) -> f32 {
        match self {
            Self::Clear => 1.0,
            Self::LightRain => 1.5,
            Self::DenseFog => 3.6,
            Self::Storm => 2.8,
        }
    }

    pub fn cloud_boost(self) -> f32 {
        match self {
            Self::Clear => 0.0,
            Self::LightRain => 0.35,
            Self::DenseFog => 0.55,
            Self::Storm => 0.65,
        }
    }

    pub fn sun_dim(self) -> f32 {
        match self {
            Self::Clear => 1.0,
            Self::LightRain => 0.72,
            Self::DenseFog => 0.52,
            Self::Storm => 0.42,
        }
    }

    pub fn precip_intensity(self) -> f32 {
        match self {
            Self::Clear => 0.0,
            Self::LightRain => 0.45,
            Self::DenseFog => 0.08,
            Self::Storm => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WeatherPreference {
    #[default]
    Dynamic,
    Fixed(WeatherKind),
}

impl WeatherPreference {
    pub fn label_de(self, biome: Biome) -> &'static str {
        match self {
            Self::Dynamic => "Dynamisch",
            Self::Fixed(w) => w.label_de(biome),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Minefield {
    pub id: u32,
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub center: [f32; 2],
    pub radius_m: f32,
    pub charges: u8,
    pub spotted_by_enemy: bool,
    #[serde(default)]
    pub spotted_mask: u8,
}

fn default_drone_hp() -> f32 {
    28.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReconDrone {
    pub id: u32,
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub center: [f32; 2],
    pub pos: [f32; 3],
    pub yaw: f32,
    pub orbit_angle: f32,
    pub remaining_sec: f32,
    #[serde(default = "default_drone_hp")]
    pub hp: f32,
    #[serde(default = "default_drone_hp")]
    pub max_hp: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CounterBatteryPing {
    pub pos: [f32; 3],
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub timer: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TechUpgradeId {
    UnlockTier2,
    UnlockTier3,
    // Branch Stage 1 (mutually exclusive)
    DoctrineArmorAps,
    DoctrineAmbushCamo,
    // Branch Stage 2 (mutually exclusive, requires UnlockTier2)
    DoctrinePrecisionArty,
    DoctrineAirDefenseNet,
    // Branch Stage 3 (mutually exclusive, requires UnlockTier2)
    DoctrineReconDrone,
    DoctrineFieldEngineers,
}

impl TechUpgradeId {
    pub fn all() -> &'static [TechUpgradeId] {
        &[
            Self::UnlockTier2,
            Self::UnlockTier3,
            Self::DoctrineArmorAps,
            Self::DoctrineAmbushCamo,
            Self::DoctrinePrecisionArty,
            Self::DoctrineAirDefenseNet,
            Self::DoctrineReconDrone,
            Self::DoctrineFieldEngineers,
        ]
    }

    pub fn exclusive_with(self) -> Option<TechUpgradeId> {
        match self {
            Self::DoctrineArmorAps => Some(Self::DoctrineAmbushCamo),
            Self::DoctrineAmbushCamo => Some(Self::DoctrineArmorAps),
            Self::DoctrinePrecisionArty => Some(Self::DoctrineAirDefenseNet),
            Self::DoctrineAirDefenseNet => Some(Self::DoctrinePrecisionArty),
            Self::DoctrineReconDrone => Some(Self::DoctrineFieldEngineers),
            Self::DoctrineFieldEngineers => Some(Self::DoctrineReconDrone),
            _ => None,
        }
    }

    pub fn branch_stage(self) -> Option<u8> {
        match self {
            Self::DoctrineArmorAps | Self::DoctrineAmbushCamo => Some(1),
            Self::DoctrinePrecisionArty | Self::DoctrineAirDefenseNet => Some(2),
            Self::DoctrineReconDrone | Self::DoctrineFieldEngineers => Some(3),
            _ => None,
        }
    }

    pub fn short_tag_de(self) -> &'static str {
        match self {
            Self::UnlockTier2 => "STUFE II",
            Self::UnlockTier3 => "STUFE III",
            Self::DoctrineArmorAps => "PANZERKEIL",
            Self::DoctrineAmbushCamo => "JÄGER",
            Self::DoctrinePrecisionArty => "ARTILLERIE",
            Self::DoctrineAirDefenseNet => "FLUGABWEHR",
            Self::DoctrineReconDrone => "DROHNE",
            Self::DoctrineFieldEngineers => "PIONIERE",
        }
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::UnlockTier2 => "Stufe II: Schwere Waffen & Flak",
            Self::UnlockTier3 => "Stufe III: Luftwaffe (Helis & Jets)",
            Self::DoctrineArmorAps => "Panzerkeil: APS & Auto-Nebel",
            Self::DoctrineAmbushCamo => "Jäger-Doktrin: Tarnnetze & Hinterhalt",
            Self::DoctrinePrecisionArty => "SMArt-Präzisionsartillerie & COBRA",
            Self::DoctrineAirDefenseNet => "Flak-Datenlink & AHEAD-Airburst",
            Self::DoctrineReconDrone => "Aufklärungsdrohne (LUNA / Orlan)",
            Self::DoctrineFieldEngineers => "Gefechtspioniere & Mobile Basis",
        }
    }

    pub fn desc_de(self) -> &'static str {
        match self {
            Self::UnlockTier2 => "Schaltet KPz, Haubitzen & Flak frei.",
            Self::UnlockTier3 => "Schaltet Kampfhubschrauber & CAS-Jets frei.",
            Self::DoctrineArmorAps => "KPz & SPz erhalten 3× Hard-Kill-APS (fängt ATGMs sichtbar ab) + Auto-Nebel unter 40% HP.",
            Self::DoctrineAmbushCamo => "Nach 4 s Stillstand −45% Signatur (Tarnnetz), +35% Durchschlag & 2× Niederhaltung beim Erstschuss, +1 Minen-Kit.",
            Self::DoctrinePrecisionArty => "Suchzünder treffen aufgeklärte Panzer im 28 m-Radius von oben, 1,5× Gebäudeschaden, COBRA-Radar ortet Feind-Artillerie 16 s.",
            Self::DoctrineAirDefenseNet => "Flak/SAM teilen Aufklärer-Ziele, 14,5 m AHEAD-Airburst-Zünder, +25% Luft-Reichweite & schnellere SAM-Nachladung.",
            Self::DoctrineReconDrone => "Schaltet Drohnen-Ruf [N] frei (110 BP, 95 s CD): kreist 35 s über 380 m Sektor, spottet Minen (160 m) — durch Feind-Flak abschießbar.",
            Self::DoctrineFieldEngineers => "Logistik-Radius 52→95 m, 2× Reparatur-/Nachschubtempo, lädt APS auf & räumt Feind-Minenfelder.",
        }
    }

    pub fn cost_cp(self) -> u32 {
        match self {
            Self::UnlockTier2 => 220,
            Self::UnlockTier3 => 360,
            Self::DoctrineArmorAps | Self::DoctrineAmbushCamo => 160,
            Self::DoctrinePrecisionArty | Self::DoctrineAirDefenseNet => 200,
            Self::DoctrineReconDrone | Self::DoctrineFieldEngineers => 220,
        }
    }

    pub fn prereq(self) -> Option<TechUpgradeId> {
        match self {
            Self::UnlockTier3
            | Self::DoctrinePrecisionArty
            | Self::DoctrineAirDefenseNet
            | Self::DoctrineReconDrone
            | Self::DoctrineFieldEngineers => Some(Self::UnlockTier2),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TechTreeState {
    pub unlocked: Vec<TechUpgradeId>,
}

impl TechTreeState {
    pub fn has(&self, id: TechUpgradeId) -> bool {
        self.unlocked.contains(&id)
    }

    pub fn is_blocked_by_sibling(&self, id: TechUpgradeId) -> bool {
        id.exclusive_with().is_some_and(|sib| self.has(sib))
    }

    pub fn has_aps(&self) -> bool {
        self.has(TechUpgradeId::DoctrineArmorAps)
    }

    pub fn has_ambush_camo(&self) -> bool {
        self.has(TechUpgradeId::DoctrineAmbushCamo)
    }

    pub fn has_precision_arty(&self) -> bool {
        self.has(TechUpgradeId::DoctrinePrecisionArty)
    }

    pub fn has_aa_net(&self) -> bool {
        self.has(TechUpgradeId::DoctrineAirDefenseNet)
    }

    pub fn has_recon_drone(&self) -> bool {
        self.has(TechUpgradeId::DoctrineReconDrone)
    }

    pub fn has_field_engineers(&self) -> bool {
        self.has(TechUpgradeId::DoctrineFieldEngineers)
    }

    pub fn max_unlocked_tier(&self) -> u8 {
        if self.has(TechUpgradeId::UnlockTier3) {
            2
        } else if self.has(TechUpgradeId::UnlockTier2) {
            1
        } else {
            0
        }
    }

    pub fn armor_mult(&self) -> f32 {
        if self.has_aps() { 1.05 } else { 1.0 }
    }

    pub fn optics_mult(&self) -> f32 {
        if self.has_recon_drone() { 1.12 } else { 1.0 }
    }

    pub fn reload_mult(&self) -> f32 {
        if self.has_aa_net() { 0.94 } else { 1.0 }
    }

    pub fn pen_mult(&self) -> f32 {
        1.0
    }

    pub fn supply_mult(&self) -> f32 {
        if self.has_field_engineers() { 2.0 } else { 1.0 }
    }

    pub fn aa_mult(&self) -> f32 {
        if self.has_aa_net() { 1.25 } else { 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BattleScale {
    Tiny,
    Small,
    Medium,
    Large,
    Huge,
}

impl BattleScale {
    pub fn all() -> &'static [BattleScale] {
        &[
            Self::Tiny,
            Self::Small,
            Self::Medium,
            Self::Large,
            Self::Huge,
        ]
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::Tiny => "Zug (Mini)",
            Self::Small => "Kompanie (Klein)",
            Self::Medium => "Bataillon (Mittel)",
            Self::Large => "Kampfgruppe (Groß)",
            Self::Huge => "Division (Riesig)",
        }
    }

    pub fn short_de(self) -> &'static str {
        match self {
            Self::Tiny => "Mini",
            Self::Small => "Kompanie",
            Self::Medium => "Bataillon",
            Self::Large => "Kampfgr.",
            Self::Huge => "Division",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OrderMoveMode {
    Move,
    AttackMove,
    Reverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MoraleState {
    Steady,
    Shaken,
    Pinned,
    Panicked,
}

impl MoraleState {
    pub fn from_morale(morale: f32) -> Self {
        if morale >= 70.0 {
            Self::Steady
        } else if morale >= 45.0 {
            Self::Shaken
        } else if morale >= 20.0 {
            Self::Pinned
        } else {
            Self::Panicked
        }
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::Steady => "Gefechtsbereit",
            Self::Shaken => "Erschüttert",
            Self::Pinned => "Niedergehalten",
            Self::Panicked => "Panik",
        }
    }
}

/// Destructible temporary military bridge laid by a `BridgeLayer` (`Biber` / `MTU-72`).
/// Normal permanent map bridges (`MapData::bridges`) are intentionally indestructible.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TempBridge {
    pub id: u32,
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub deck_y: f32,
    pub width: f32,
    pub hp: f32,
    pub max_hp: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum UnitOrder {
    Idle,
    MoveTo { target: [f32; 2] },
    AttackMove { target: [f32; 2] },
    ReverseTo { target: [f32; 2] },
    AttackTarget { target: UnitId },
    FirePosition { target: [f32; 2], smoke: bool },
    GarrisonBuilding { building_idx: usize },
    MountTransport { transport_id: UnitId },
    LayMinefield { target: [f32; 2] },
    DeployBridge { target: [f32; 2] },
    AirPatrol { center: [f32; 2] },
}

impl UnitOrder {
    pub fn label_de(self) -> &'static str {
        match self {
            Self::Idle => "Bereit",
            Self::MoveTo { .. } => "Verlegen",
            Self::AttackMove { .. } => "Angriffsmarsch",
            Self::ReverseTo { .. } => "Rückwärts",
            Self::AttackTarget { .. } => "Bekämpft Ziel",
            Self::FirePosition { smoke: true, .. } => "Nebelschießen",
            Self::FirePosition { smoke: false, .. } => "Feuerbefehl",
            Self::GarrisonBuilding { .. } => "Gebäude besetzen",
            Self::MountTransport { .. } => "Aufsitzen",
            Self::LayMinefield { .. } => "Minen legen",
            Self::DeployBridge { .. } => "Brücke legen",
            Self::AirPatrol { .. } => "Luftraumschutz",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Platoon {
    pub id: PlatoonId,
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub name: String,
    pub role_summary: String,
    pub unit_ids: Vec<UnitId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimUnit {
    pub id: UnitId,
    pub platoon_id: PlatoonId,
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub archetype: UnitArchetype,
    pub callsign: String,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    /// Radians; `local +Z` faces `(sin(yaw), 0, cos(yaw))`.
    pub hull_yaw: f32,
    pub turret_yaw: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub morale: f32,
    pub ammo: u16,
    pub atgm_ammo: u8,
    pub fuel: f32,
    pub smoke_charges: u8,
    pub reload_timer: f32,
    pub atgm_reload_timer: f32,
    pub aim_timer: f32,
    pub recoil: f32,
    pub hit_flash: f32,
    #[serde(default)]
    pub combat_repair_delay: f32,
    pub alive: bool,
    pub wreck_smoke_timer: f32,
    pub garrisoned_building: Option<usize>,
    pub loaded_in: Option<UnitId>,
    pub passengers: Vec<UnitId>,
    pub order: UnitOrder,
    pub waypoints: Vec<[f32; 2]>,
    pub current_target: Option<UnitId>,
    /// `> 0.0` means spotted by Germany (or player side if viewer matches).
    pub spotted_by_player: f32,
    /// `> 0.0` means spotted by Russia (or AI side if viewer matches).
    pub spotted_by_enemy: f32,
    pub firing_reveal_timer: f32,
    pub last_known_pos: Option<[f32; 3]>,
    pub last_known_timer: f32,
    pub kills: u32,
    #[serde(default)]
    pub altitude_m: f32,
    #[serde(default)]
    pub rotor_angle: f32,
    #[serde(default)]
    pub flares: u8,
    #[serde(default)]
    pub supply_remaining: f32,
    #[serde(default)]
    pub taskforce_id: Option<TaskforceId>,
    #[serde(default)]
    pub airstrike_stage: u8,
    #[serde(default)]
    pub airstrike_target: Option<[f32; 2]>,
    #[serde(default)]
    pub fire_rule: FireRule,
    #[serde(default)]
    pub stationary_sec: f32,
    #[serde(default)]
    pub concealed_level: u8,
    #[serde(default)]
    pub aps_charges: u8,
    #[serde(default)]
    pub aps_cooldown: f32,
    #[serde(default)]
    pub auto_smoke_cooldown: f32,
    #[serde(default)]
    pub mine_kits: u8,
    #[serde(default)]
    pub mine_slow_timer: f32,
    #[serde(default)]
    pub repath_cooldown: f32,
    #[serde(default)]
    pub stuck_timer: f32,
    #[serde(default)]
    pub cur_speed_mps: f32,
    #[serde(default)]
    pub bridge_kits: u8,
    #[serde(default)]
    pub pending_air_unload: bool,
    #[serde(default)]
    pub jet_mission: JetMission,
    #[serde(default)]
    pub bank_angle: f32,
    #[serde(default)]
    pub afterburner: f32,
    #[serde(default)]
    pub player_override: bool,
    #[serde(default)]
    pub spotted_mask: u8,
    #[serde(default)]
    pub spotted_timers: [f32; MAX_PLAYERS],
}

impl SimUnit {
    #[inline]
    pub fn is_spotted_for_team(&self, viewer_team: u8, owner_team: u8) -> bool {
        owner_team == viewer_team || (self.spotted_mask & (1u8 << (viewer_team & 7))) != 0
    }
    pub fn morale_state(&self) -> MoraleState {
        MoraleState::from_morale(self.morale)
    }

    pub fn is_embarked(&self) -> bool {
        self.loaded_in.is_some()
    }

    pub fn hp_frac(&self) -> f32 {
        if self.max_hp <= 0.0 {
            0.0
        } else {
            (self.hp / self.max_hp).clamp(0.0, 1.0)
        }
    }

    pub fn is_spotted_for(&self, viewer: NationId, player_nation: NationId) -> bool {
        if self.nation == viewer {
            return true;
        }
        if viewer == player_nation {
            self.spotted_by_player > 0.0
        } else {
            self.spotted_by_enemy > 0.0
        }
    }

    pub fn is_visible_to(&self, viewer: NationId, player_nation: NationId) -> bool {
        if self.is_embarked() {
            return false;
        }
        if !self.alive {
            return true;
        }
        self.is_spotted_for(viewer, player_nation)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProjectileKind {
    Apfsds,
    Autocannon,
    Atgm,
    SmallArms,
    ArtilleryHe,
    ArtillerySmoke,
    SamMissile,
    BombCluster,
    AaTracer,
    AamMissile,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Projectile {
    pub id: u32,
    pub pos: [f32; 3],
    pub prev_pos: [f32; 3],
    pub vel: [f32; 3],
    pub gravity: f32,
    pub target_pos: [f32; 3],
    pub shooter_id: UnitId,
    pub nation: NationId,
    #[serde(default)]
    pub owner: PlayerId,
    pub target_unit: Option<UnitId>,
    pub kind: ProjectileKind,
    pub pen_mm: f32,
    pub damage_ap: f32,
    pub damage_he: f32,
    pub he_radius_m: f32,
    pub suppression: f32,
    pub age: f32,
    pub max_age: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SmokeCloud {
    pub pos: [f32; 3],
    pub radius_m: f32,
    pub max_radius_m: f32,
    pub age: f32,
    pub duration: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExplosionKind {
    MuzzleFlash,
    ArmorRicochet,
    ArmorPenetration,
    HeBlast,
    UnitDestroyed,
    ApsIntercept,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExplosionEvent {
    pub pos: [f32; 3],
    pub radius_m: f32,
    pub age: f32,
    pub duration: f32,
    pub kind: ExplosionKind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CaptureZone {
    pub id: CaptureZoneId,
    pub name: String,
    pub center: [f32; 2],
    pub radius_m: f32,
    pub owner: Option<NationId>,
    pub contested: bool,
    /// `-1.0` = full Russia, `0.0` = neutral, `+1.0` = full Germany.
    pub capture_progress: f32,
    #[serde(default)]
    pub owner_team: Option<u8>,
    #[serde(default)]
    pub owner_player: Option<PlayerId>,
    #[serde(default)]
    pub capturing_team: Option<u8>,
    #[serde(default)]
    pub capture_strength: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CombatLogEntry {
    pub time_sec: f32,
    pub nation: Option<NationId>,
    #[serde(default)]
    pub owner: Option<PlayerId>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BattleOutcome {
    Ongoing,
    Victory(NationId),
    TeamVictory { team: u8, label: String },
    Draw,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct BattleStats {
    pub kills_deu: u32,
    pub kills_rus: u32,
    pub losses_deu: u32,
    pub losses_rus: u32,
    pub shots_fired: u32,
}

/// Borrowed UI snapshot decoupling `warsim-app` HUD code from `SimWorld` internals.
pub struct SimHudView<'a> {
    pub player_nation: NationId,
    pub enemy_nation: NationId,
    pub side_nations: [NationId; 2],
    pub sim_time_sec: f32,
    pub match_duration_sec: f32,
    pub vp_deu: f32,
    pub vp_rus: f32,
    pub vp_limit: f32,
    pub outcome: BattleOutcome,
    pub stats: &'a BattleStats,
    pub units: &'a [SimUnit],
    pub platoons: &'a [Platoon],
    pub zones: &'a [CaptureZone],
    pub combat_log: &'a [CombatLogEntry],
    pub mission_mode: MissionMode,
    pub prep_time_remaining: f32,
    pub cp_player: f32,
    pub cp_income_per_sec: f32,
    pub strength_deu_pct: f32,
    pub strength_rus_pct: f32,
    pub tech_player: &'a TechTreeState,
    pub taskforces: &'a [CommanderTaskforce],
    pub homebases: &'a [HomebaseSite],
    pub weather: WeatherKind,
    pub weather_vis_mult: f32,
    pub weather_fog_mult: f32,
    pub weather_cloud_boost: f32,
    pub weather_sun_dim: f32,
    pub weather_precip: f32,
    pub minefields: &'a [Minefield],
    pub drones: &'a [ReconDrone],
    pub drone_cooldown_player: f32,
    pub counter_battery_pings: &'a [CounterBatteryPing],
    pub destroyed_buildings_count: usize,
    pub ai_difficulty: AiDifficulty,
    pub uses_live_economy: bool,
    pub time_remaining_sec: f32,
    pub airstrike_charges_player: u8,
    pub sandbox_mode: bool,
    pub fog_of_war_enabled: bool,
    pub temp_bridges: &'a [TempBridge],
    pub local_player_id: PlayerId,
    pub players: &'a [SimPlayerState],
    pub team_vp: [f32; MAX_PLAYERS],
    pub is_multiplayer: bool,
}

#[inline]
fn bridge_geom_deck_check(
    start: [f32; 2],
    end: [f32; 2],
    deck_y: f32,
    width: f32,
    x: f32,
    z: f32,
) -> Option<f32> {
    let dx = end[0] - start[0];
    let dz = end[1] - start[1];
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1.0 {
        return None;
    }
    let dir_x = dx / len;
    let dir_z = dz / len;
    let right_x = -dir_z;
    let right_z = dir_x;
    let mx = 0.5 * (start[0] + end[0]);
    let mz = 0.5 * (start[1] + end[1]);
    let rx = x - mx;
    let rz = z - mz;
    let along = (rx * dir_x + rz * dir_z).abs();
    let across = (rx * right_x + rz * right_z).abs();
    if along <= len * 0.5 + 8.5 && across <= width * 0.5 + 2.8 {
        Some(deck_y)
    } else {
        None
    }
}

/// Returns `Some(deck_y)` if `(x, z)` lies on any permanent OR temporary bridge deck.
pub fn is_on_any_bridge_deck(
    map: &MapData,
    temp_bridges: &[TempBridge],
    x: f32,
    z: f32,
) -> Option<f32> {
    for b in &map.bridges {
        if let Some(y) = bridge_geom_deck_check(b.start, b.end, b.deck_y, b.width, x, z) {
            return Some(y);
        }
    }
    for b in temp_bridges {
        if let Some(y) = bridge_geom_deck_check(b.start, b.end, b.deck_y, b.width, x, z) {
            return Some(y);
        }
    }
    None
}

/// Returns `Some(bridge.deck_y)` if `(x, z)` lies on any permanent map bridge deck.
pub fn is_on_bridge_deck(map: &MapData, x: f32, z: f32) -> Option<f32> {
    is_on_any_bridge_deck(map, &[], x, z)
}

#[inline]
fn bridge_geom_ramp_check(
    map: &MapData,
    start: [f32; 2],
    end: [f32; 2],
    width: f32,
    x: f32,
    z: f32,
) -> bool {
    let dx = end[0] - start[0];
    let dz = end[1] - start[1];
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1.0 {
        return false;
    }
    let dir_x = dx / len;
    let dir_z = dz / len;
    let right_x = -dir_z;
    let right_z = dir_x;
    let mx = 0.5 * (start[0] + end[0]);
    let mz = 0.5 * (start[1] + end[1]);
    let rx = x - mx;
    let rz = z - mz;
    let along = (rx * dir_x + rz * dir_z).abs();
    let across = (rx * right_x + rz * right_z).abs();
    let half_len = len * 0.5;
    if along <= half_len + 26.0 && across <= width * 0.5 + 4.5 {
        return along <= half_len + 9.0 || map.sample_height(x, z) >= map.water_level + 0.05;
    }
    false
}

/// Returns `true` if `(x, z)` lies on any permanent/temporary bridge deck OR either dry-land ramp.
pub fn is_on_any_bridge_or_ramp(
    map: &MapData,
    temp_bridges: &[TempBridge],
    x: f32,
    z: f32,
) -> bool {
    for b in &map.bridges {
        if bridge_geom_ramp_check(map, b.start, b.end, b.width, x, z) {
            return true;
        }
    }
    for b in temp_bridges {
        if bridge_geom_ramp_check(map, b.start, b.end, b.width, x, z) {
            return true;
        }
    }
    false
}

/// Returns `true` if `(x, z)` lies on a bridge deck OR on either dry-land approach ramp.
pub fn is_on_bridge_or_ramp(map: &MapData, x: f32, z: f32) -> bool {
    is_on_any_bridge_or_ramp(map, &[], x, z)
}

#[inline]
fn bridge_geom_height(
    terrain_y: f32,
    start: [f32; 2],
    end: [f32; 2],
    deck_y: f32,
    width: f32,
    x: f32,
    z: f32,
) -> Option<f32> {
    const RAMP_M: f32 = 10.0;
    let dx = end[0] - start[0];
    let dz = end[1] - start[1];
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1.0 {
        return None;
    }
    let dir_x = dx / len;
    let dir_z = dz / len;
    let right_x = -dir_z;
    let right_z = dir_x;
    let mx = 0.5 * (start[0] + end[0]);
    let mz = 0.5 * (start[1] + end[1]);
    let rx = x - mx;
    let rz = z - mz;
    let along = (rx * dir_x + rz * dir_z).abs();
    let across = (rx * right_x + rz * right_z).abs();
    let half_len = len * 0.5;
    if across <= width * 0.5 + 2.8 {
        if along <= half_len {
            return Some(deck_y);
        } else if along <= half_len + RAMP_M {
            let t = ((along - half_len) / RAMP_M).clamp(0.0, 1.0);
            let s = t * t * (3.0 - 2.0 * t);
            return Some(deck_y * (1.0 - s) + terrain_y * s);
        }
    }
    None
}

/// Walkable/drivable world Y height including temporary pioneer bridges.
pub fn sample_walkable_y_with_temp(
    map: &MapData,
    temp_bridges: &[TempBridge],
    x: f32,
    z: f32,
) -> f32 {
    let terrain_y = map.sample_height(x, z);
    for b in &map.bridges {
        if let Some(y) = bridge_geom_height(terrain_y, b.start, b.end, b.deck_y, b.width, x, z) {
            return y;
        }
    }
    for b in temp_bridges {
        if let Some(y) = bridge_geom_height(terrain_y, b.start, b.end, b.deck_y, b.width, x, z) {
            return y;
        }
    }
    terrain_y
}

/// Walkable/drivable world Y height: smoothly blends bridge deck and terrain across the 10.0 m approach ramps.
pub fn sample_walkable_y(map: &MapData, x: f32, z: f32) -> f32 {
    sample_walkable_y_with_temp(map, &[], x, z)
}

#[inline]
fn bridge_geom_normal(
    tn: [f32; 3],
    start: [f32; 2],
    end: [f32; 2],
    width: f32,
    x: f32,
    z: f32,
) -> Option<[f32; 3]> {
    const RAMP_M: f32 = 10.0;
    let dx = end[0] - start[0];
    let dz = end[1] - start[1];
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1.0 {
        return None;
    }
    let dir_x = dx / len;
    let dir_z = dz / len;
    let right_x = -dir_z;
    let right_z = dir_x;
    let mx = 0.5 * (start[0] + end[0]);
    let mz = 0.5 * (start[1] + end[1]);
    let rx = x - mx;
    let rz = z - mz;
    let along = (rx * dir_x + rz * dir_z).abs();
    let across = (rx * right_x + rz * right_z).abs();
    let half_len = len * 0.5;
    if across <= width * 0.5 + 2.8 {
        if along <= half_len {
            return Some([0.0, 1.0, 0.0]);
        } else if along <= half_len + RAMP_M {
            let t = ((along - half_len) / RAMP_M).clamp(0.0, 1.0);
            let s = t * t * (3.0 - 2.0 * t);
            let nx = tn[0] * s;
            let ny = (1.0 - s) + tn[1] * s;
            let nz = tn[2] * s;
            let l = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-4);
            return Some([nx / l, ny / l, nz / l]);
        }
    }
    None
}

/// Walkable/drivable surface normal including temporary pioneer bridges.
pub fn sample_walkable_normal_with_temp(
    map: &MapData,
    temp_bridges: &[TempBridge],
    x: f32,
    z: f32,
) -> [f32; 3] {
    let tn = map.sample_normal(x, z);
    for b in &map.bridges {
        if let Some(n) = bridge_geom_normal(tn, b.start, b.end, b.width, x, z) {
            return n;
        }
    }
    for b in temp_bridges {
        if let Some(n) = bridge_geom_normal(tn, b.start, b.end, b.width, x, z) {
            return n;
        }
    }
    tn
}

/// Walkable/drivable surface normal: flat `+Y` on bridge decks, smoothly blended across 10.0 m approach ramps.
pub fn sample_walkable_normal(map: &MapData, x: f32, z: f32) -> [f32; 3] {
    sample_walkable_normal_with_temp(map, &[], x, z)
}
