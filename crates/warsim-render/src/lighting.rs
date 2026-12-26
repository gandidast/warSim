use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LightingPreset {
    Daylight,
    GoldenHour,
    Overcast,
    Dawn,
}

impl LightingPreset {
    pub fn display_name(self) -> &'static str {
        match self {
            LightingPreset::Daylight => "Daylight",
            LightingPreset::GoldenHour => "Golden Hour",
            LightingPreset::Overcast => "Overcast",
            LightingPreset::Dawn => "Dawn",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "day" | "daylight" => Some(Self::Daylight),
            "golden" | "goldenhour" | "golden_hour" | "sunset" => Some(Self::GoldenHour),
            "overcast" | "cloudy" | "warno" => Some(Self::Overcast),
            "dawn" | "morning" => Some(Self::Dawn),
            _ => None,
        }
    }

    pub fn params(self) -> LightingParams {
        match self {
            LightingPreset::Daylight => LightingParams {
                sun_dir: Vec3::new(0.56, 0.72, -0.40).normalize(),
                sun_color: [1.0, 0.96, 0.88],
                sun_intensity: 3.1,
                sky_zenith: [0.06, 0.19, 0.52],
                sky_horizon: [0.40, 0.56, 0.76],
                ground_ambient: [0.055, 0.068, 0.050],
                fog_density: 0.000125,
                fog_height_falloff: 0.022,
                exposure: 1.08,
                cloud_amount: 0.30,
                shadow_bias: 0.00045,
            },
            LightingPreset::GoldenHour => LightingParams {
                sun_dir: Vec3::new(0.84, 0.23, -0.49).normalize(),
                sun_color: [1.0, 0.58, 0.26],
                sun_intensity: 3.6,
                sky_zenith: [0.07, 0.11, 0.34],
                sky_horizon: [0.68, 0.36, 0.18],
                ground_ambient: [0.055, 0.062, 0.095],
                fog_density: 0.000155,
                fog_height_falloff: 0.026,
                exposure: 1.08,
                cloud_amount: 0.36,
                shadow_bias: 0.00060,
            },
            LightingPreset::Overcast => LightingParams {
                sun_dir: Vec3::new(0.32, 0.88, -0.35).normalize(),
                sun_color: [0.85, 0.88, 0.92],
                sun_intensity: 1.35,
                sky_zenith: [0.18, 0.22, 0.27],
                sky_horizon: [0.38, 0.42, 0.47],
                ground_ambient: [0.09, 0.10, 0.095],
                fog_density: 0.00020,
                fog_height_falloff: 0.018,
                exposure: 1.14,
                cloud_amount: 0.88,
                shadow_bias: 0.00050,
            },
            LightingPreset::Dawn => LightingParams {
                sun_dir: Vec3::new(-0.80, 0.30, 0.52).normalize(),
                sun_color: [1.0, 0.70, 0.50],
                sun_intensity: 2.6,
                sky_zenith: [0.07, 0.13, 0.35],
                sky_horizon: [0.64, 0.44, 0.42],
                ground_ambient: [0.055, 0.062, 0.10],
                fog_density: 0.00017,
                fog_height_falloff: 0.030,
                exposure: 1.08,
                cloud_amount: 0.42,
                shadow_bias: 0.00055,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LightingParams {
    pub sun_dir: Vec3,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub sky_zenith: [f32; 3],
    pub sky_horizon: [f32; 3],
    pub ground_ambient: [f32; 3],
    pub fog_density: f32,
    pub fog_height_falloff: f32,
    pub exposure: f32,
    pub cloud_amount: f32,
    pub shadow_bias: f32,
}
