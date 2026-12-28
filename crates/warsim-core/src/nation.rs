use serde::{Deserialize, Serialize};
use std::path::Path;

/// Era tag for modular multi-era missions (Cold War / Classic Modern / Hyper-Modern).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Era {
    ColdWar,
    ClassicModern,
    HyperModern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NationId {
    Germany,
    Russia,
    China,
    France,
    Britain,
}

impl NationId {
    pub const COUNT: usize = 5;

    pub fn all() -> &'static [NationId] {
        &[
            Self::Germany,
            Self::Russia,
            Self::China,
            Self::France,
            Self::Britain,
        ]
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Germany => 0,
            Self::Russia => 1,
            Self::China => 2,
            Self::France => 3,
            Self::Britain => 4,
        }
    }

    pub const fn short_code(self) -> &'static str {
        match self {
            Self::Germany => "DEU",
            Self::Russia => "RUS",
            Self::China => "CHN",
            Self::France => "FRA",
            Self::Britain => "GBR",
        }
    }

    pub const fn label_de(self) -> &'static str {
        match self {
            Self::Germany => "Deutschland",
            Self::Russia => "Russland",
            Self::China => "China",
            Self::France => "Frankreich",
            Self::Britain => "Großbritannien",
        }
    }

    pub const fn ron_filename(self) -> &'static str {
        match self {
            Self::Germany => "germany.ron",
            Self::Russia => "russia.ron",
            Self::China => "china.ron",
            Self::France => "france.ron",
            Self::Britain => "britain.ron",
        }
    }

    pub const fn default_rival(self) -> NationId {
        match self {
            Self::Germany => Self::Russia,
            Self::Russia => Self::Germany,
            Self::China => Self::Britain,
            Self::France => Self::Russia,
            Self::Britain => Self::China,
        }
    }
}

/// Vector flag pattern used in tactical badges and menus (no NATO APP-6 symbols).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlagPattern {
    #[default]
    HorizontalTricolor,
    VerticalTricolor,
    ChinaFiveStars,
    UnionJack,
}

/// Country-specific tactical marker styling (no NATO APP-6 symbols).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CountryBadgeStyle {
    /// Three primary national flag colors in sRGB `[0..1]`.
    pub flag_colors: [[f32; 3]; 3],
    #[serde(default)]
    pub flag_pattern: FlagPattern,
    /// Primary vehicle hull base color / camouflage tone.
    pub primary_camo: [f32; 3],
    /// Secondary camouflage tone.
    pub secondary_camo: [f32; 3],
    /// Accent color for selection rings and UI badges.
    pub accent_color: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitRole {
    MainBattleTank,
    InfantryFightingVehicle,
    LineInfantry,
    AtgmTeam,
    Recon,
    SelfPropelledArtillery,
    AirDefense,
    Logistics,
    CommandVehicle,
    AttackHelicopter,
    TransportHelicopter,
    StrikeAircraft,
    InterceptorAircraft,
    BridgeLayer,
}

impl UnitRole {
    pub fn short_tag_de(self) -> &'static str {
        match self {
            Self::MainBattleTank => "KPz",
            Self::InfantryFightingVehicle => "SPz",
            Self::LineInfantry => "INF",
            Self::AtgmTeam => "PAW",
            Self::Recon => "AUFK",
            Self::SelfPropelledArtillery => "ART",
            Self::AirDefense => "FLAK",
            Self::Logistics => "LOG",
            Self::CommandVehicle => "KDO",
            Self::AttackHelicopter => "HUB",
            Self::TransportHelicopter => "THB",
            Self::StrikeAircraft => "JAG",
            Self::InterceptorAircraft => "ABJ",
            Self::BridgeLayer => "BRÜ",
        }
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::MainBattleTank => "Kampfpanzer",
            Self::InfantryFightingVehicle => "Schützenpanzer",
            Self::LineInfantry => "Infanterie",
            Self::AtgmTeam => "Panzerabwehr",
            Self::Recon => "Aufklärung",
            Self::SelfPropelledArtillery => "Artillerie",
            Self::AirDefense => "Flugabwehr",
            Self::Logistics => "Logistik",
            Self::CommandVehicle => "Führung",
            Self::AttackHelicopter => "Kampfhubschrauber",
            Self::TransportHelicopter => "Transporthubschrauber",
            Self::StrikeAircraft => "Erdkampfflugzeug",
            Self::InterceptorAircraft => "Abfangjäger",
            Self::BridgeLayer => "Brückenleger",
        }
    }

    pub fn is_infantry(self) -> bool {
        matches!(self, Self::LineInfantry)
    }

    pub fn is_helicopter(self) -> bool {
        matches!(self, Self::AttackHelicopter | Self::TransportHelicopter)
    }

    pub fn is_transport_helicopter(self) -> bool {
        matches!(self, Self::TransportHelicopter)
    }

    pub fn is_strike_aircraft(self) -> bool {
        matches!(self, Self::StrikeAircraft)
    }

    pub fn is_interceptor(self) -> bool {
        matches!(self, Self::InterceptorAircraft)
    }

    pub fn is_aircraft(self) -> bool {
        matches!(self, Self::StrikeAircraft | Self::InterceptorAircraft)
    }

    pub fn is_bridge_layer(self) -> bool {
        matches!(self, Self::BridgeLayer)
    }

    pub fn is_air(self) -> bool {
        self.is_helicopter() || self.is_aircraft()
    }

    pub fn is_logistics(self) -> bool {
        matches!(self, Self::Logistics)
    }
}

fn default_cost_cp() -> u32 {
    150
}

fn default_damage_ap() -> f32 {
    25.0
}
fn default_damage_he() -> f32 {
    12.0
}
fn default_he_radius_m() -> f32 {
    4.0
}
fn default_suppression_power() -> f32 {
    14.0
}
fn default_reload_sec() -> f32 {
    4.0
}
fn default_projectile_speed_mps() -> f32 {
    320.0
}
fn default_ammo_capacity() -> u16 {
    40
}
fn default_fuel_capacity() -> f32 {
    400.0
}
fn default_smoke_charges() -> u8 {
    2
}
fn default_turn_rate_deg_s() -> f32 {
    48.0
}
fn default_turret_rate_deg_s() -> f32 {
    45.0
}
fn default_accuracy_base() -> f32 {
    0.75
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ArmorProfile {
    pub front_mm: f32,
    pub side_mm: f32,
    pub rear_mm: f32,
    pub top_mm: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitArchetype {
    pub id: String,
    pub name: String,
    pub role: UnitRole,
    pub era: Era,
    pub silhouette_id: String,
    pub max_speed_kmh: f32,
    pub hp: f32,
    pub armor: ArmorProfile,
    pub optics_range_m: f32,
    pub stealth: f32,
    pub weapon_name: String,
    pub weapon_range_m: f32,
    pub penetration_mm: f32,
    pub has_thermal: bool,
    pub has_smoke_launchers: bool,
    pub can_transport_squads: u8,
    #[serde(default = "default_damage_ap")]
    pub damage_ap: f32,
    #[serde(default = "default_damage_he")]
    pub damage_he: f32,
    #[serde(default = "default_he_radius_m")]
    pub he_radius_m: f32,
    #[serde(default = "default_suppression_power")]
    pub suppression_power: f32,
    #[serde(default = "default_reload_sec")]
    pub reload_sec: f32,
    #[serde(default = "default_projectile_speed_mps")]
    pub projectile_speed_mps: f32,
    #[serde(default = "default_ammo_capacity")]
    pub ammo_capacity: u16,
    #[serde(default = "default_fuel_capacity")]
    pub fuel_capacity: f32,
    #[serde(default = "default_smoke_charges")]
    pub smoke_charges: u8,
    #[serde(default)]
    pub min_range_m: f32,
    #[serde(default)]
    pub is_indirect: bool,
    #[serde(default)]
    pub secondary_atgm_range_m: f32,
    #[serde(default)]
    pub secondary_atgm_pen_mm: f32,
    #[serde(default)]
    pub secondary_atgm_ammo: u8,
    #[serde(default = "default_turn_rate_deg_s")]
    pub turn_rate_deg_s: f32,
    #[serde(default = "default_turret_rate_deg_s")]
    pub turret_rate_deg_s: f32,
    #[serde(default = "default_accuracy_base")]
    pub accuracy_base: f32,
    #[serde(default = "default_cost_cp")]
    pub cost_cp: u32,
    #[serde(default)]
    pub tech_tier: u8,
    #[serde(default)]
    pub can_target_air: bool,
    #[serde(default)]
    pub cruise_altitude_m: f32,
    #[serde(default)]
    pub supply_capacity: f32,
    #[serde(default)]
    pub is_amphibious: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NationConfig {
    pub id: NationId,
    pub display_name: String,
    pub short_code: String,
    pub badge: CountryBadgeStyle,
    pub units: Vec<UnitArchetype>,
}

#[derive(Clone, Debug)]
pub struct NationCatalog {
    configs: [NationConfig; NationId::COUNT],
}

impl NationCatalog {
    pub fn load_from_dir(dir: impl AsRef<Path>) -> Result<Self, String> {
        let base = dir.as_ref();
        let deu = load_nation_from_file(base.join(NationId::Germany.ron_filename()))?;
        let rus = load_nation_from_file(base.join(NationId::Russia.ron_filename()))?;
        let chn = load_nation_from_file(base.join(NationId::China.ron_filename()))?;
        let fra = load_nation_from_file(base.join(NationId::France.ron_filename()))?;
        let gbr = load_nation_from_file(base.join(NationId::Britain.ron_filename()))?;
        Ok(Self {
            configs: [deu, rus, chn, fra, gbr],
        })
    }

    pub fn get(&self, id: NationId) -> &NationConfig {
        &self.configs[id.index()]
    }

    pub fn all(&self) -> &[NationConfig; NationId::COUNT] {
        &self.configs
    }

    /// Backwards-compatible constructor for legacy 2-nation tests & callers.
    /// Loads `china.ron`, `france.ron`, and `britain.ron` when present on disk.
    pub fn from_pair(deu: NationConfig, rus: NationConfig) -> Self {
        let load_extra = |id: NationId, fallback_base: &NationConfig| -> NationConfig {
            for prefix in ["data/nations", "../../data/nations"] {
                let p = Path::new(prefix).join(id.ron_filename());
                if p.exists()
                    && let Ok(cfg) = load_nation_from_file(&p)
                {
                    return cfg;
                }
            }
            let mut c = fallback_base.clone();
            c.id = id;
            c.short_code = id.short_code().to_string();
            c.display_name = id.label_de().to_string();
            c
        };
        let chn = load_extra(NationId::China, &rus);
        let fra = load_extra(NationId::France, &deu);
        let gbr = load_extra(NationId::Britain, &deu);
        Self {
            configs: [deu, rus, chn, fra, gbr],
        }
    }
}

pub fn load_nation_from_str(text: &str) -> Result<NationConfig, ron::error::SpannedError> {
    ron::from_str(text)
}

pub fn load_nation_from_file(path: impl AsRef<Path>) -> Result<NationConfig, String> {
    let text = std::fs::read_to_string(path.as_ref())
        .map_err(|e| format!("Failed to read {}: {e}", path.as_ref().display()))?;
    load_nation_from_str(&text)
        .map_err(|e| format!("Failed to parse {}: {e}", path.as_ref().display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_all_five_nations_ron() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let cat = NationCatalog::load_from_dir(&base).expect("all 5 nation configs must load");

        let required_roles = [
            UnitRole::MainBattleTank,
            UnitRole::InfantryFightingVehicle,
            UnitRole::LineInfantry,
            UnitRole::Recon,
            UnitRole::SelfPropelledArtillery,
            UnitRole::AirDefense,
            UnitRole::AtgmTeam,
            UnitRole::Logistics,
            UnitRole::AttackHelicopter,
            UnitRole::StrikeAircraft,
            UnitRole::BridgeLayer,
            UnitRole::TransportHelicopter,
            UnitRole::InterceptorAircraft,
        ];

        for &nid in NationId::all() {
            let cfg = cat.get(nid);
            assert_eq!(cfg.id, nid);
            assert_eq!(cfg.short_code, nid.short_code());
            assert_eq!(cfg.units.len(), 13, "{} should define 13 units", nid.short_code());
            for role in required_roles {
                assert!(
                    cfg.units.iter().any(|u| u.role == role),
                    "{} missing role {:?}",
                    nid.short_code(),
                    role
                );
            }
        }
        assert_eq!(cat.get(NationId::China).badge.flag_pattern, FlagPattern::ChinaFiveStars);
        assert_eq!(cat.get(NationId::France).badge.flag_pattern, FlagPattern::VerticalTricolor);
        assert_eq!(cat.get(NationId::Britain).badge.flag_pattern, FlagPattern::UnionJack);
        assert!(cat.get(NationId::Britain).units.iter().find(|u| u.id == "gbr_challenger2").unwrap().cost_cp
            > cat.get(NationId::Russia).units.iter().find(|u| u.id == "rus_t90a").unwrap().cost_cp);
        assert!(cat.get(NationId::France).units.iter().find(|u| u.id == "fra_leclerc").unwrap().reload_sec
            < cat.get(NationId::Germany).units.iter().find(|u| u.id == "deu_leopard_2a6").unwrap().reload_sec);
    }
}
