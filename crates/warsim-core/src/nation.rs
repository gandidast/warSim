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
}

/// Country-specific tactical marker styling (no NATO APP-6 symbols).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CountryBadgeStyle {
    /// Three horizontal or vertical national flag colors in sRGB `[0..1]`.
    pub flag_colors: [[f32; 3]; 3],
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
    fn load_germany_and_russia_ron() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let de = load_nation_from_file(base.join("germany.ron")).expect("germany.ron must load");
        let ru = load_nation_from_file(base.join("russia.ron")).expect("russia.ron must load");

        assert_eq!(de.id, NationId::Germany);
        assert_eq!(de.short_code, "DEU");
        assert!(!de.units.is_empty());

        assert_eq!(ru.id, NationId::Russia);
        assert_eq!(ru.short_code, "RUS");
        assert!(!ru.units.is_empty());
    }
}
