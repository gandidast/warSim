use crate::mesh::{InstVertex, MeshData};
use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

// Material tags encoded in `InstVertex::wind_and_role[0]`.
pub(crate) const MAT_PAINT: f32 = 0.72;
pub(crate) const MAT_RUBBER: f32 = 0.90;
pub(crate) const MAT_METAL: f32 = 0.32;
pub(crate) const MAT_GLASS: f32 = 0.14;
pub(crate) const MAT_EMISSIVE: f32 = 2.0;

// Tint roles encoded in `InstVertex::wind_and_role[1]`.
pub(crate) const ROLE_FIXED: f32 = 0.0;
pub(crate) const ROLE_PRIMARY: f32 = 1.0;
pub(crate) const ROLE_SECONDARY: f32 = 2.0;

// Fixed colors (`role == 0.0`).
pub(crate) const COL_RUBBER: [f32; 3] = [0.08, 0.08, 0.09];
pub(crate) const COL_RUBBER_DARK: [f32; 3] = [0.055, 0.055, 0.06];
pub(crate) const COL_GUNMETAL: [f32; 3] = [0.18, 0.19, 0.21];
pub(crate) const COL_GUNMETAL_LIGHT: [f32; 3] = [0.27, 0.28, 0.30];
pub(crate) const COL_GLASS: [f32; 3] = [0.04, 0.07, 0.10];
pub(crate) const COL_OPTIC_LENS: [f32; 3] = [0.06, 0.17, 0.22];
pub(crate) const COL_SHTORA_GLOW: [f32; 3] = [1.0, 0.08, 0.05];
pub(crate) const COL_HEADLIGHT: [f32; 3] = [0.95, 0.90, 0.72];
pub(crate) const COL_TAILLIGHT: [f32; 3] = [0.85, 0.10, 0.06];
pub(crate) const COL_SKIN: [f32; 3] = [0.78, 0.62, 0.50];
pub(crate) const COL_EXHAUST: [f32; 3] = [0.14, 0.12, 0.11];
pub(crate) const COL_GRILLE: [f32; 3] = [0.09, 0.10, 0.09];
pub(crate) const COL_WOOD_LOG: [f32; 3] = [0.36, 0.26, 0.17];
pub(crate) const COL_WHEEL_HUB: [f32; 3] = [0.22, 0.23, 0.22];

// Neutral bright base colors for nation-tinted armor (`role == 1.0` or `2.0`).
pub(crate) const COL_ARMOR_HI: [f32; 3] = [1.0, 1.0, 0.99];
pub(crate) const COL_ARMOR: [f32; 3] = [0.96, 0.96, 0.95];
pub(crate) const COL_ARMOR_MID: [f32; 3] = [0.91, 0.91, 0.90];
pub(crate) const COL_ARMOR_DARK: [f32; 3] = [0.85, 0.85, 0.85];
pub(crate) const COL_ACCENT: [f32; 3] = [0.96, 0.95, 0.93];
pub(crate) const COL_ACCENT_DARK: [f32; 3] = [0.86, 0.86, 0.84];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitMeshKind {
    Leopard2,
    Puma,
    Fennek,
    Pzh2000,
    Gepard,
    WieselTow,
    ManKat1,
    TigerHeli,
    Nh90Heli,
    TornadoJet,
    EurofighterJet,
    BiberAvlb,
    InfantryDeu,
    T90,
    Bmp3,
    Brdm2,
    MstaS,
    Tunguska,
    ShturmS,
    Ural4320,
    Ka52Heli,
    Mi8Heli,
    Su25Jet,
    Su27Jet,
    Mtu72Avlb,
    InfantryRus,
    // China (PLA)
    Ztz99a,
    Zbd04a,
    Zbl08Rec,
    Plz05,
    Pgz09,
    Aft10,
    Sx2190,
    Z10Heli,
    Z8Heli,
    Jh7Jet,
    J10cJet,
    Gql111Avlb,
    InfantryChn,
    // France (Armée de Terre)
    Leclerc,
    Vbci,
    Amx10rc,
    Caesar,
    CrotaleNg,
    VabMephisto,
    Trm10000,
    TigerHadHeli,
    CaracalHeli,
    Mirage2000dJet,
    RafaleJet,
    SpratAvlb,
    InfantryFra,
    // Great Britain (British Army)
    Challenger2,
    Warrior,
    Scimitar,
    As90,
    StormerHvm,
    Fv102Striker,
    ManSv,
    ApacheHeli,
    MerlinHeli,
    HarrierJet,
    TyphoonGbrJet,
    TitanAvlb,
    InfantryGbr,
}

impl UnitMeshKind {
    pub fn from_silhouette_id(id: &str) -> Self {
        match id {
            "leopard2" => Self::Leopard2,
            "puma" => Self::Puma,
            "fennek" => Self::Fennek,
            "pzh2000" => Self::Pzh2000,
            "gepard" => Self::Gepard,
            "wiesel_tow" => Self::WieselTow,
            "man_kat1" => Self::ManKat1,
            "tiger_heli" => Self::TigerHeli,
            "nh90_heli" => Self::Nh90Heli,
            "tornado_jet" => Self::TornadoJet,
            "eurofighter_jet" => Self::EurofighterJet,
            "biber_avlb" => Self::BiberAvlb,
            "infantry_deu" => Self::InfantryDeu,
            "t90" => Self::T90,
            "bmp3" => Self::Bmp3,
            "brdm2" => Self::Brdm2,
            "msta_s" => Self::MstaS,
            "tunguska" => Self::Tunguska,
            "shturm_s" => Self::ShturmS,
            "ural_4320" => Self::Ural4320,
            "ka52_heli" => Self::Ka52Heli,
            "mi8_heli" => Self::Mi8Heli,
            "su25_jet" => Self::Su25Jet,
            "su27_jet" => Self::Su27Jet,
            "mtu72_avlb" => Self::Mtu72Avlb,
            "infantry_rus" => Self::InfantryRus,
            "ztz99a" => Self::Ztz99a,
            "zbd04a" => Self::Zbd04a,
            "zbl08_rec" => Self::Zbl08Rec,
            "plz05" => Self::Plz05,
            "pgz09" => Self::Pgz09,
            "aft10" => Self::Aft10,
            "sx2190" => Self::Sx2190,
            "z10_heli" => Self::Z10Heli,
            "z8_heli" => Self::Z8Heli,
            "jh7_jet" => Self::Jh7Jet,
            "j10c_jet" => Self::J10cJet,
            "gql111_avlb" => Self::Gql111Avlb,
            "infantry_chn" => Self::InfantryChn,
            "leclerc" => Self::Leclerc,
            "vbci" => Self::Vbci,
            "amx10rc" => Self::Amx10rc,
            "caesar" => Self::Caesar,
            "crotale_ng" => Self::CrotaleNg,
            "vab_mephisto" => Self::VabMephisto,
            "trm10000" => Self::Trm10000,
            "tiger_had_heli" => Self::TigerHadHeli,
            "caracal_heli" => Self::CaracalHeli,
            "mirage2000d_jet" => Self::Mirage2000dJet,
            "rafale_jet" => Self::RafaleJet,
            "sprat_avlb" => Self::SpratAvlb,
            "infantry_fra" => Self::InfantryFra,
            "challenger2" => Self::Challenger2,
            "warrior" => Self::Warrior,
            "scimitar" => Self::Scimitar,
            "as90" => Self::As90,
            "stormer_hvm" => Self::StormerHvm,
            "fv102_striker" => Self::Fv102Striker,
            "man_sv" => Self::ManSv,
            "apache_heli" => Self::ApacheHeli,
            "merlin_heli" => Self::MerlinHeli,
            "harrier_jet" => Self::HarrierJet,
            "typhoon_gbr_jet" => Self::TyphoonGbrJet,
            "titan_avlb" => Self::TitanAvlb,
            "infantry_gbr" => Self::InfantryGbr,
            other => match other.trim().to_ascii_lowercase().as_str() {
                "leopard2" | "leopard_2" | "leopard" => Self::Leopard2,
                "puma" => Self::Puma,
                "fennek" => Self::Fennek,
                "pzh2000" | "pzh_2000" | "pzh" => Self::Pzh2000,
                "gepard" | "flakpanzer_gepard" | "flakpanzer" => Self::Gepard,
                "wiesel_tow" | "wiesel-tow" | "wiesel" | "wiesel1" => Self::WieselTow,
                "man_kat1" | "man-kat1" | "man_kat_1" | "kat1" | "man_kat" => Self::ManKat1,
                "tiger_heli" | "tiger-heli" | "tiger" | "eurocopter_tiger" => Self::TigerHeli,
                "nh90_heli" | "nh90" | "nh-90" => Self::Nh90Heli,
                "tornado_jet" | "tornado-jet" | "tornado" | "panavia_tornado" => Self::TornadoJet,
                "eurofighter_jet" | "eurofighter" | "ef2000" | "typhoon" => Self::EurofighterJet,
                "biber_avlb" | "biber" | "deu_biber" => Self::BiberAvlb,
                "infantry_deu" | "infantry" => Self::InfantryDeu,
                "t90" | "t90a" | "t-90" | "t-90a" => Self::T90,
                "bmp3" | "bmp_3" | "bmp-3" => Self::Bmp3,
                "brdm2" | "brdm_2" | "brdm-2" => Self::Brdm2,
                "msta_s" | "msta-s" | "msta" | "2s19" => Self::MstaS,
                "tunguska" | "2k22" | "2s6" | "2s6m" => Self::Tunguska,
                "shturm_s" | "shturm-s" | "shturm" | "9p149" | "ataka" => Self::ShturmS,
                "ural_4320" | "ural-4320" | "ural4320" | "ural" => Self::Ural4320,
                "ka52_heli" | "ka52-heli" | "ka52" | "ka-52" | "alligator" => Self::Ka52Heli,
                "mi8_heli" | "mi8" | "mi-8" | "hip" => Self::Mi8Heli,
                "su25_jet" | "su25-jet" | "su25" | "su-25" | "frogfoot" => Self::Su25Jet,
                "su27_jet" | "su27" | "su-27" | "flanker" => Self::Su27Jet,
                "mtu72_avlb" | "mtu72" | "mtu-72" | "rus_mtu72" => Self::Mtu72Avlb,
                "infantry_rus" => Self::InfantryRus,
                _ => Self::Leopard2,
            },
        }
    }

    pub fn all() -> &'static [UnitMeshKind] {
        &[
            Self::Leopard2,
            Self::Puma,
            Self::Fennek,
            Self::Pzh2000,
            Self::Gepard,
            Self::WieselTow,
            Self::ManKat1,
            Self::TigerHeli,
            Self::Nh90Heli,
            Self::TornadoJet,
            Self::EurofighterJet,
            Self::BiberAvlb,
            Self::InfantryDeu,
            Self::T90,
            Self::Bmp3,
            Self::Brdm2,
            Self::MstaS,
            Self::Tunguska,
            Self::ShturmS,
            Self::Ural4320,
            Self::Ka52Heli,
            Self::Mi8Heli,
            Self::Su25Jet,
            Self::Su27Jet,
            Self::Mtu72Avlb,
            Self::InfantryRus,
            Self::Ztz99a,
            Self::Zbd04a,
            Self::Zbl08Rec,
            Self::Plz05,
            Self::Pgz09,
            Self::Aft10,
            Self::Sx2190,
            Self::Z10Heli,
            Self::Z8Heli,
            Self::Jh7Jet,
            Self::J10cJet,
            Self::Gql111Avlb,
            Self::InfantryChn,
            Self::Leclerc,
            Self::Vbci,
            Self::Amx10rc,
            Self::Caesar,
            Self::CrotaleNg,
            Self::VabMephisto,
            Self::Trm10000,
            Self::TigerHadHeli,
            Self::CaracalHeli,
            Self::Mirage2000dJet,
            Self::RafaleJet,
            Self::SpratAvlb,
            Self::InfantryFra,
            Self::Challenger2,
            Self::Warrior,
            Self::Scimitar,
            Self::As90,
            Self::StormerHvm,
            Self::Fv102Striker,
            Self::ManSv,
            Self::ApacheHeli,
            Self::MerlinHeli,
            Self::HarrierJet,
            Self::TyphoonGbrJet,
            Self::TitanAvlb,
            Self::InfantryGbr,
        ]
    }

    pub fn is_infantry(self) -> bool {
        matches!(
            self,
            Self::InfantryDeu
                | Self::InfantryRus
                | Self::InfantryChn
                | Self::InfantryFra
                | Self::InfantryGbr
        )
    }

    pub fn is_helicopter(self) -> bool {
        matches!(
            self,
            Self::TigerHeli
                | Self::Nh90Heli
                | Self::Ka52Heli
                | Self::Mi8Heli
                | Self::Z10Heli
                | Self::Z8Heli
                | Self::TigerHadHeli
                | Self::CaracalHeli
                | Self::ApacheHeli
                | Self::MerlinHeli
        )
    }

    pub fn is_aircraft(self) -> bool {
        matches!(
            self,
            Self::TornadoJet
                | Self::EurofighterJet
                | Self::Su25Jet
                | Self::Su27Jet
                | Self::Jh7Jet
                | Self::J10cJet
                | Self::Mirage2000dJet
                | Self::RafaleJet
                | Self::HarrierJet
                | Self::TyphoonGbrJet
        )
    }
}

#[derive(Clone, Debug)]
pub struct UnitMeshPair {
    pub hull: MeshData,
    pub turret: Option<MeshData>,
    pub turret_pivot: [f32; 3],
    pub muzzle_offset: [f32; 3],
}

pub fn build_unit_mesh(kind: UnitMeshKind) -> UnitMeshPair {
    match kind {
        UnitMeshKind::Leopard2 => build_leopard2(),
        UnitMeshKind::Puma => build_puma(),
        UnitMeshKind::Fennek => build_fennek(),
        UnitMeshKind::Pzh2000 => build_pzh2000(),
        UnitMeshKind::Gepard => build_gepard(),
        UnitMeshKind::WieselTow => build_wiesel_tow(),
        UnitMeshKind::ManKat1 => build_man_kat1(),
        UnitMeshKind::TigerHeli => build_tiger_heli(),
        UnitMeshKind::Nh90Heli => build_nh90_heli(),
        UnitMeshKind::TornadoJet => build_tornado_jet(),
        UnitMeshKind::EurofighterJet => build_eurofighter_jet(),
        UnitMeshKind::BiberAvlb => build_biber_avlb(),
        UnitMeshKind::InfantryDeu => build_infantry_deu(),
        UnitMeshKind::T90 => build_t90(),
        UnitMeshKind::Bmp3 => build_bmp3(),
        UnitMeshKind::Brdm2 => build_brdm2(),
        UnitMeshKind::MstaS => build_msta_s(),
        UnitMeshKind::Tunguska => build_tunguska(),
        UnitMeshKind::ShturmS => build_shturm_s(),
        UnitMeshKind::Ural4320 => build_ural4320(),
        UnitMeshKind::Ka52Heli => build_ka52_heli(),
        UnitMeshKind::Mi8Heli => build_mi8_heli(),
        UnitMeshKind::Su25Jet => build_su25_jet(),
        UnitMeshKind::Su27Jet => build_su27_jet(),
        UnitMeshKind::Mtu72Avlb => build_mtu72_avlb(),
        UnitMeshKind::InfantryRus => build_infantry_rus(),
        UnitMeshKind::Ztz99a => crate::unit_mesh_china::build_ztz99a(),
        UnitMeshKind::Zbd04a => crate::unit_mesh_china::build_zbd04a(),
        UnitMeshKind::Zbl08Rec => crate::unit_mesh_china::build_zbl08_rec(),
        UnitMeshKind::Plz05 => crate::unit_mesh_china::build_plz05(),
        UnitMeshKind::Pgz09 => crate::unit_mesh_china::build_pgz09(),
        UnitMeshKind::Aft10 => crate::unit_mesh_china::build_aft10(),
        UnitMeshKind::Sx2190 => crate::unit_mesh_china::build_sx2190(),
        UnitMeshKind::Z10Heli => crate::unit_mesh_china::build_z10_heli(),
        UnitMeshKind::Z8Heli => crate::unit_mesh_china::build_z8_heli(),
        UnitMeshKind::Jh7Jet => crate::unit_mesh_china::build_jh7_jet(),
        UnitMeshKind::J10cJet => crate::unit_mesh_china::build_j10c_jet(),
        UnitMeshKind::Gql111Avlb => crate::unit_mesh_china::build_gql111_avlb(),
        UnitMeshKind::InfantryChn => crate::unit_mesh_china::build_infantry_chn(),
        UnitMeshKind::Leclerc => crate::unit_mesh_france::build_leclerc(),
        UnitMeshKind::Vbci => crate::unit_mesh_france::build_vbci(),
        UnitMeshKind::Amx10rc => crate::unit_mesh_france::build_amx10rc(),
        UnitMeshKind::Caesar => crate::unit_mesh_france::build_caesar(),
        UnitMeshKind::CrotaleNg => crate::unit_mesh_france::build_crotale_ng(),
        UnitMeshKind::VabMephisto => crate::unit_mesh_france::build_vab_mephisto(),
        UnitMeshKind::Trm10000 => crate::unit_mesh_france::build_trm10000(),
        UnitMeshKind::TigerHadHeli => crate::unit_mesh_france::build_tiger_had_heli(),
        UnitMeshKind::CaracalHeli => crate::unit_mesh_france::build_caracal_heli(),
        UnitMeshKind::Mirage2000dJet => crate::unit_mesh_france::build_mirage2000d_jet(),
        UnitMeshKind::RafaleJet => crate::unit_mesh_france::build_rafale_jet(),
        UnitMeshKind::SpratAvlb => crate::unit_mesh_france::build_sprat_avlb(),
        UnitMeshKind::InfantryFra => crate::unit_mesh_france::build_infantry_fra(),
        UnitMeshKind::Challenger2 => crate::unit_mesh_britain::build_challenger2(),
        UnitMeshKind::Warrior => crate::unit_mesh_britain::build_warrior(),
        UnitMeshKind::Scimitar => crate::unit_mesh_britain::build_scimitar(),
        UnitMeshKind::As90 => crate::unit_mesh_britain::build_as90(),
        UnitMeshKind::StormerHvm => crate::unit_mesh_britain::build_stormer_hvm(),
        UnitMeshKind::Fv102Striker => crate::unit_mesh_britain::build_fv102_striker(),
        UnitMeshKind::ManSv => crate::unit_mesh_britain::build_man_sv(),
        UnitMeshKind::ApacheHeli => crate::unit_mesh_britain::build_apache_heli(),
        UnitMeshKind::MerlinHeli => crate::unit_mesh_britain::build_merlin_heli(),
        UnitMeshKind::HarrierJet => crate::unit_mesh_britain::build_harrier_jet(),
        UnitMeshKind::TyphoonGbrJet => crate::unit_mesh_britain::build_typhoon_gbr_jet(),
        UnitMeshKind::TitanAvlb => crate::unit_mesh_britain::build_titan_avlb(),
        UnitMeshKind::InfantryGbr => crate::unit_mesh_britain::build_infantry_gbr(),
    }
}

/// Sleek tapered glowing tracer bolt along `+Z`, unit length `1.0` (`-0.5..=0.5`), max radius `0.18`.
pub fn build_tracer_mesh() -> MeshData {
    let mut m = MeshData::new();
    let segs: u32 = 10;
    let profile: &[(f32, f32, [f32; 3])] = &[
        (-0.50, 0.0, [1.0, 0.48, 0.14]),
        (-0.22, 0.085, [1.0, 0.64, 0.22]),
        (0.14, 0.155, [1.0, 0.80, 0.36]),
        (0.28, 0.18, [1.0, 0.90, 0.56]),
        (0.41, 0.115, [1.0, 0.96, 0.78]),
        (0.50, 0.0, [1.0, 0.99, 0.90]),
    ];

    for w in profile.windows(2) {
        let (z0, r0, c0) = w[0];
        let (z1, r1, c1) = w[1];
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let d0 = Vec3::new(a0.cos(), a0.sin(), 0.0);
            let d1 = Vec3::new(a1.cos(), a1.sin(), 0.0);
            let p0 = d0 * r0 + Vec3::Z * z0;
            let p1 = d1 * r0 + Vec3::Z * z0;
            let p2 = d1 * r1 + Vec3::Z * z1;
            let p3 = d0 * r1 + Vec3::Z * z1;
            let dz = (z1 - z0).max(1e-5);
            let slope = (r0 - r1) / dz;
            let n0 = (d0 + Vec3::Z * slope).normalize_or(Vec3::Z).to_array();
            let n1 = (d1 + Vec3::Z * slope).normalize_or(Vec3::Z).to_array();

            if r0 <= 1e-5 {
                let tip_n = Vec3::new(0.0, 0.0, -1.0).to_array();
                push_tri_verts(
                    &mut m,
                    [
                        make_vert(p0, tip_n, c0, [0.5, 0.0], MAT_EMISSIVE, ROLE_FIXED),
                        make_vert(p2, n1, c1, [1.0, 0.2], MAT_EMISSIVE, ROLE_FIXED),
                        make_vert(p3, n0, c1, [0.0, 0.2], MAT_EMISSIVE, ROLE_FIXED),
                    ],
                );
            } else if r1 <= 1e-5 {
                let tip_n = Vec3::Z.to_array();
                push_tri_verts(
                    &mut m,
                    [
                        make_vert(p0, n0, c0, [0.0, 0.8], MAT_EMISSIVE, ROLE_FIXED),
                        make_vert(p1, n1, c0, [1.0, 0.8], MAT_EMISSIVE, ROLE_FIXED),
                        make_vert(p2, tip_n, c1, [0.5, 1.0], MAT_EMISSIVE, ROLE_FIXED),
                    ],
                );
            } else {
                m.push_quad_custom([
                    make_vert(p0, n0, c0, [0.0, z0 + 0.5], MAT_EMISSIVE, ROLE_FIXED),
                    make_vert(p1, n1, c0, [1.0, z0 + 0.5], MAT_EMISSIVE, ROLE_FIXED),
                    make_vert(p2, n1, c1, [1.0, z1 + 0.5], MAT_EMISSIVE, ROLE_FIXED),
                    make_vert(p3, n0, c1, [0.0, z1 + 0.5], MAT_EMISSIVE, ROLE_FIXED),
                ]);
            }
        }
    }
    m
}

/// Smooth-shaded unit sphere (`radius = 1.0`) for smoke clouds, explosions, and muzzle flashes.
pub fn build_sphere_mesh(rings: u32, segs: u32) -> MeshData {
    let rings = rings.max(2);
    let segs = segs.max(3);
    let mut m = MeshData::new();

    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let theta = v * PI;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let phi = u * TAU;
            let p = if r == 0 {
                Vec3::Y
            } else if r == rings {
                Vec3::NEG_Y
            } else {
                Vec3::new(sin_t * phi.cos(), cos_t, sin_t * phi.sin())
            };
            m.vertices.push(make_vert(
                p,
                p.to_array(),
                [1.0, 1.0, 1.0],
                [u, v],
                MAT_PAINT,
                ROLE_PRIMARY,
            ));
        }
    }

    let stride = segs + 1;
    for r in 0..rings {
        for s in 0..segs {
            let v00 = r * stride + s;
            let v01 = v00 + 1;
            let v10 = (r + 1) * stride + s;
            let v11 = v10 + 1;
            if r == 0 {
                m.indices.extend_from_slice(&[v00, v11, v10]);
            } else if r + 1 == rings {
                m.indices.extend_from_slice(&[v00, v01, v11]);
            } else {
                m.indices
                    .extend_from_slice(&[v00, v01, v11, v00, v11, v10]);
            }
        }
    }
    m
}

/// Flat horizontal annulus at `y = 0.0` facing `+Y` for ground selection rings and capture borders.
pub fn build_ring_mesh(inner_r: f32, outer_r: f32, segs: u32) -> MeshData {
    let segs = segs.max(3);
    let r_in = inner_r.min(outer_r).max(0.0);
    let r_out = inner_r.max(outer_r).max(r_in + 1e-4);
    let mut m = MeshData::new();

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let u0 = i as f32 / segs as f32;
        let u1 = (i + 1) as f32 / segs as f32;
        let d0 = Vec3::new(a0.cos(), 0.0, a0.sin());
        let d1 = Vec3::new(a1.cos(), 0.0, a1.sin());
        let up = [0.0, 1.0, 0.0];
        m.push_quad_custom([
            make_vert(d0 * r_in, up, [1.0, 1.0, 1.0], [u0, 0.0], MAT_EMISSIVE, ROLE_PRIMARY),
            make_vert(d1 * r_in, up, [1.0, 1.0, 1.0], [u1, 0.0], MAT_EMISSIVE, ROLE_PRIMARY),
            make_vert(d1 * r_out, up, [1.0, 1.0, 1.0], [u1, 1.0], MAT_EMISSIVE, ROLE_PRIMARY),
            make_vert(d0 * r_out, up, [1.0, 1.0, 1.0], [u0, 1.0], MAT_EMISSIVE, ROLE_PRIMARY),
        ]);
    }
    m
}

// ============================================================================
// Low-level geometry helpers
// ============================================================================

#[inline]
pub(crate) fn make_vert(
    pos: Vec3,
    normal: [f32; 3],
    color: [f32; 3],
    uv: [f32; 2],
    mat: f32,
    role: f32,
) -> InstVertex {
    InstVertex {
        pos: pos.to_array(),
        normal,
        color,
        uv,
        wind_and_role: [mat, role],
        mat_id: -1.0,
    }
}

#[inline]
pub(crate) fn shade_color(color: [f32; 3], factor: f32) -> [f32; 3] {
    [
        (color[0] * factor).clamp(0.0, 1.0),
        (color[1] * factor).clamp(0.0, 1.0),
        (color[2] * factor).clamp(0.0, 1.0),
    ]
}

#[inline]
pub(crate) fn face_shade(color: [f32; 3], normal: Vec3, role: f32) -> [f32; 3] {
    if role == ROLE_FIXED {
        let f = 0.88 + 0.14 * normal.y;
        shade_color(color, f.clamp(0.76, 1.04))
    } else {
        // Keep tintable armor bright `[0.84..1.0]` with subtle panel direction contrast.
        let f = (0.93 + 0.07 * normal.y + 0.02 * normal.z).clamp(0.84, 1.0);
        shade_color(color, f)
    }
}

pub(crate) fn push_tri_verts(m: &mut MeshData, verts: [InstVertex; 3]) {
    let base = m.vertices.len() as u32;
    m.vertices.extend_from_slice(&verts);
    m.indices.extend_from_slice(&[base, base + 1, base + 2]);
}

pub(crate) fn push_box(m: &mut MeshData, center: Vec3, size: Vec3, color: [f32; 3], mat: f32, role: f32) {
    let (top_ao, bot_ao) = if role == ROLE_FIXED {
        (1.0, 0.78)
    } else {
        (1.0, 0.88)
    };
    m.push_box(center, size, color, top_ao, bot_ao, mat, role);
}

pub(crate) fn push_rotated_box(
    m: &mut MeshData,
    center: Vec3,
    size: Vec3,
    rot: Quat,
    color: [f32; 3],
    mat: f32,
    role: f32,
) {
    let h = size * 0.5;
    let local = [
        Vec3::new(-h.x, -h.y, -h.z), // 0: ---
        Vec3::new(h.x, -h.y, -h.z),  // 1: +--
        Vec3::new(h.x, h.y, -h.z),   // 2: ++-
        Vec3::new(-h.x, h.y, -h.z),  // 3: -+-
        Vec3::new(-h.x, -h.y, h.z),  // 4: --+
        Vec3::new(h.x, -h.y, h.z),   // 5: +-+
        Vec3::new(h.x, h.y, h.z),    // 6: +++
        Vec3::new(-h.x, h.y, h.z),   // 7: -++
    ];
    let p: [Vec3; 8] = local.map(|v| center + rot * v);
    let faces = [
        [4, 5, 6, 7], // +Z
        [1, 0, 3, 2], // -Z
        [5, 1, 2, 6], // +X
        [0, 4, 7, 3], // -X
        [7, 6, 2, 3], // +Y
        [0, 1, 5, 4], // -Y
    ];
    for [a, b, c, d] in faces {
        let n = (p[b] - p[a]).cross(p[c] - p[a]).normalize_or(Vec3::Y);
        let col = face_shade(color, n, role);
        m.push_quad(p[a], p[b], p[c], p[d], col, mat, role);
    }
}

/// Tapered capped cylinder oriented between any two 3D points `start` and `end`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_capped_cylinder(
    m: &mut MeshData,
    start: Vec3,
    end: Vec3,
    r_start: f32,
    r_end: f32,
    segs: u32,
    color: [f32; 3],
    mat: f32,
    role: f32,
) {
    let segs = segs.max(3);
    let delta = end - start;
    let len = delta.length();
    if len < 1e-5 {
        return;
    }
    let dir = delta / len;
    let ref_up = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let u = dir.cross(ref_up).normalize_or(Vec3::X);
    let v = dir.cross(u).normalize_or(Vec3::Z);
    let slope = (r_start - r_end) / len;

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let d0 = u * a0.cos() + v * a0.sin();
        let d1 = u * a1.cos() + v * a1.sin();
        let p0 = start + d0 * r_start;
        let p1 = start + d1 * r_start;
        let p2 = end + d1 * r_end;
        let p3 = end + d0 * r_end;
        let n0 = (d0 + dir * slope).normalize_or(d0);
        let n1 = (d1 + dir * slope).normalize_or(d1);
        let c0 = face_shade(color, n0, role);
        let c1 = face_shade(color, n1, role);
        m.push_quad_custom([
            make_vert(p0, n0.to_array(), c0, [i as f32 / segs as f32, 0.0], mat, role),
            make_vert(
                p1,
                n1.to_array(),
                c1,
                [(i + 1) as f32 / segs as f32, 0.0],
                mat,
                role,
            ),
            make_vert(
                p2,
                n1.to_array(),
                c1,
                [(i + 1) as f32 / segs as f32, 1.0],
                mat,
                role,
            ),
            make_vert(p3, n0.to_array(), c0, [i as f32 / segs as f32, 1.0], mat, role),
        ]);
    }

    if r_end > 1e-5 {
        let n = dir;
        let col = face_shade(color, n, role);
        let na = n.to_array();
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let q0 = end + (u * a0.cos() + v * a0.sin()) * r_end;
            let q1 = end + (u * a1.cos() + v * a1.sin()) * r_end;
            push_tri_verts(
                m,
                [
                    make_vert(end, na, col, [0.5, 0.5], mat, role),
                    make_vert(q0, na, col, [0.5 + 0.5 * a0.cos(), 0.5 + 0.5 * a0.sin()], mat, role),
                    make_vert(q1, na, col, [0.5 + 0.5 * a1.cos(), 0.5 + 0.5 * a1.sin()], mat, role),
                ],
            );
        }
    }

    if r_start > 1e-5 {
        let n = -dir;
        let col = face_shade(color, n, role);
        let na = n.to_array();
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let q0 = start + (u * a0.cos() + v * a0.sin()) * r_start;
            let q1 = start + (u * a1.cos() + v * a1.sin()) * r_start;
            push_tri_verts(
                m,
                [
                    make_vert(start, na, col, [0.5, 0.5], mat, role),
                    make_vert(q1, na, col, [0.5 + 0.5 * a1.cos(), 0.5 + 0.5 * a1.sin()], mat, role),
                    make_vert(q0, na, col, [0.5 + 0.5 * a0.cos(), 0.5 + 0.5 * a0.sin()], mat, role),
                ],
            );
        }
    }
}

/// Extrudes a convex 2D `(z, y)` side profile from `x_min` to `x_max` with outward CCW winding.
pub(crate) fn push_extruded_x_profile(
    m: &mut MeshData,
    profile_zy: &[(f32, f32)],
    x_min: f32,
    x_max: f32,
    color: [f32; 3],
    mat: f32,
    role: f32,
) {
    if profile_zy.len() < 3 {
        return;
    }
    let mut pts: Vec<(f32, f32)> = profile_zy.to_vec();
    let mut area = 0.0_f32;
    for i in 0..pts.len() {
        let (z0, y0) = pts[i];
        let (z1, y1) = pts[(i + 1) % pts.len()];
        area += z0 * y1 - z1 * y0;
    }
    if area < 0.0 {
        pts.reverse();
    }

    let n = pts.len();
    for i in 0..n {
        let (z0, y0) = pts[i];
        let (z1, y1) = pts[(i + 1) % n];
        let p0 = Vec3::new(x_max, y0, z0);
        let p1 = Vec3::new(x_max, y1, z1);
        let p2 = Vec3::new(x_min, y1, z1);
        let p3 = Vec3::new(x_min, y0, z0);
        let norm = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);
        let col = face_shade(color, norm, role);
        m.push_quad(p0, p1, p2, p3, col, mat, role);
    }

    // -X cap (CCW in ZY faces -X since Z x Y = -X).
    let neg_x = Vec3::NEG_X;
    let c_neg = face_shade(color, neg_x, role);
    let n_neg = neg_x.to_array();
    let p0_neg = Vec3::new(x_min, pts[0].1, pts[0].0);
    for i in 1..(n - 1) {
        let pi = Vec3::new(x_min, pts[i].1, pts[i].0);
        let pi1 = Vec3::new(x_min, pts[i + 1].1, pts[i + 1].0);
        push_tri_verts(
            m,
            [
                make_vert(p0_neg, n_neg, c_neg, [0.0, 0.0], mat, role),
                make_vert(pi, n_neg, c_neg, [1.0, 0.0], mat, role),
                make_vert(pi1, n_neg, c_neg, [1.0, 1.0], mat, role),
            ],
        );
    }

    // +X cap.
    let pos_x = Vec3::X;
    let c_pos = face_shade(color, pos_x, role);
    let n_pos = pos_x.to_array();
    let p0_pos = Vec3::new(x_max, pts[0].1, pts[0].0);
    for i in 1..(n - 1) {
        let pi = Vec3::new(x_max, pts[i].1, pts[i].0);
        let pi1 = Vec3::new(x_max, pts[i + 1].1, pts[i + 1].0);
        push_tri_verts(
            m,
            [
                make_vert(p0_pos, n_pos, c_pos, [0.0, 0.0], mat, role),
                make_vert(pi1, n_pos, c_pos, [1.0, 1.0], mat, role),
                make_vert(pi, n_pos, c_pos, [1.0, 0.0], mat, role),
            ],
        );
    }
}

/// Lofts a convex 2D `(x, z)` polygon from `bot_xz` at `y_min` to `top_xz` at `y_max`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_frustum_y_polygon(
    m: &mut MeshData,
    bot_xz: &[(f32, f32)],
    top_xz: &[(f32, f32)],
    y_min: f32,
    y_max: f32,
    color: [f32; 3],
    mat: f32,
    role: f32,
) {
    assert_eq!(bot_xz.len(), top_xz.len());
    if bot_xz.len() < 3 {
        return;
    }
    let mut b: Vec<(f32, f32)> = bot_xz.to_vec();
    let mut t: Vec<(f32, f32)> = top_xz.to_vec();
    let mut area = 0.0_f32;
    for i in 0..b.len() {
        let (x0, z0) = b[i];
        let (x1, z1) = b[(i + 1) % b.len()];
        area += x0 * z1 - x1 * z0;
    }
    if area < 0.0 {
        b.reverse();
        t.reverse();
    }

    let n = b.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let bi = Vec3::new(b[i].0, y_min, b[i].1);
        let ti = Vec3::new(t[i].0, y_max, t[i].1);
        let tj = Vec3::new(t[j].0, y_max, t[j].1);
        let bj = Vec3::new(b[j].0, y_min, b[j].1);
        let norm = (ti - bi).cross(tj - bi).normalize_or(Vec3::Y);
        let col = face_shade(color, norm, role);
        m.push_quad(bi, ti, tj, bj, col, mat, role);
    }

    // Top cap (+Y).
    let up = Vec3::Y;
    let c_top = face_shade(color, up, role);
    let n_top = up.to_array();
    let p0_t = Vec3::new(t[0].0, y_max, t[0].1);
    for i in 1..(n - 1) {
        let pi = Vec3::new(t[i].0, y_max, t[i].1);
        let pi1 = Vec3::new(t[i + 1].0, y_max, t[i + 1].1);
        push_tri_verts(
            m,
            [
                make_vert(p0_t, n_top, c_top, [0.0, 0.0], mat, role),
                make_vert(pi1, n_top, c_top, [1.0, 1.0], mat, role),
                make_vert(pi, n_top, c_top, [1.0, 0.0], mat, role),
            ],
        );
    }

    // Bottom cap (-Y).
    let dn = Vec3::NEG_Y;
    let c_bot = face_shade(color, dn, role);
    let n_bot = dn.to_array();
    let p0_b = Vec3::new(b[0].0, y_min, b[0].1);
    for i in 1..(n - 1) {
        let pi = Vec3::new(b[i].0, y_min, b[i].1);
        let pi1 = Vec3::new(b[i + 1].0, y_min, b[i + 1].1);
        push_tri_verts(
            m,
            [
                make_vert(p0_b, n_bot, c_bot, [0.0, 0.0], mat, role),
                make_vert(pi, n_bot, c_bot, [1.0, 0.0], mat, role),
                make_vert(pi1, n_bot, c_bot, [1.0, 1.0], mat, role),
            ],
        );
    }
}

/// Extrudes a convex 2D `(x, y)` cross-section from `z_min` to `z_max` with outward CCW winding.
pub(crate) fn push_extruded_z_profile(
    m: &mut MeshData,
    profile_xy: &[(f32, f32)],
    z_min: f32,
    z_max: f32,
    color: [f32; 3],
    mat: f32,
    role: f32,
) {
    if profile_xy.len() < 3 {
        return;
    }
    let mut pts: Vec<(f32, f32)> = profile_xy.to_vec();
    let mut area = 0.0_f32;
    for i in 0..pts.len() {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        area += x0 * y1 - x1 * y0;
    }
    if area < 0.0 {
        pts.reverse();
    }

    let n = pts.len();
    for i in 0..n {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % n];
        let p0 = Vec3::new(x0, y0, z_min);
        let p1 = Vec3::new(x1, y1, z_min);
        let p2 = Vec3::new(x1, y1, z_max);
        let p3 = Vec3::new(x0, y0, z_max);
        let norm = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);
        let col = face_shade(color, norm, role);
        m.push_quad(p0, p1, p2, p3, col, mat, role);
    }

    // +Z cap (CCW in XY faces +Z since X x Y = +Z).
    let pos_z = Vec3::Z;
    let c_pos = face_shade(color, pos_z, role);
    let n_pos = pos_z.to_array();
    let p0_pos = Vec3::new(pts[0].0, pts[0].1, z_max);
    for i in 1..(n - 1) {
        let pi = Vec3::new(pts[i].0, pts[i].1, z_max);
        let pi1 = Vec3::new(pts[i + 1].0, pts[i + 1].1, z_max);
        push_tri_verts(
            m,
            [
                make_vert(p0_pos, n_pos, c_pos, [0.0, 0.0], mat, role),
                make_vert(pi, n_pos, c_pos, [1.0, 0.0], mat, role),
                make_vert(pi1, n_pos, c_pos, [1.0, 1.0], mat, role),
            ],
        );
    }

    // -Z cap.
    let neg_z = Vec3::NEG_Z;
    let c_neg = face_shade(color, neg_z, role);
    let n_neg = neg_z.to_array();
    let p0_neg = Vec3::new(pts[0].0, pts[0].1, z_min);
    for i in 1..(n - 1) {
        let pi = Vec3::new(pts[i].0, pts[i].1, z_min);
        let pi1 = Vec3::new(pts[i + 1].0, pts[i + 1].1, z_min);
        push_tri_verts(
            m,
            [
                make_vert(p0_neg, n_neg, c_neg, [0.0, 0.0], mat, role),
                make_vert(pi1, n_neg, c_neg, [1.0, 1.0], mat, role),
                make_vert(pi, n_neg, c_neg, [1.0, 0.0], mat, role),
            ],
        );
    }
}

/// Builds a convex tapered wing/stabilizer/fin slab with automatic outward CCW winding.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_wing_panel(
    m: &mut MeshData,
    root_lead: Vec3,
    root_trail: Vec3,
    tip_lead: Vec3,
    tip_trail: Vec3,
    root_thick: f32,
    tip_thick: f32,
    color: [f32; 3],
    mat: f32,
    role: f32,
) {
    let span_dir = ((tip_lead + tip_trail) * 0.5 - (root_lead + root_trail) * 0.5)
        .normalize_or(Vec3::X);
    let chord_dir = (root_lead - root_trail).normalize_or(Vec3::Z);
    let thick_dir = span_dir.cross(chord_dir).normalize_or(Vec3::Y);
    let hr = thick_dir * (root_thick * 0.5);
    let ht = thick_dir * (tip_thick * 0.5);

    let p = [
        root_lead + hr,   // 0
        root_trail + hr,  // 1
        tip_trail + ht,   // 2
        tip_lead + ht,    // 3
        root_lead - hr,   // 4
        root_trail - hr,  // 5
        tip_trail - ht,   // 6
        tip_lead - ht,    // 7
    ];
    let center: Vec3 = p.iter().copied().sum::<Vec3>() / 8.0;
    let faces = [
        [0, 1, 2, 3], // +thick
        [7, 6, 5, 4], // -thick
        [0, 3, 7, 4], // leading edge
        [1, 5, 6, 2], // trailing edge
        [0, 4, 5, 1], // root cap
        [3, 2, 6, 7], // tip cap
    ];
    for [a, b, c, d] in faces {
        let fc = (p[a] + p[b] + p[c] + p[d]) * 0.25;
        let raw_n = (p[b] - p[a]).cross(p[c] - p[a]);
        if raw_n.dot(fc - center) >= 0.0 {
            let n = raw_n.normalize_or(Vec3::Y);
            let col = face_shade(color, n, role);
            m.push_quad(p[a], p[b], p[c], p[d], col, mat, role);
        } else {
            let n = (-raw_n).normalize_or(Vec3::Y);
            let col = face_shade(color, n, role);
            m.push_quad(p[a], p[d], p[c], p[b], col, mat, role);
        }
    }
}

/// Builds a swept rotor blade radiating along `+X` in local space, rotated by `yaw` around `Y`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_rotor_blade(
    m: &mut MeshData,
    hub_center: Vec3,
    yaw: f32,
    inner_r: f32,
    outer_r: f32,
    chord: f32,
    thickness: f32,
    pitch_rad: f32,
) {
    let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch_rad);
    let len = outer_r - inner_r;
    // Root pitch arm connector.
    push_rotated_box(
        m,
        hub_center + Quat::from_rotation_y(yaw) * Vec3::new(inner_r * 0.65, 0.0, 0.0),
        Vec3::new(inner_r * 0.78, thickness * 1.6, chord * 0.42),
        rot,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Main airfoil blade body.
    let mid_r = inner_r + len * 0.46;
    push_rotated_box(
        m,
        hub_center + Quat::from_rotation_y(yaw) * Vec3::new(mid_r, 0.0, 0.0),
        Vec3::new(len * 0.92, thickness, chord),
        rot,
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    // Tip cap stripe for high visibility when spinning.
    let tip_r = outer_r - len * 0.04;
    push_rotated_box(
        m,
        hub_center + Quat::from_rotation_y(yaw) * Vec3::new(tip_r, 0.0, 0.0),
        Vec3::new(len * 0.08, thickness * 0.95, chord * 0.92),
        rot,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
}

/// Builds a cylindrical dish with raised rim and central feed horn pointing along `forward`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_radar_dish(
    m: &mut MeshData,
    center: Vec3,
    forward: Vec3,
    radius: f32,
    depth: f32,
    segs: u32,
    rim_role: f32,
) {
    let dir = forward.normalize_or(Vec3::Z);
    // Back housing.
    push_capped_cylinder(
        m,
        center - dir * depth,
        center,
        radius * 0.56,
        radius,
        segs,
        COL_ARMOR_MID,
        MAT_PAINT,
        rim_role,
    );
    // Outer bezel rim ring.
    push_capped_cylinder(
        m,
        center,
        center + dir * (depth * 0.28),
        radius * 1.02,
        radius * 0.96,
        segs,
        COL_ACCENT,
        MAT_PAINT,
        rim_role,
    );
    // Inner dark reflector face.
    push_capped_cylinder(
        m,
        center + dir * (depth * 0.24),
        center + dir * (depth * 0.30),
        radius * 0.88,
        radius * 0.86,
        segs,
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Feed horn stalk + tip cap.
    push_capped_cylinder(
        m,
        center + dir * (depth * 0.26),
        center + dir * (depth * 1.65),
        radius * 0.075,
        radius * 0.055,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        m,
        center + dir * (depth * 1.55),
        center + dir * (depth * 1.85),
        radius * 0.13,
        radius * 0.10,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
}

/// Adds a horizontal tire/roadwheel centered at `center`, axle along `X`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_wheel(
    m: &mut MeshData,
    center: Vec3,
    radius: f32,
    width: f32,
    segs: u32,
    tread_blocks: bool,
    rim_color: [f32; 3],
    rim_role: f32,
) {
    let hw = width * 0.5;
    let start = center - Vec3::X * hw;
    let end = center + Vec3::X * hw;
    push_capped_cylinder(m, start, end, radius, radius, segs, COL_RUBBER, MAT_RUBBER, ROLE_FIXED);

    // Outer/inner recessed armor rims and central hub bolts.
    let rim_r = radius * 0.64;
    let rim_w = width * 0.08;
    push_capped_cylinder(
        m,
        center + Vec3::X * (hw - rim_w * 0.2),
        center + Vec3::X * (hw + rim_w * 0.55),
        rim_r,
        rim_r * 0.90,
        segs.min(12),
        rim_color,
        MAT_PAINT,
        rim_role,
    );
    push_capped_cylinder(
        m,
        center - Vec3::X * (hw + rim_w * 0.55),
        center - Vec3::X * (hw - rim_w * 0.2),
        rim_r * 0.90,
        rim_r,
        segs.min(12),
        rim_color,
        MAT_PAINT,
        rim_role,
    );
    let hub_r = radius * 0.26;
    push_capped_cylinder(
        m,
        center + Vec3::X * (hw + rim_w * 0.45),
        center + Vec3::X * (hw + rim_w * 1.45),
        hub_r,
        hub_r * 0.85,
        8,
        COL_WHEEL_HUB,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        m,
        center - Vec3::X * (hw + rim_w * 1.45),
        center - Vec3::X * (hw + rim_w * 0.45),
        hub_r * 0.85,
        hub_r,
        8,
        COL_WHEEL_HUB,
        MAT_METAL,
        ROLE_FIXED,
    );

    if tread_blocks {
        let count = 12_u32;
        let lug_h = radius * 0.06;
        let lug_r = radius - lug_h * 0.5;
        for i in 0..count {
            let a = (i as f32 / count as f32) * TAU;
            let p = center + Vec3::new(0.0, a.sin() * lug_r, a.cos() * lug_r);
            let rot = Quat::from_rotation_x(-a);
            push_rotated_box(
                m,
                p,
                Vec3::new(width * 0.96, radius * 0.14, lug_h),
                rot,
                COL_RUBBER_DARK,
                MAT_RUBBER,
                ROLE_FIXED,
            );
        }
    }
}

/// Builds one full tracked running-gear side strictly grounded at `y = 0.0`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_track_assembly(
    m: &mut MeshData,
    x_center: f32,
    track_width: f32,
    z_contact_rear: f32,
    z_contact_front: f32,
    num_roadwheels: usize,
    wheel_r: f32,
    z_sprocket: f32,
    y_sprocket: f32,
    r_sprocket: f32,
    z_idler: f32,
    y_idler: f32,
    r_idler: f32,
    thickness: f32,
    rear_is_sprocket: bool,
) {
    let hw = track_width * 0.5;
    let x0 = x_center - hw;
    let x1 = x_center + hw;

    // Grounded bottom track run resting at y = 0.0..thickness.
    let bot_len = (z_contact_front - z_contact_rear) + 0.12;
    let bot_center_z = 0.5 * (z_contact_rear + z_contact_front);
    push_box(
        m,
        Vec3::new(x_center, thickness * 0.5, bot_center_z),
        Vec3::new(track_width, thickness, bot_len),
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );

    // Top track run stretching between idler and sprocket.
    let y_top_rear = y_sprocket + r_sprocket;
    let y_top_front = y_idler + r_idler;
    let profile_top = [
        (z_sprocket, y_top_rear),
        (z_idler, y_top_front),
        (z_idler, y_top_front + thickness),
        (z_sprocket, y_top_rear + thickness),
    ];
    push_extruded_x_profile(m, &profile_top, x0, x1, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    // Sloped front and rear track ramps linking ground run to idler/sprocket.
    let front_ramp = [
        (z_contact_front, 0.0),
        (z_idler + r_idler * 0.92, y_idler - r_idler * 0.15),
        (z_idler + r_idler * 0.80, y_idler + r_idler * 0.08),
        (z_contact_front, thickness),
    ];
    push_extruded_x_profile(m, &front_ramp, x0, x1, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    let rear_ramp = [
        (z_sprocket - r_sprocket * 0.92, y_sprocket - r_sprocket * 0.15),
        (z_contact_rear, 0.0),
        (z_contact_rear, thickness),
        (z_sprocket - r_sprocket * 0.80, y_sprocket + r_sprocket * 0.08),
    ];
    push_extruded_x_profile(m, &rear_ramp, x0, x1, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    // Drive sprocket & idler rubber-wrapped bands.
    push_capped_cylinder(
        m,
        Vec3::new(x0, y_sprocket, z_sprocket),
        Vec3::new(x1, y_sprocket, z_sprocket),
        r_sprocket + thickness * 0.85,
        r_sprocket + thickness * 0.85,
        12,
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        m,
        Vec3::new(x0, y_idler, z_idler),
        Vec3::new(x1, y_idler, z_idler),
        r_idler + thickness * 0.85,
        r_idler + thickness * 0.85,
        12,
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );

    // Sprocket & idler metal cores.
    let hub_c_rear = if rear_is_sprocket {
        COL_GUNMETAL_LIGHT
    } else {
        COL_WHEEL_HUB
    };
    let hub_c_front = if rear_is_sprocket {
        COL_WHEEL_HUB
    } else {
        COL_GUNMETAL_LIGHT
    };
    push_capped_cylinder(
        m,
        Vec3::new(x0 - 0.02, y_sprocket, z_sprocket),
        Vec3::new(x1 + 0.02, y_sprocket, z_sprocket),
        r_sprocket * 0.72,
        r_sprocket * 0.72,
        10,
        hub_c_rear,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        m,
        Vec3::new(x0 - 0.02, y_idler, z_idler),
        Vec3::new(x1 + 0.02, y_idler, z_idler),
        r_idler * 0.72,
        r_idler * 0.72,
        10,
        hub_c_front,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Roadwheels resting directly on top of the bottom track run.
    let wheel_y = thickness + wheel_r;
    for i in 0..num_roadwheels {
        let t = if num_roadwheels <= 1 {
            0.5
        } else {
            i as f32 / (num_roadwheels - 1) as f32
        };
        let wz = z_contact_rear + t * (z_contact_front - z_contact_rear);
        push_wheel(
            m,
            Vec3::new(x_center, wheel_y, wz),
            wheel_r,
            track_width * 0.90,
            12,
            false,
            COL_ARMOR_DARK,
            ROLE_PRIMARY,
        );
    }

    // Track pad ribs along bottom visible flanks for silhouette bite.
    let pads = num_roadwheels * 2 + 2;
    for i in 0..pads {
        let t = (i as f32 + 0.5) / pads as f32;
        let pz = z_contact_rear + t * (z_contact_front - z_contact_rear);
        push_box(
            m,
            Vec3::new(x_center, thickness * 0.5, pz),
            Vec3::new(track_width + 0.02, thickness * 0.85, 0.06),
            COL_RUBBER,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }
}

/// Multi-tube angled smoke grenade launcher cluster mounted on turret cheek.
pub(crate) fn push_smoke_pod(
    m: &mut MeshData,
    base: Vec3,
    yaw: f32,
    pitch: f32,
    cols: usize,
    rows: usize,
    role: f32,
) {
    let pod_rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch);
    let back_size = Vec3::new(cols as f32 * 0.095 + 0.05, rows as f32 * 0.095 + 0.05, 0.08);
    push_rotated_box(m, base, back_size, pod_rot, COL_ACCENT_DARK, MAT_PAINT, role);
    for r in 0..rows {
        for c in 0..cols {
            let ox = (c as f32 - (cols as f32 - 1.0) * 0.5) * 0.095;
            let oy = (r as f32 - (rows as f32 - 1.0) * 0.5) * 0.095;
            let fan_yaw = yaw + (c as f32 - (cols as f32 - 1.0) * 0.5) * 0.08;
            let fan_pitch = pitch + r as f32 * 0.07;
            let dir = (Quat::from_rotation_y(fan_yaw) * Quat::from_rotation_x(-fan_pitch)) * Vec3::Z;
            let start = base + pod_rot * Vec3::new(ox, oy, 0.02);
            let end = start + dir * 0.24;
            push_capped_cylinder(m, start, end, 0.036, 0.038, 6, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        }
    }
}

pub(crate) fn push_hatch(m: &mut MeshData, center: Vec3, radius: f32, height: f32, role: f32) {
    push_capped_cylinder(
        m,
        center,
        center + Vec3::Y * height,
        radius,
        radius * 0.94,
        10,
        COL_ARMOR_MID,
        MAT_PAINT,
        role,
    );
    push_capped_cylinder(
        m,
        center + Vec3::Y * height,
        center + Vec3::Y * (height + 0.03),
        radius * 0.78,
        radius * 0.74,
        10,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
}

pub(crate) fn push_antenna(m: &mut MeshData, base: Vec3, height: f32, tilt_z: f32) {
    push_capped_cylinder(
        m,
        base,
        base + Vec3::Y * 0.14,
        0.024,
        0.018,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    let tip = base + Vec3::new(0.0, height, tilt_z);
    push_capped_cylinder(
        m,
        base + Vec3::Y * 0.12,
        tip,
        0.011,
        0.004,
        5,
        COL_RUBBER_DARK,
        MAT_METAL,
        ROLE_FIXED,
    );
}

pub(crate) fn push_commander_mg(m: &mut MeshData, base: Vec3, scale: f32) {
    push_capped_cylinder(
        m,
        base,
        base + Vec3::Y * (0.24 * scale),
        0.03 * scale,
        0.025 * scale,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    let rec = base + Vec3::new(0.0, 0.27 * scale, 0.0);
    push_box(
        m,
        rec,
        Vec3::new(0.09 * scale, 0.10 * scale, 0.34 * scale),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        m,
        rec + Vec3::new(0.08 * scale, -0.02 * scale, 0.04 * scale),
        Vec3::new(0.09 * scale, 0.11 * scale, 0.16 * scale),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(
        m,
        rec + Vec3::new(0.0, 0.01 * scale, 0.16 * scale),
        rec + Vec3::new(0.0, 0.01 * scale, 0.88 * scale),
        0.022 * scale,
        0.016 * scale,
        6,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        m,
        rec + Vec3::new(0.0, 0.01 * scale, 0.86 * scale),
        rec + Vec3::new(0.0, 0.01 * scale, 0.96 * scale),
        0.028 * scale,
        0.020 * scale,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
}

pub(crate) fn push_headlights_and_tails(m: &mut MeshData, front_x: f32, front_y: f32, front_z: f32, rear_x: f32, rear_y: f32, rear_z: f32) {
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            m,
            Vec3::new(sx * front_x, front_y, front_z),
            Vec3::new(0.18, 0.12, 0.12),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            m,
            Vec3::new(sx * front_x, front_y, front_z + 0.055),
            Vec3::new(0.12, 0.075, 0.025),
            COL_HEADLIGHT,
            MAT_GLASS,
            ROLE_FIXED,
        );
        push_box(
            m,
            Vec3::new(sx * rear_x, rear_y, rear_z),
            Vec3::new(0.14, 0.075, 0.04),
            COL_TAILLIGHT,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
}

/// Grid of angled Kontakt-5 ERA bricks placed along a surface basis.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_era_row(
    m: &mut MeshData,
    center: Vec3,
    rot: Quat,
    cols: usize,
    brick_w: f32,
    brick_h: f32,
    brick_d: f32,
    gap: f32,
) {
    let step = brick_w + gap;
    let right = rot * Vec3::X;
    for i in 0..cols {
        let ox = (i as f32 - (cols as f32 - 1.0) * 0.5) * step;
        push_rotated_box(
            m,
            center + right * ox,
            Vec3::new(brick_w, brick_h, brick_d),
            rot,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
}

// ============================================================================
// GERMANY (Bundeswehr)
// ============================================================================

fn build_leopard2() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 7 roadwheels per side + track runs (total hull width 3.75m, length 7.70m).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.44,
            0.635,
            -2.46,
            2.42,
            7,
            0.35,
            -3.12,
            0.68,
            0.33,
            3.18,
            0.74,
            0.31,
            0.08,
            true,
        );
    }

    // Lower hull belly tub.
    let tub_profile = [
        (-3.66, 0.44),
        (2.86, 0.44),
        (3.84, 0.94),
        (2.10, 1.48),
        (-3.72, 1.48),
        (-3.72, 0.96),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.12, 1.12, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Wide upper hull deck & sponsons spanning over the tracks.
    let upper_profile = [
        (-3.82, 0.96),
        (3.85, 0.94),
        (2.16, 1.49),
        (-3.76, 1.50),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.86, 1.86, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Heavy front composite side skirts + segmented rear skirts.
    for sx in [-1.0_f32, 1.0_f32] {
        // Thick forward heavy skirts protecting driver/ammo rack.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.84, 0.88, 1.86),
            Vec3::new(0.11, 0.72, 2.30),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Rear segmented side skirts.
        for i in 0..4 {
            let sz = -2.85 + i as f32 * 1.12;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.835, 0.94, sz),
                Vec3::new(0.08, 0.56, 1.06),
                COL_ARMOR,
                MAT_PAINT,
                ROLE_PRIMARY,
            );
        }
        // Lower rubber skirt flap edge.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.835, 0.62, -0.60),
            Vec3::new(0.06, 0.14, 5.55),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        // Angled front mudflap fender.
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 1.46, 0.88, 3.60),
            Vec3::new(0.76, 0.12, 0.64),
            Quat::from_rotation_x(0.42),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Rear mudflap.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.46, 0.82, -3.79),
            Vec3::new(0.72, 0.34, 0.08),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Sloped glacis spare track rack, driver hatch (-X = right), periscopes.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.18, 3.16),
        Vec3::new(1.52, 0.06, 0.42),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(-0.62, 1.49, 2.02), 0.27, 0.05, ROLE_PRIMARY);
    for px in [-0.82, -0.62, -0.42] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.54, 2.34),
            Vec3::new(0.14, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    // Raised rear engine deck with iconic twin Leopard 2 circular cooling grilles.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.54, -2.55),
        Vec3::new(2.74, 0.12, 2.22),
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.72, 1.59, -2.35),
            Vec3::new(sx * 0.72, 1.63, -2.35),
            0.52,
            0.50,
            12,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Rear louver vents.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.78, 1.58, -3.32),
            Vec3::new(0.95, 0.07, 0.42),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Rear exhaust grilles.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.76, 1.24, -3.81),
            Vec3::new(0.88, 0.36, 0.08),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Front tow shackles + headlights/taillights.
    push_headlights_and_tails(&mut hull, 1.52, 1.18, 3.68, 1.54, 1.24, -3.81);
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.62, 0.88, 3.84),
            Vec3::new(0.14, 0.16, 0.16),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Turret (`turret_pivot = [0.0, 1.50, 0.35]`).
    let mut turret = MeshData::new();

    // Main composite turret body & long rectangular rear bustle.
    let core_bot = [
        (-1.26, -2.55),
        (1.26, -2.55),
        (1.38, 0.78),
        (0.46, 1.08),
        (-0.46, 1.08),
        (-1.38, 0.78),
    ];
    let core_top = [
        (-1.22, -2.48),
        (1.22, -2.48),
        (1.28, 0.70),
        (0.44, 0.96),
        (-0.44, 0.96),
        (-1.28, 0.70),
    ];
    push_frustum_y_polygon(&mut turret, &core_bot, &core_top, 0.0, 0.78, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side turret cheek add-on armor boxes tapering slightly to bustle.
    for sx in [-1.0_f32, 1.0_f32] {
        let flank_bot = [
            (sx * 1.24, -1.65),
            (sx * 1.56, -0.45),
            (sx * 1.66, 0.56),
            (sx * 1.26, 0.76),
        ];
        let flank_top = [
            (sx * 1.20, -1.60),
            (sx * 1.48, -0.42),
            (sx * 1.56, 0.50),
            (sx * 1.20, 0.70),
        ];
        push_frustum_y_polygon(&mut turret, &flank_bot, &flank_top, 0.04, 0.72, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    }

    // Iconic Leopard 2A6 arrowhead wedge composite armor cheeks (strictly convex upper & lower beveled prows).
    for sx in [-1.0_f32, 1.0_f32] {
        // Lower wedge slope pointing forward-outward at mid-prow seam.
        let lower_bot = [
            (sx * 0.36, 1.02),
            (sx * 1.28, 0.44),
            (sx * 1.56, 0.50),
            (sx * 0.38, 1.46),
        ];
        let lower_top = [
            (sx * 0.36, 1.02),
            (sx * 1.28, 0.44),
            (sx * 1.66, 0.56),
            (sx * 0.38, 1.86),
        ];
        push_frustum_y_polygon(
            &mut turret,
            &lower_bot,
            &lower_top,
            0.05,
            0.40,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Upper wedge slope sweeping cleanly back to roof edge.
        let upper_bot = lower_top;
        let upper_top = [
            (sx * 0.36, 1.02),
            (sx * 1.24, 0.48),
            (sx * 1.48, 0.52),
            (sx * 0.38, 1.32),
        ];
        push_frustum_y_polygon(
            &mut turret,
            &upper_bot,
            &upper_top,
            0.40,
            0.76,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // Gun mantlet block recessed between arrowheads.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.38, 1.06),
        Vec3::new(0.76, 0.54, 0.56),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // EMES-15 gunner sight recessed in right (-X) front turret cheek.
    push_box(
        &mut turret,
        Vec3::new(-0.84, 0.62, 0.90),
        Vec3::new(0.46, 0.34, 0.52),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.84, 0.62, 1.15),
        Vec3::new(0.32, 0.22, 0.06),
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Roof hatches + Commander PERI R17A2 panoramic sight (-X = right-rear of gunner).
    push_hatch(&mut turret, Vec3::new(-0.62, 0.78, -0.25), 0.31, 0.06, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.62, 0.78, -0.18), 0.31, 0.06, ROLE_PRIMARY);
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.46, 0.78, 0.32),
        Vec3::new(-0.46, 1.06, 0.32),
        0.15,
        0.15,
        10,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.46, 1.14, 0.34),
        Vec3::new(0.30, 0.22, 0.32),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.46, 1.14, 0.50),
        Vec3::new(0.18, 0.14, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Loader hatch MG3 pintle on left (+X).
    push_commander_mg(&mut turret, Vec3::new(0.62, 0.84, 0.12), 0.88);

    // Rear bustle rack cage & stowage packs.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.18, -2.76),
        Vec3::new(2.26, 0.06, 0.48),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.58, -2.96),
        Vec3::new(2.26, 0.05, 0.05),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for bx in [-1.10, -0.36, 0.36, 1.10] {
        push_box(
            &mut turret,
            Vec3::new(bx, 0.38, -2.96),
            Vec3::new(0.05, 0.42, 0.05),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut turret,
        Vec3::new(0.45, 0.39, -2.74),
        Vec3::new(0.86, 0.36, 0.36),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-1.02, 0.36, -2.74),
        Vec3::new(-0.18, 0.36, -2.74),
        0.15,
        0.15,
        8,
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Twin 8-tube smoke discharger pods on turret flanks.
    push_smoke_pod(&mut turret, Vec3::new(1.56, 0.38, -0.92), 0.38, 0.42, 4, 2, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.56, 0.38, -0.92), -0.38, 0.42, 4, 2, ROLE_SECONDARY);

    // Twin antennas.
    push_antenna(&mut turret, Vec3::new(1.06, 0.78, -2.18), 1.65, -0.18);
    push_antenna(&mut turret, Vec3::new(-1.06, 0.78, -2.18), 1.48, -0.15);

    // Long 120mm Rh-120 L/55 smoothbore gun barrel (to z = +6.60).
    let by = 0.38;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.15),
        Vec3::new(0.0, by, 2.75),
        0.118,
        0.098,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Iconic bore evacuator.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.68),
        Vec3::new(0.0, by, 2.86),
        0.100,
        0.148,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.86),
        Vec3::new(0.0, by, 3.44),
        0.148,
        0.148,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.44),
        Vec3::new(0.0, by, 3.60),
        0.148,
        0.090,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Forward L/55 thermal shroud tube.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.58),
        Vec3::new(0.0, by, 6.52),
        0.088,
        0.075,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Clamp rings & gunmetal muzzle collar + MRS sensor tab.
    for cz in [2.05, 4.45, 5.55] {
        push_capped_cylinder(
            &mut turret,
            Vec3::new(0.0, by, cz - 0.04),
            Vec3::new(0.0, by, cz + 0.04),
            0.098,
            0.098,
            10,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 6.46),
        Vec3::new(0.0, by, 6.60),
        0.086,
        0.082,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, by + 0.11, 6.48),
        Vec3::new(0.04, 0.09, 0.06),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.50, 0.35],
        muzzle_offset: [0.0, by, 6.62],
    }
}

fn build_puma() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side + track runs (length 7.30m, width 3.70m).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.44,
            0.50,
            -2.25,
            2.22,
            6,
            0.34,
            2.94,
            0.70,
            0.32,
            -2.96,
            0.70,
            0.30,
            0.075,
            false,
        );
    }

    // Boxy heavily armored lower + upper IFV hull.
    let lower_profile = [
        (-3.55, 0.48),
        (2.72, 0.48),
        (3.64, 1.02),
        (3.38, 1.38),
        (1.88, 1.88),
        (-3.45, 1.88),
        (-3.64, 1.05),
    ];
    push_extruded_x_profile(&mut hull, &lower_profile, -1.16, 1.16, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.60, 1.05),
        (3.64, 1.02),
        (3.38, 1.38),
        (1.88, 1.88),
        (-3.45, 1.88),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.78, 1.78, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Modular bolt-on heavy vertical side armor plates (characteristic slab-sided look).
    for sx in [-1.0_f32, 1.0_f32] {
        for i in 0..4 {
            let pz = -2.42 + i as f32 * 1.56;
            let len = if i == 3 { 1.32 } else { 1.48 };
            push_box(
                &mut hull,
                Vec3::new(sx * 1.81, 1.24, pz),
                Vec3::new(0.11, 1.02, len),
                if i % 2 == 0 { COL_ARMOR_MID } else { COL_ARMOR },
                MAT_PAINT,
                ROLE_PRIMARY,
            );
            // Upper beveled trim rail (outward normal tilts +Y and outward along sx*X).
            push_rotated_box(
                &mut hull,
                Vec3::new(sx * 1.76, 1.80, pz),
                Vec3::new(0.14, 0.16, len),
                Quat::from_rotation_z(sx * 0.52),
                COL_ACCENT_DARK,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        // Lower rubber mud strip.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.80, 0.68, -0.10),
            Vec3::new(0.06, 0.14, 6.20),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Front engine louver grille (right -X), driver hatch & vision blocks (left +X).
    push_box(
        &mut hull,
        Vec3::new(-0.78, 1.66, 2.52),
        Vec3::new(1.18, 0.08, 1.15),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(0.86, 1.88, 1.36), 0.28, 0.05, ROLE_PRIMARY);
    for px in [0.66, 0.86, 1.06] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.92, 1.76),
            Vec3::new(0.14, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    // Rear crew roof hatches & steep assault ramp.
    push_hatch(&mut hull, Vec3::new(-0.62, 1.88, -2.55), 0.30, 0.05, ROLE_PRIMARY);
    push_hatch(&mut hull, Vec3::new(0.62, 1.88, -2.55), 0.30, 0.05, ROLE_PRIMARY);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.36, -3.56),
        Vec3::new(1.96, 1.10, 0.10),
        Quat::from_rotation_x(0.18),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.72, 0.90, -3.62),
            Vec3::new(0.12, 0.22, 0.14),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_headlights_and_tails(&mut hull, 1.44, 1.30, 3.56, 1.46, 1.42, -3.58);

    // Compact asymmetric unmanned turret (`turret_pivot = [0.0, 1.88, -0.15]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-0.92, -1.25),
        (0.92, -1.25),
        (0.98, 0.62),
        (0.55, 1.04),
        (-0.68, 1.04),
        (-0.96, 0.56),
    ];
    let t_top = [
        (-0.78, -1.08),
        (0.78, -1.08),
        (0.84, 0.48),
        (0.46, 0.86),
        (-0.56, 0.86),
        (-0.82, 0.42),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.54, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Offset armored gun cradle (-X slightly right of center).
    push_box(
        &mut turret,
        Vec3::new(-0.22, 0.30, 0.92),
        Vec3::new(0.44, 0.38, 0.68),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // 30mm MK30-2/ABM autocannon barrel + muzzle brake + coaxial MG stub.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.22, 0.30, 1.22),
        Vec3::new(-0.22, 0.30, 2.08),
        0.068,
        0.056,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.22, 0.30, 2.06),
        Vec3::new(-0.22, 0.30, 3.22),
        0.044,
        0.036,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.22, 0.30, 3.28),
        Vec3::new(0.09, 0.09, 0.16),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.02, 0.28, 1.22),
        Vec3::new(-0.02, 0.28, 1.72),
        0.020,
        0.015,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Left-side (+X) MELLS twin ATGM armored launcher pod angled slightly up.
    let pod_rot = Quat::from_rotation_x(-0.14);
    push_rotated_box(
        &mut turret,
        Vec3::new(0.92, 0.32, 0.04),
        Vec3::new(0.46, 0.34, 1.22),
        pod_rot,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.68, 0.26, 0.02),
        Vec3::new(0.22, 0.14, 0.24),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for ox in [-0.11, 0.11] {
        let cap_p = Vec3::new(0.92 + ox, 0.40, 0.64);
        push_capped_cylinder(
            &mut turret,
            cap_p - Vec3::Z * 0.04,
            cap_p + Vec3::Z * 0.03,
            0.085,
            0.085,
            8,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Raised panoramic optics head on armored mast.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.32, 0.54, -0.34),
        Vec3::new(0.32, 0.80, -0.34),
        0.14,
        0.13,
        10,
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.32, 0.94, -0.34),
        Vec3::new(0.36, 0.28, 0.38),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.32, 0.94, -0.14),
        Vec3::new(0.24, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Side smoke pods & twin antennas.
    push_smoke_pod(&mut turret, Vec3::new(0.90, 0.28, -0.84), 0.32, 0.38, 3, 2, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-0.90, 0.28, -0.84), -0.32, 0.38, 3, 2, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(-0.68, 0.54, -0.96), 1.45, -0.14);
    push_antenna(&mut turret, Vec3::new(0.68, 0.54, -0.96), 1.28, -0.12);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.88, -0.15],
        muzzle_offset: [-0.22, 0.30, 3.38],
    }
}

fn build_fennek() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 4 chunky treaded 4x4 tires grounded cleanly at y = 0.0 (width 2.55m, length 5.60m).
    for sx in [-1.0_f32, 1.0_f32] {
        for wz in [1.72_f32, -1.68_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.095, 0.54, wz),
                0.54,
                0.36,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
    }

    // Sleek low angular scout body split into two strictly convex profiles (lower deck + cab).
    let lower_body = [
        (-2.76, 0.56),
        (-2.25, 0.44),
        (2.12, 0.44),
        (2.80, 0.88),
        (1.36, 1.24),
        (-2.62, 1.24),
        (-2.80, 1.02),
    ];
    push_extruded_x_profile(&mut hull, &lower_body, -0.86, 0.86, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    let upper_cab = [
        (-2.62, 1.22),
        (1.36, 1.22),
        (0.62, 1.68),
        (-0.82, 1.68),
        (-2.55, 1.48),
    ];
    push_extruded_x_profile(&mut hull, &upper_cab, -0.85, 0.85, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Flared chamfered waist/sponsons over wheel arches.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.04, 1.06, 0.02),
            Vec3::new(0.42, 0.44, 2.26),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Front & rear sloped wheel-arch fenders.
        for wz in [1.72_f32, -1.68_f32] {
            push_box(
                &mut hull,
                Vec3::new(sx * 1.08, 1.18, wz),
                Vec3::new(0.40, 0.12, 0.72),
                COL_ARMOR_DARK,
                MAT_PAINT,
                ROLE_PRIMARY,
            );
            push_rotated_box(
                &mut hull,
                Vec3::new(sx * 1.08, 1.03, wz + 0.52),
                Vec3::new(0.40, 0.10, 0.44),
                Quat::from_rotation_x(0.66),
                COL_ARMOR_DARK,
                MAT_PAINT,
                ROLE_PRIMARY,
            );
            push_rotated_box(
                &mut hull,
                Vec3::new(sx * 1.08, 1.03, wz - 0.52),
                Vec3::new(0.40, 0.10, 0.44),
                Quat::from_rotation_x(-0.66),
                COL_ARMOR_DARK,
                MAT_PAINT,
                ROLE_PRIMARY,
            );
        }
        // Engine intake louver & exhaust pipe on rear flank.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.96, 1.38, -1.55),
            Vec3::new(0.18, 0.22, 1.10),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.96, 1.02, -2.52),
            Vec3::new(sx * 0.96, 1.02, -2.80),
            0.05,
            0.05,
            8,
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Side cab windows.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.87, 1.46, 0.26),
            Vec3::new(0.05, 0.24, 0.58),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    // Strongly sloped armored 3-pane windshield with A-pillar dividers.
    let ws_rot = Quat::from_rotation_x(-1.034);
    let ws_center = Vec3::new(0.0, 1.47, 1.01);
    push_rotated_box(
        &mut hull,
        ws_center,
        Vec3::new(1.52, 0.72, 0.06),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    for px in [-0.74, -0.26, 0.26, 0.74] {
        push_rotated_box(
            &mut hull,
            ws_center + Vec3::new(px, 0.0, 0.02),
            Vec3::new(0.08, 0.76, 0.09),
            ws_rot,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // Front bumper bar & headlights/taillights.
    push_box(
        &mut hull,
        Vec3::new(0.0, 0.82, 2.79),
        Vec3::new(1.64, 0.14, 0.10),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 0.66, 0.94, 2.72, 0.68, 1.12, -2.76);
    push_antenna(&mut hull, Vec3::new(0.68, 1.50, -2.42), 1.85, -0.22);

    // Compact 40mm GMG turret + elevated signature BAA optics mast (`turret_pivot = [0.0, 1.68, -0.30]`).
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::ZERO,
        Vec3::Y * 0.14,
        0.46,
        0.44,
        10,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.30, 0.04),
        Vec3::new(0.56, 0.32, 0.74),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    // Front protective shield & ammo drum.
    push_rotated_box(
        &mut turret,
        Vec3::new(0.0, 0.34, 0.44),
        Vec3::new(0.54, 0.32, 0.08),
        Quat::from_rotation_x(-0.28),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.38, 0.28, 0.08),
        Vec3::new(0.22, 0.24, 0.32),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    // 40mm GMG stub barrel.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.34, 0.36),
        Vec3::new(0.0, 0.34, 1.35),
        0.044,
        0.038,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.34, 1.24),
        Vec3::new(0.0, 0.34, 1.38),
        0.052,
        0.046,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Signature elevated BAA observation & laser-designator optics mast.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.26, 0.10, -0.44),
        Vec3::new(0.26, 1.18, -0.44),
        0.068,
        0.058,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.26, 1.28, -0.44),
        Vec3::new(0.56, 0.24, 0.30),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    for ox in [-0.15, 0.15] {
        push_box(
            &mut turret,
            Vec3::new(0.26 + ox, 1.28, -0.28),
            Vec3::new(0.18, 0.14, 0.04),
            COL_OPTIC_LENS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    push_smoke_pod(&mut turret, Vec3::new(-0.46, 0.20, -0.32), -0.40, 0.38, 3, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(0.46, 0.20, -0.32), 0.40, 0.38, 3, 1, ROLE_SECONDARY);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.68, -0.30],
        muzzle_offset: [0.0, 0.34, 1.38],
    }
}

fn build_pzh2000() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 7 roadwheels per side + track runs (length 7.90m, width 3.58m).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.44,
            0.55,
            -2.48,
            2.48,
            7,
            0.34,
            3.24,
            0.72,
            0.32,
            -3.22,
            0.70,
            0.30,
            0.08,
            false,
        );
    }

    // Long SPG chassis with forward cab/engine deck.
    let tub_profile = [
        (-3.84, 0.46),
        (3.04, 0.46),
        (3.94, 0.96),
        (3.25, 1.54),
        (0.55, 1.62),
        (-3.88, 1.62),
        (-3.92, 1.04),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.14, 1.14, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.90, 1.02),
        (3.95, 0.98),
        (3.28, 1.56),
        (0.55, 1.62),
        (-3.88, 1.62),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.76, 1.76, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.77, 0.98, 0.0),
            Vec3::new(0.08, 0.62, 7.12),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.77, 0.66, 0.0),
            Vec3::new(0.06, 0.14, 7.12),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Front-left (+X) engine louvers & front-right (-X) driver cab hatch/periscopes.
    push_box(
        &mut hull,
        Vec3::new(0.76, 1.60, 2.38),
        Vec3::new(1.26, 0.08, 1.48),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(-0.78, 1.62, 2.18), 0.28, 0.05, ROLE_PRIMARY);
    for px in [-0.96, -0.78, -0.60] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.66, 2.52),
            Vec3::new(0.14, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    // Iconic folded A-frame barrel travel lock on front hull deck.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.42, 1.60, 3.05),
            Vec3::new(sx * 0.16, 2.02, 2.86),
            0.048,
            0.044,
            6,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 2.02, 2.86),
        Vec3::new(0.42, 0.12, 0.16),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Rear crew access hatch & headlights/taillights.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.24, -3.90),
        Vec3::new(1.48, 0.66, 0.08),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_headlights_and_tails(&mut hull, 1.44, 1.22, 3.74, 1.48, 1.24, -3.90);

    // Massive angular rear SPG turret (`turret_pivot = [0.0, 1.62, -1.35]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.66, -2.42),
        (1.66, -2.42),
        (1.70, 0.92),
        (1.22, 2.08),
        (-1.22, 2.08),
        (-1.70, 0.92),
    ];
    let t_top = [
        (-1.42, -2.28),
        (1.42, -2.28),
        (1.46, 0.78),
        (0.98, 1.72),
        (-0.98, 1.72),
        (-1.46, 0.78),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 1.38, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side bustle stowage racks.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut turret,
            Vec3::new(sx * 1.62, 0.56, -0.78),
            Vec3::new(0.18, 0.54, 2.25),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Dual roof hatches, commander MG & periscope sights.
    push_hatch(&mut turret, Vec3::new(-0.68, 1.38, 0.25), 0.34, 0.06, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.68, 1.38, 0.25), 0.34, 0.06, ROLE_PRIMARY);
    push_commander_mg(&mut turret, Vec3::new(0.68, 1.44, 0.62), 0.92);
    push_box(
        &mut turret,
        Vec3::new(-0.46, 1.54, 1.24),
        Vec3::new(0.30, 0.30, 0.34),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.46, 1.54, 1.41),
        Vec3::new(0.18, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Rear turret bustle basket & smoke pods.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.86, -2.56),
        Vec3::new(2.54, 0.42, 0.38),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_smoke_pod(&mut turret, Vec3::new(1.38, 0.54, 1.68), 0.28, 0.36, 4, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.38, 0.54, 1.68), -0.28, 0.36, 4, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(-1.18, 1.38, -2.02), 1.72, -0.20);
    push_antenna(&mut turret, Vec3::new(1.18, 1.38, -2.02), 1.62, -0.18);

    // Heavy elevated 155mm L/52 gun barrel (elevated 14° upward).
    let elev = 14.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let rot_g = Quat::from_rotation_x(-elev);
    let breech_base = Vec3::new(0.0, 0.68, 1.66);

    // Armored mantlet shield box.
    push_rotated_box(
        &mut turret,
        breech_base + dir * 0.22,
        Vec3::new(0.92, 0.72, 0.64),
        rot_g,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Thick recuperator jacket.
    push_capped_cylinder(
        &mut turret,
        breech_base + dir * 0.42,
        breech_base + dir * 1.92,
        0.165,
        0.135,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Mid-barrel bore evacuator.
    push_capped_cylinder(
        &mut turret,
        breech_base + dir * 2.55,
        breech_base + dir * 3.65,
        0.185,
        0.185,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Long L/52 tube.
    push_capped_cylinder(
        &mut turret,
        breech_base + dir * 1.88,
        breech_base + dir * 6.50,
        0.118,
        0.104,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Chunky slotted twin-chamber muzzle brake.
    let mb_center = breech_base + dir * 6.72;
    push_rotated_box(
        &mut turret,
        mb_center,
        Vec3::new(0.38, 0.28, 0.56),
        rot_g,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for slot_off in [-0.10_f32, 0.12_f32] {
        push_rotated_box(
            &mut turret,
            breech_base + dir * (6.72 + slot_off),
            Vec3::new(0.41, 0.14, 0.12),
            rot_g,
            COL_RUBBER_DARK,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    let tip = breech_base + dir * 7.02;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.62, -1.35],
        muzzle_offset: tip.to_array(),
    }
}

fn build_infantry_deu() -> UnitMeshPair {
    let mut m = MeshData::new();

    // Boots grounded cleanly at y = 0.0 (left foot forward +Z, right foot slightly back).
    let l_foot = Vec3::new(0.14, 0.0, 0.09);
    let r_foot = Vec3::new(-0.14, 0.0, -0.10);
    push_box(&mut m, l_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.11, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    push_box(&mut m, r_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.11, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    // Legs & armored knee pads.
    let l_knee = Vec3::new(0.14, 0.49, 0.07);
    let r_knee = Vec3::new(-0.14, 0.48, -0.02);
    let l_hip = Vec3::new(0.12, 0.90, 0.0);
    let r_hip = Vec3::new(-0.12, 0.90, 0.0);
    push_capped_cylinder(&mut m, l_foot + Vec3::Y * 0.09, l_knee, 0.072, 0.082, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, l_knee, l_hip, 0.086, 0.098, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_foot + Vec3::Y * 0.09, r_knee, 0.072, 0.082, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_knee, r_hip, 0.086, 0.098, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut m, l_knee + Vec3::new(0.0, 0.0, 0.082), Vec3::new(0.095, 0.11, 0.045), COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);
    push_box(&mut m, r_knee + Vec3::new(0.0, 0.0, 0.082), Vec3::new(0.095, 0.11, 0.045), COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);

    // Pelvis, belt & thigh pouch.
    push_box(&mut m, Vec3::new(0.0, 0.94, 0.0), Vec3::new(0.36, 0.18, 0.24), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut m, Vec3::new(0.0, 0.96, 0.0), Vec3::new(0.39, 0.07, 0.27), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut m, Vec3::new(0.20, 0.74, 0.02), Vec3::new(0.07, 0.14, 0.12), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);

    // Armored IdZ torso / plate carrier vest & chest mag pouches.
    push_box(&mut m, Vec3::new(0.0, 1.24, 0.0), Vec3::new(0.42, 0.46, 0.26), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut m, Vec3::new(0.0, 1.24, 0.02), Vec3::new(0.39, 0.40, 0.30), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for px in [-0.11, 0.0, 0.11] {
        push_box(&mut m, Vec3::new(px, 1.15, 0.18), Vec3::new(0.085, 0.14, 0.065), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }

    // Tactical daypack + radio whip antenna.
    push_box(&mut m, Vec3::new(0.0, 1.24, -0.22), Vec3::new(0.32, 0.38, 0.18), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_antenna(&mut m, Vec3::new(0.13, 1.40, -0.23), 0.42, -0.05);

    // Neck, head (skin), Kevlar helmet + NVG mount shroud.
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.46, 0.0), Vec3::new(0.0, 1.56, 0.01), 0.062, 0.058, 8, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.55, 0.02), Vec3::new(0.0, 1.71, 0.02), 0.098, 0.092, 10, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    // Helmet dome layered cleanly.
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.63, 0.00), Vec3::new(0.0, 1.75, 0.00), 0.145, 0.138, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.75, 0.00), Vec3::new(0.0, 1.82, 0.00), 0.136, 0.075, 10, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.68, 0.00), Vec3::new(0.0, 1.71, 0.00), 0.146, 0.146, 12, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut m, Vec3::new(0.0, 1.72, 0.142), Vec3::new(0.065, 0.065, 0.038), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    // Arms in low-ready aiming stance gripping G36 rifle (-X right-hand shoulder).
    let l_shoulder = Vec3::new(0.24, 1.39, 0.0);
    let r_shoulder = Vec3::new(-0.24, 1.39, 0.0);
    let l_elbow = Vec3::new(0.18, 1.21, 0.24);
    let r_elbow = Vec3::new(-0.24, 1.18, 0.10);
    let l_hand = Vec3::new(-0.04, 1.28, 0.44);
    let r_hand = Vec3::new(-0.10, 1.24, 0.24);
    push_capped_cylinder(&mut m, l_shoulder, l_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, l_elbow, l_hand, 0.055, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_shoulder, r_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_elbow, r_hand, 0.055, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut m, l_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);
    push_box(&mut m, r_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);

    // G36 assault rifle aimed along +Z (iconic tall carry-handle optic rail!).
    let gx = -0.08;
    let gy = 1.30;
    push_box(&mut m, Vec3::new(gx, gy, 0.30), Vec3::new(0.052, 0.095, 0.56), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    // Tall G36 carry handle + optic.
    push_box(&mut m, Vec3::new(gx, gy + 0.085, 0.29), Vec3::new(0.036, 0.035, 0.36), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut m, Vec3::new(gx, gy + 0.06, 0.14), Vec3::new(0.032, 0.045, 0.04), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut m, Vec3::new(gx, gy + 0.06, 0.43), Vec3::new(0.032, 0.045, 0.04), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    // Skeleton buttstock.
    push_box(&mut m, Vec3::new(gx, gy - 0.01, 0.02), Vec3::new(0.036, 0.085, 0.20), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    // Curved magazine.
    push_rotated_box(
        &mut m,
        Vec3::new(gx, gy - 0.10, 0.36),
        Vec3::new(0.032, 0.16, 0.068),
        Quat::from_rotation_x(-0.22),
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    // Barrel + flash hider.
    push_capped_cylinder(&mut m, Vec3::new(gx, gy + 0.01, 0.56), Vec3::new(gx, gy + 0.01, 0.86), 0.014, 0.012, 6, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);

    UnitMeshPair {
        hull: m,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [gx, gy + 0.01, 0.88],
    }
}

fn build_gepard() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Leopard-1-based tracked hull (~7.68m long, ~3.40m wide).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.32,
            0.55,
            -2.42,
            2.38,
            7,
            0.33,
            -3.08,
            0.66,
            0.31,
            3.10,
            0.72,
            0.29,
            0.08,
            true,
        );
    }

    // Lower hull tub.
    let tub_profile = [
        (-3.68, 0.44),
        (2.86, 0.44),
        (3.84, 0.90),
        (2.12, 1.46),
        (-3.72, 1.46),
        (-3.74, 0.96),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Upper Leopard-1 deck & sponsons.
    let upper_profile = [
        (-3.78, 0.96),
        (3.84, 0.90),
        (2.16, 1.48),
        (-3.74, 1.48),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.66, 1.66, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts + rubber bottom edge + mudflaps.
    for sx in [-1.0_f32, 1.0_f32] {
        for i in 0..5 {
            let sz = -2.72 + i as f32 * 1.32;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.67, 0.94, sz),
                Vec3::new(0.075, 0.56, 1.24),
                if i % 2 == 0 { COL_ARMOR_MID } else { COL_ARMOR },
                MAT_PAINT,
                ROLE_PRIMARY,
            );
        }
        push_box(
            &mut hull,
            Vec3::new(sx * 1.67, 0.62, -0.08),
            Vec3::new(0.055, 0.14, 6.50),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 1.34, 0.88, 3.58),
            Vec3::new(0.68, 0.11, 0.58),
            Quat::from_rotation_x(0.42),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.34, 0.80, -3.76),
            Vec3::new(0.66, 0.30, 0.08),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Driver hatch (-X), front-left APU louver vent (+X), spare track rack on glacis.
    push_hatch(&mut hull, Vec3::new(-0.62, 1.48, 2.02), 0.25, 0.05, ROLE_PRIMARY);
    for px in [-0.80, -0.62, -0.44] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.53, 2.34),
            Vec3::new(0.13, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.86, 1.48, 2.15),
        Vec3::new(0.86, 0.09, 0.96),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.15, 3.16),
        Vec3::new(1.38, 0.06, 0.40),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Raised rear engine deck with twin cooling fans & side exhausts.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.53, -2.55),
        Vec3::new(2.44, 0.11, 2.12),
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.64, 1.58, -2.36),
            Vec3::new(sx * 0.64, 1.62, -2.36),
            0.46,
            0.44,
            12,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.46, 1.24, -2.75),
            Vec3::new(0.14, 0.28, 1.18),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_headlights_and_tails(&mut hull, 1.38, 1.16, 3.66, 1.40, 1.22, -3.77);

    // Turret (`turret_pivot = [0.0, 1.48, 0.25]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.22, -1.78),
        (1.22, -1.78),
        (1.26, 0.72),
        (0.76, 1.14),
        (-0.76, 1.14),
        (-1.26, 0.72),
    ];
    let t_top = [
        (-1.12, -1.66),
        (1.12, -1.66),
        (1.16, 0.62),
        (0.68, 1.02),
        (-0.68, 1.02),
        (-1.16, 0.62),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 1.06, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Rear bustle electronics box & roof hatches/optics.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.64, -1.94),
        Vec3::new(2.02, 0.66, 0.44),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_hatch(&mut turret, Vec3::new(-0.56, 1.06, -0.05), 0.28, 0.06, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.56, 1.06, -0.05), 0.28, 0.06, ROLE_PRIMARY);
    for sx in [-0.42_f32, 0.42_f32] {
        push_box(
            &mut turret,
            Vec3::new(sx, 1.18, 0.56),
            Vec3::new(0.28, 0.24, 0.30),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut turret,
            Vec3::new(sx, 1.18, 0.72),
            Vec3::new(0.18, 0.14, 0.04),
            COL_OPTIC_LENS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_smoke_pod(&mut turret, Vec3::new(1.22, 0.30, -1.25), 0.35, 0.40, 4, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.22, 0.30, -1.25), -0.35, 0.40, 4, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(-0.92, 1.06, -1.52), 1.55, -0.15);
    push_antenna(&mut turret, Vec3::new(0.92, 1.06, -1.52), 1.42, -0.14);

    // Paired side-mounted 35mm Oerlikon KDA autocannons elevated 18°.
    let elev = 18.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let rot_g = Quat::from_rotation_x(-elev);
    let mut last_tip = Vec3::new(0.0, 0.52, 3.0);
    for sx in [-1.0_f32, 1.0_f32] {
        let mount = Vec3::new(sx * 1.44, 0.48, 0.10);
        // Trunnion axle & side armored ammo housing.
        push_capped_cylinder(
            &mut turret,
            Vec3::new(sx * 1.16, 0.48, 0.10),
            Vec3::new(sx * 1.62, 0.48, 0.10),
            0.22,
            0.20,
            10,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_rotated_box(
            &mut turret,
            mount + dir * 0.18,
            Vec3::new(0.36, 0.42, 1.04),
            rot_g,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Recoil sleeve + long tapered 35mm barrel.
        push_capped_cylinder(
            &mut turret,
            mount + dir * 0.55,
            mount + dir * 1.25,
            0.095,
            0.072,
            10,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut turret,
            mount + dir * 1.20,
            mount + dir * 3.36,
            0.060,
            0.044,
            10,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Flared perforated muzzle velocity chronograph & flash hider.
        push_capped_cylinder(
            &mut turret,
            mount + dir * 3.05,
            mount + dir * 3.24,
            0.078,
            0.078,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut turret,
            mount + dir * 3.34,
            mount + dir * 3.58,
            0.064,
            0.056,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        last_tip = Vec3::new(0.0, (mount + dir * 3.60).y, (mount + dir * 3.60).z);
    }

    // Front circular tracking radar dome on hinged yoke arm.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.52, 1.18),
        Vec3::new(0.56, 0.28, 0.34),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    let track_fwd = Vec3::new(0.0, 0.16, 0.987).normalize();
    push_radar_dish(
        &mut turret,
        Vec3::new(0.0, 0.54, 1.50),
        track_fwd,
        0.56,
        0.22,
        16,
        ROLE_SECONDARY,
    );

    // Tall rear folding search radar pedestal + wide parabolic horizontal dish.
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.14, -1.26),
        Vec3::new(0.56, 0.20, 0.56),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-0.14_f32, 0.14_f32] {
        push_capped_cylinder(
            &mut turret,
            Vec3::new(sx, 1.22, -1.32),
            Vec3::new(sx, 2.26, -1.22),
            0.075,
            0.065,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut turret,
        Vec3::new(0.0, 2.28, -1.22),
        Vec3::new(0.46, 0.26, 0.34),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    // Wide slightly curved parabolic search radar bar (center + angled wing panels).
    let dish_y = 2.48;
    let dish_z = -1.04;
    push_box(
        &mut turret,
        Vec3::new(0.0, dish_y, dish_z),
        Vec3::new(1.06, 0.52, 0.10),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, dish_y, dish_z + 0.055),
        Vec3::new(0.96, 0.40, 0.03),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        let wing_rot = Quat::from_rotation_y(-sx * 0.28);
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 0.80, dish_y, dish_z + 0.08),
            Vec3::new(0.62, 0.48, 0.09),
            wing_rot,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 0.80, dish_y, dish_z + 0.13),
            Vec3::new(0.54, 0.36, 0.03),
            wing_rot,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // Search radar feed horn arm.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, dish_y - 0.12, dish_z + 0.06),
        Vec3::new(0.0, dish_y + 0.06, dish_z + 0.42),
        0.032,
        0.025,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, dish_y + 0.07, dish_z + 0.42),
        Vec3::new(0.18, 0.12, 0.10),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.48, 0.25],
        muzzle_offset: last_tip.to_array(),
    }
}

fn build_wiesel_tow() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Compact nimble German tracked carrier (~3.55m x 1.85m).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 0.72,
            0.28,
            -1.12,
            1.04,
            3,
            0.22,
            -1.42,
            0.38,
            0.20,
            1.44,
            0.48,
            0.20,
            0.055,
            false,
        );
    }

    // Lower hull belly tub.
    let tub_profile = [
        (-1.72, 0.30),
        (1.30, 0.30),
        (1.78, 0.68),
        (1.12, 1.24),
        (-1.74, 1.24),
        (-1.76, 0.66),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -0.56, 0.56, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Upper boxy armored hull body spanning tracks.
    let upper_profile = [
        (-1.76, 0.66),
        (1.78, 0.68),
        (1.48, 0.98),
        (0.98, 1.28),
        (-1.74, 1.28),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -0.92, 0.92, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side fender armor strips & mudflaps.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.92, 0.68, 0.0),
            Vec3::new(0.06, 0.24, 3.30),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.72, 0.52, -1.75),
            Vec3::new(0.38, 0.22, 0.06),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Driver cupola hatch (-X), front armored vision blocks, left (+X) engine louvers & exhaust.
    push_hatch(&mut hull, Vec3::new(-0.34, 1.28, 0.52), 0.23, 0.05, ROLE_PRIMARY);
    for px in [-0.50, -0.34, -0.18] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.32, 0.86),
            Vec3::new(0.11, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.42, 1.14, 1.24),
        Vec3::new(0.72, 0.08, 0.68),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.95, 0.92, 0.96),
        Vec3::new(0.95, 0.92, -0.45),
        0.052,
        0.052,
        8,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Spare TOW reload missile tubes strapped along rear flanks.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.98, 1.06, -1.58),
            Vec3::new(sx * 0.98, 1.06, -0.42),
            0.095,
            0.095,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_headlights_and_tails(&mut hull, 0.68, 0.88, 1.66, 0.70, 0.96, -1.75);
    push_antenna(&mut hull, Vec3::new(0.72, 1.28, -1.48), 1.35, -0.15);

    // Turret (`turret_pivot = [0.0, 1.28, -0.32]`) = elevated TOW ATGM tripod launch tube + thermal sight.
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::ZERO,
        Vec3::Y * 0.14,
        0.42,
        0.39,
        10,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Tripod / pedestal cradle rising sharply above crew bay.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.12, 0.0),
        Vec3::new(0.0, 0.66, 0.04),
        0.085,
        0.072,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for (sx, sz) in [(-0.26, -0.22), (0.26, -0.22), (0.0, 0.28)] {
        push_capped_cylinder(
            &mut turret,
            Vec3::new(sx, 0.10, sz),
            Vec3::new(0.0, 0.56, 0.04),
            0.032,
            0.028,
            6,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // Traversing yoke + subtle armored shield plate.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.66, 0.04),
        Vec3::new(0.44, 0.12, 0.26),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.22, 0.56, 0.26),
        Vec3::new(0.32, 0.36, 0.06),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Prominent TOW ATGM launch tube (elevated 3°).
    let elev = 3.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let tube_center = Vec3::new(0.0, 0.78, 0.06);
    push_capped_cylinder(
        &mut turret,
        tube_center - dir * 0.42,
        tube_center + dir * 1.02,
        0.105,
        0.105,
        12,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    // Flared rear exhaust cone & front launch ring collar.
    push_capped_cylinder(
        &mut turret,
        tube_center - dir * 0.56,
        tube_center - dir * 0.40,
        0.132,
        0.108,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        tube_center + dir * 0.94,
        tube_center + dir * 1.06,
        0.122,
        0.118,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // AN/TAS-4 thermal sight & optical tracker box beside tube (+X).
    push_box(
        &mut turret,
        Vec3::new(0.28, 0.78, 0.14),
        Vec3::new(0.28, 0.26, 0.36),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.28, 0.78, 0.33),
        Vec3::new(0.18, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    let tip = tube_center + dir * 1.08;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.28, -0.32],
        muzzle_offset: tip.to_array(),
    }
}

fn build_man_kat1() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 large rugged off-road tires grounded cleanly at y = 0.0 (length ~8.0m, width ~2.50m).
    let wheel_r = 0.62;
    let wheel_z = [2.42_f32, -1.24, -2.62];
    for &az in &wheel_z {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.04, wheel_r, az),
                wheel_r,
                0.42,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        // Solid axle housing + differential pumpkin.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-0.96, wheel_r, az),
            Vec3::new(0.96, wheel_r, az),
            0.085,
            0.085,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(0.0, wheel_r, az),
            Vec3::new(0.28, 0.28, 0.26),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        for sx in [-1.0_f32, 1.0_f32] {
            push_box(
                &mut hull,
                Vec3::new(sx * 0.56, 0.88, az),
                Vec3::new(0.14, 0.44, 0.24),
                COL_GUNMETAL_LIGHT,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }

    // Heavy twin ladder chassis rails & crossmembers.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.52, 1.15, -0.02),
            Vec3::new(0.16, 0.26, 7.82),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // Fuel tank + battery locker + spare wheel mount between axles.
    push_box(
        &mut hull,
        Vec3::new(0.96, 0.96, 0.46),
        Vec3::new(0.46, 0.46, 1.16),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut hull,
        Vec3::new(-0.96, 0.96, 0.46),
        Vec3::new(0.46, 0.44, 1.04),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.72, 0.92),
        Vec3::new(0.0, 1.72, 1.32),
        0.58,
        0.58,
        12,
        COL_RUBBER,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    // Vertical exhaust stack behind cab (-X).
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.14, 1.24, 1.24),
        Vec3::new(-1.14, 3.06, 1.24),
        0.068,
        0.062,
        8,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Iconic angular MAN KAT1 flat-nose cab (z = 1.40..3.94).
    let cab_profile = [
        (1.40, 1.26),
        (3.60, 1.26),
        (3.94, 1.36),
        (3.92, 1.98),
        (3.66, 2.74),
        (3.18, 2.94),
        (1.40, 2.94),
    ];
    push_extruded_x_profile(&mut hull, &cab_profile, -1.24, 1.24, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Heavy lower bumper & slanted KAT1 nose chin.
    push_box(
        &mut hull,
        Vec3::new(0.0, 0.98, 3.84),
        Vec3::new(2.48, 0.34, 0.28),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Split front armored grille louvers & slats.
    for sx in [-0.54_f32, 0.54_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.62, 3.94),
            Vec3::new(0.84, 0.44, 0.06),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // Tall 2-pane armored windshield + center pillar & side cab windows.
    let ws_rot = Quat::from_rotation_x(-0.33);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.34, 3.82),
        Vec3::new(2.14, 0.58, 0.06),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    for px in [-1.08, 0.0, 1.08] {
        push_rotated_box(
            &mut hull,
            Vec3::new(px, 2.34, 3.84),
            Vec3::new(0.09, 0.64, 0.09),
            ws_rot,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.25, 2.34, 2.74),
            Vec3::new(0.04, 0.52, 0.92),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
        // Side wing mirrors on arms.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.38, 2.36, 3.34),
            Vec3::new(0.24, 0.04, 0.04),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.48, 2.26, 3.34),
            Vec3::new(0.06, 0.34, 0.16),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Wheel-arch mudguard fenders.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.12, 1.32, 2.42),
            Vec3::new(0.32, 0.08, 1.48),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.12, 1.26, -1.93),
            Vec3::new(0.32, 0.08, 2.98),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    // Roof hatch ring.
    push_hatch(&mut hull, Vec3::new(-0.46, 2.94, 2.40), 0.34, 0.07, ROLE_SECONDARY);

    // Long flatbed cargo deck + drop sides (z = -3.98..0.88).
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.38, -1.55),
        Vec3::new(2.50, 0.22, 4.86),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.22, 1.78, -1.55),
            Vec3::new(0.08, 0.58, 4.84),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        for i in 0..6 {
            let rz = -3.72 + i as f32 * 0.87;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.27, 1.78, rz),
                Vec3::new(0.04, 0.56, 0.08),
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.78, -3.96),
        Vec3::new(2.44, 0.58, 0.08),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Arched olive canvas cargo tarpaulin cover (`ROLE_SECONDARY`!).
    let tarp_xy = [
        (-1.24, 2.04),
        (1.24, 2.04),
        (1.22, 2.86),
        (0.92, 3.16),
        (0.36, 3.26),
        (-0.36, 3.26),
        (-0.92, 3.16),
        (-1.22, 2.86),
    ];
    push_extruded_z_profile(&mut hull, &tarp_xy, -3.96, 0.86, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    // Subtle raised bow-hoop ribs across canvas tarp.
    for i in 0..5 {
        let hz = -3.65 + i as f32 * 1.06;
        push_extruded_z_profile(&mut hull, &tarp_xy, hz - 0.04, hz + 0.04, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }
    // Rear dark canvas seam & rolled flap strap.
    push_box(
        &mut hull,
        Vec3::new(0.0, 2.62, -3.98),
        Vec3::new(1.88, 1.08, 0.04),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_headlights_and_tails(&mut hull, 0.94, 1.00, 3.92, 1.02, 1.18, -3.96);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.50, 3.96],
    }
}

fn build_tiger_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 3-point wheeled landing gear strictly grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx * 1.06, 0.34, 1.82),
            0.34,
            0.22,
            12,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.02, 0.34, 1.82),
            Vec3::new(sx * 0.62, 1.32, 1.48),
            0.075,
            0.088,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_wheel(
        &mut hull,
        Vec3::new(0.0, 0.22, -6.82),
        0.22,
        0.16,
        10,
        false,
        COL_GUNMETAL_LIGHT,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.22, -6.82),
        Vec3::new(0.0, 1.92, -6.68),
        0.048,
        0.062,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Sleek narrow tandem-seat fuselage (~14.0m overall nose to tail fin).
    let fuse_profile = [
        (-1.85, 1.42),
        (1.65, 1.18),
        (4.15, 1.24),
        (5.65, 1.48),
        (5.92, 1.66),
        (4.85, 1.96),
        (3.15, 2.28),
        (1.65, 2.74),
        (-1.35, 2.74),
        (-1.95, 2.38),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.68, 0.68, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Nose EO/FLIR ball turret & pitot probe.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.38, 5.20),
        Vec3::new(0.0, 1.38, 5.66),
        0.24,
        0.20,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.38, 5.66),
        Vec3::new(0.22, 0.16, 0.06),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.62, 5.88),
        Vec3::new(0.0, 1.64, 6.45),
        0.022,
        0.010,
        6,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Tandem stepped dark glass canopy (`MAT_GLASS`).
    let canopy_profile = [
        (1.30, 2.22),
        (4.40, 1.92),
        (3.60, 2.52),
        (2.35, 2.86),
        (1.45, 2.78),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.58, 0.58, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    // Canopy divider frame bow & wire-strike cutters.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.50, 2.95),
        Vec3::new(1.20, 0.08, 0.10),
        Quat::from_rotation_x(-0.32),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 2.96, 2.52),
        Vec3::new(0.04, 0.24, 0.14),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Twin engine nacelles + side intakes + rear upturned IR-suppressing exhausts.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.62, 2.48, -1.65),
            Vec3::new(sx * 0.62, 2.48, 1.38),
            0.34,
            0.30,
            10,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.62, 2.48, 1.34),
            Vec3::new(sx * 0.62, 2.48, 1.44),
            0.24,
            0.24,
            10,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.72, 2.52, -1.78),
            Vec3::new(0.28, 0.30, 0.68),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Sponson cheek fairings.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.76, 1.48, 0.85),
            Vec3::new(0.28, 0.42, 2.35),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Stub weapon wings with anhedral droop & PARS 3 ATGM pods.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.64, 1.82, 1.15),
            Vec3::new(sx * 0.64, 1.82, -0.15),
            Vec3::new(sx * 2.42, 1.62, 0.78),
            Vec3::new(sx * 2.42, 1.62, -0.10),
            0.18,
            0.12,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Inner PARS 3 LR 4-tube ATGM pod rack.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.48, 1.56, 0.42),
            Vec3::new(0.10, 0.24, 0.62),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.48, 1.32, 0.44),
            Vec3::new(0.42, 0.36, 1.56),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        for (ox, oy) in [(-0.10, -0.08), (0.10, -0.08), (-0.10, 0.08), (0.10, 0.08)] {
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * 1.48 + ox, 1.32 + oy, 1.18),
                Vec3::new(sx * 1.48 + ox, 1.32 + oy, 1.28),
                0.072,
                0.068,
                8,
                COL_RUBBER_DARK,
                MAT_RUBBER,
                ROLE_FIXED,
            );
        }
        // Outer twin AA/rocket pod.
        push_box(
            &mut hull,
            Vec3::new(sx * 2.18, 1.48, 0.34),
            Vec3::new(0.08, 0.22, 0.48),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 2.18, 1.30, -0.42),
            Vec3::new(sx * 2.18, 1.30, 1.14),
            0.135,
            0.135,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Slender tail boom tapering aft.
    let boom_bot = [
        (-0.34, -1.78),
        (0.34, -1.78),
        (0.18, -6.95),
        (-0.18, -6.95),
    ];
    let boom_top = [
        (-0.26, -1.78),
        (0.26, -1.78),
        (0.12, -6.95),
        (-0.12, -6.95),
    ];
    push_frustum_y_polygon(&mut hull, &boom_bot, &boom_top, 1.94, 2.48, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Swept vertical tail fin + horizontal stabilizer + small 3-blade tail rotor.
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.02, -5.85),
        Vec3::new(0.0, 2.02, -7.28),
        Vec3::new(0.0, 3.72, -6.78),
        Vec3::new(0.0, 3.72, -7.72),
        0.22,
        0.10,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.74, -7.26),
        Vec3::new(0.12, 0.14, 0.90),
        COL_TAILLIGHT,
        MAT_GLASS,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.16, 2.24, -5.82),
            Vec3::new(sx * 0.16, 2.24, -6.48),
            Vec3::new(sx * 1.32, 2.24, -6.18),
            Vec3::new(sx * 1.32, 2.24, -6.68),
            0.09,
            0.06,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    let tr_hub = Vec3::new(-0.24, 2.98, -7.12);
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-0.08, 2.98, -7.12),
        Vec3::new(-0.34, 2.98, -7.12),
        0.11,
        0.09,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for i in 0..3 {
        let a = i as f32 * (TAU / 3.0);
        push_rotated_box(
            &mut hull,
            tr_hub + Vec3::new(-0.06, a.cos() * 0.56, a.sin() * 0.56),
            Vec3::new(0.03, 1.08, 0.14),
            Quat::from_rotation_x(-a),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Hull rotor drive mast housing reaching up cleanly to turret pivot [0.0, 3.15, 0.40].
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.66, 0.40),
        Vec3::new(0.0, 3.15, 0.40),
        0.24,
        0.16,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // `turret` mesh = 4-blade main rotor + hub + mast Osiris optic pivoted at [0.0, 3.15, 0.40].
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, -0.04, 0.0),
        Vec3::new(0.0, 0.24, 0.0),
        0.28,
        0.26,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for i in 0..4 {
        let yaw = i as f32 * (PI * 0.5);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.12, 0.0), yaw, 0.34, 6.25, 0.36, 0.055, 0.06);
    }
    // Signature mast-mounted Osiris sight optic rising above main rotor hub.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.22, 0.0),
        Vec3::new(0.0, 0.68, 0.0),
        0.10,
        0.09,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.66, 0.0),
        Vec3::new(0.0, 1.02, 0.0),
        0.25,
        0.22,
        10,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.84, 0.22),
        Vec3::new(0.24, 0.18, 0.08),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.15, 0.40],
        muzzle_offset: [0.0, -1.78, 5.20],
    }
}

fn build_tornado_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle landing gear grounded cleanly at y = 0.0 (~16.7m long, ~13.5m wingspan).
    for sx in [-0.18_f32, 0.18_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx, 0.25, 4.68),
            0.25,
            0.14,
            10,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.25, 4.68),
        Vec3::new(0.0, 1.66, 4.58),
        0.075,
        0.090,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx * 1.68, 0.42, -1.58),
            0.42,
            0.24,
            12,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.62, 0.42, -1.58),
            Vec3::new(sx * 0.96, 1.72, -1.42),
            0.092,
            0.108,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Long forward fuselage & pointed radome nose cone.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.24, 5.15),
        Vec3::new(0.0, 2.18, 6.75),
        0.72,
        0.46,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.18, 6.70),
        Vec3::new(0.0, 2.14, 8.20),
        0.46,
        0.05,
        12,
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.14, 8.15),
        Vec3::new(0.0, 2.14, 8.65),
        0.028,
        0.010,
        6,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Wide boxy central fuselage + dorsal spine.
    let fuse_profile = [
        (-7.15, 1.64),
        (5.25, 1.60),
        (5.25, 2.74),
        (2.40, 2.94),
        (-5.85, 2.92),
        (-7.15, 2.78),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.96, 0.96, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Tandem raised dark glass canopy (`MAT_GLASS`).
    let canopy_profile = [
        (1.65, 2.86),
        (4.85, 2.66),
        (4.10, 3.24),
        (2.90, 3.44),
        (1.90, 3.26),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.48, 0.48, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.20, 3.12),
        Vec3::new(0.98, 0.14, 0.12),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Twin iconic square side intakes.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.18, 2.24, -1.65),
            Vec3::new(0.68, 1.02, 7.65),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.18, 2.24, 2.18),
            Vec3::new(0.56, 0.84, 0.12),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        // Leading splitter lip angled forward.
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 1.18, 2.74, 2.28),
            Vec3::new(0.68, 0.08, 0.56),
            Quat::from_rotation_x(0.24),
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Twin dark exhaust nozzles.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.48, 2.24, -6.95),
            Vec3::new(sx * 0.48, 2.24, -7.85),
            0.44,
            0.39,
            12,
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.48, 2.24, -7.80),
            Vec3::new(sx * 0.48, 2.24, -7.89),
            0.33,
            0.31,
            12,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Swept variable-geometry main wings + glove roots + underwing drop tanks & bomb racks.
    for sx in [-1.0_f32, 1.0_f32] {
        // Fixed wing glove shoulder.
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.90, 2.58, 2.25),
            Vec3::new(sx * 0.90, 2.58, -1.65),
            Vec3::new(sx * 2.15, 2.54, 0.55),
            Vec3::new(sx * 2.15, 2.54, -2.05),
            0.30,
            0.22,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Main swept outer wing (~13.5m wingspan).
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 1.92, 2.54, 0.85),
            Vec3::new(sx * 1.92, 2.54, -2.05),
            Vec3::new(sx * 6.75, 2.42, -2.85),
            Vec3::new(sx * 6.75, 2.42, -4.18),
            0.22,
            0.09,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Inner pylon + external fuel drop tank.
        push_box(
            &mut hull,
            Vec3::new(sx * 3.05, 2.18, -0.95),
            Vec3::new(0.10, 0.52, 1.45),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 3.05, 1.84, -2.55),
            Vec3::new(sx * 3.05, 1.84, 0.72),
            0.26,
            0.26,
            10,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 3.05, 1.84, 0.70),
            Vec3::new(sx * 3.05, 1.84, 1.32),
            0.26,
            0.05,
            10,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 3.05, 1.84, -3.12),
            Vec3::new(sx * 3.05, 1.84, -2.54),
            0.06,
            0.26,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Outer pylon + twin bomb rack.
        push_box(
            &mut hull,
            Vec3::new(sx * 4.65, 2.16, -2.18),
            Vec3::new(0.10, 0.44, 1.12),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        for bx in [-0.14_f32, 0.14_f32] {
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * 4.65 + bx, 1.86, -3.05),
                Vec3::new(sx * 4.65 + bx, 1.86, -1.25),
                0.11,
                0.09,
                8,
                COL_ACCENT_DARK,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        // Horizontal tailerons.
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.92, 2.22, -5.05),
            Vec3::new(sx * 0.92, 2.22, -7.15),
            Vec3::new(sx * 3.72, 2.08, -6.58),
            Vec3::new(sx * 3.72, 2.08, -7.75),
            0.14,
            0.06,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // Tall iconic swept single Tornado vertical tail fin!
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.86, -3.55),
        Vec3::new(0.0, 2.86, -7.25),
        Vec3::new(0.0, 6.28, -6.52),
        Vec3::new(0.0, 6.28, -8.35),
        0.34,
        0.13,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Top RWR antenna pod fairing.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 6.18, -8.25),
        Vec3::new(0.0, 6.18, -6.28),
        0.14,
        0.12,
        8,
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.92, 8.20],
    }
}

// ============================================================================
// RUSSIA (Armed Forces)
// ============================================================================

fn build_t90() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 large roadwheels per side + track runs (length 6.86m, width 3.78m).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.42,
            0.58,
            -2.18,
            2.16,
            6,
            0.38,
            -2.85,
            0.66,
            0.32,
            2.82,
            0.68,
            0.30,
            0.08,
            true,
        );
    }

    // Low wide T-90A hull tub & upper deck.
    let tub_profile = [
        (-3.36, 0.42),
        (2.42, 0.42),
        (3.43, 0.86),
        (1.88, 1.29),
        (-3.40, 1.30),
        (-3.42, 0.90),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.10, 1.10, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.42, 0.88),
        (3.43, 0.86),
        (1.90, 1.30),
        (-3.42, 1.30),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.80, 1.80, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts with heavy forward Kontakt-5 ERA flank armor panels.
    for sx in [-1.0_f32, 1.0_f32] {
        for i in 0..3 {
            let pz = 0.72 + i as f32 * 0.76;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.84, 0.88, pz),
                Vec3::new(0.11, 0.56, 0.68),
                COL_ACCENT,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        push_box(
            &mut hull,
            Vec3::new(sx * 1.80, 0.86, -1.42),
            Vec3::new(0.08, 0.54, 3.16),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.80, 0.56, -0.45),
            Vec3::new(0.06, 0.14, 5.20),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Sloped front glacis lined with Kontakt-5 ERA blocks + V-splash guard.
    let glacis_pitch = (0.44_f32).atan2(1.53); // matches slope from (1.90, 1.30) to (3.43, 0.86)
    let era_rot = Quat::from_rotation_x(glacis_pitch);
    push_era_row(&mut hull, Vec3::new(0.0, 1.02, 3.04), era_rot, 6, 0.36, 0.11, 0.44, 0.04);
    push_era_row(&mut hull, Vec3::new(0.0, 1.15, 2.58), era_rot, 6, 0.36, 0.11, 0.44, 0.04);
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.24, 2.26),
        Vec3::new(1.58, 0.10, 0.08),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Driver center hatch & periscopes.
    push_hatch(&mut hull, Vec3::new(0.0, 1.30, 1.72), 0.24, 0.05, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.34, 1.98), Vec3::new(0.28, 0.06, 0.08), COL_GLASS, MAT_GLASS, ROLE_FIXED);

    // Rear engine deck radiators + left side exhaust duct.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.32, -2.35),
        Vec3::new(2.26, 0.06, 1.70),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(1.66, 1.16, -2.72),
        Vec3::new(0.26, 0.16, 0.88),
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Twin iconic horizontal rear 200L external fuel drums + unditching log!
    for sx in [-1.0_f32, 1.0_f32] {
        let z_drum = -3.62;
        let y_drum = 1.04;
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.24, y_drum, z_drum),
            Vec3::new(sx * 1.16, y_drum, z_drum),
            0.25,
            0.25,
            12,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Dark steel strap bands holding drums.
        for bx in [0.42_f32, 0.96_f32] {
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * (bx - 0.03), y_drum, z_drum),
                Vec3::new(sx * (bx + 0.03), y_drum, z_drum),
                0.262,
                0.262,
                10,
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
        push_box(
            &mut hull,
            Vec3::new(sx * 0.68, 0.98, -3.42),
            Vec3::new(0.56, 0.12, 0.22),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // Iconic Russian unditching log strapped under rear drums.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.32, 0.72, -3.56),
        Vec3::new(1.32, 0.72, -3.56),
        0.105,
        0.105,
        8,
        COL_WOOD_LOG,
        MAT_PAINT,
        ROLE_FIXED,
    );

    push_headlights_and_tails(&mut hull, 1.48, 1.14, 3.30, 1.54, 1.14, -3.40);

    // Compact low welded T-90A turret (`turret_pivot = [0.0, 1.30, 0.12]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-0.98, -1.52),
        (0.98, -1.52),
        (1.42, -0.45),
        (1.38, 0.68),
        (0.42, 1.24),
        (-0.42, 1.24),
        (-1.38, 0.68),
        (-1.42, -0.45),
    ];
    let t_top = [
        (-0.84, -1.36),
        (0.84, -1.36),
        (1.22, -0.38),
        (1.18, 0.56),
        (0.38, 1.06),
        (-0.38, 1.06),
        (-1.18, 0.56),
        (-1.22, -0.38),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.66, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Iconic arrowhead Kontakt-5 ERA turret cheek wedges angled outward flanking Shtora-1 eyes.
    for sx in [-1.0_f32, 1.0_f32] {
        let era_yaw = sx * 0.58;
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 1.04, 0.34, 0.88),
            Vec3::new(0.78, 0.44, 0.24),
            Quat::from_rotation_y(era_yaw) * Quat::from_rotation_x(-0.18),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Flat turret roof ERA tiles.
        push_box(
            &mut turret,
            Vec3::new(sx * 0.64, 0.69, 0.28),
            Vec3::new(0.56, 0.08, 0.86),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Gun mantlet recess block.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.33, 1.18),
        Vec3::new(0.58, 0.42, 0.38),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // TWO unmistakable glowing crimson Shtora-1 IR dazzler eyes flanking the 125mm gun!
    for sx in [-1.0_f32, 1.0_f32] {
        let eye_pos = Vec3::new(sx * 0.58, 0.34, 1.32);
        // Armored dark housing shroud.
        push_box(
            &mut turret,
            eye_pos,
            Vec3::new(0.32, 0.30, 0.28),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Armored protective top hood visor.
        push_box(
            &mut turret,
            eye_pos + Vec3::new(0.0, 0.14, 0.08),
            Vec3::new(0.34, 0.04, 0.18),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Glowing crimson emissive Shtora-1 aperture!
        push_box(
            &mut turret,
            eye_pos + Vec3::new(0.0, 0.0, 0.142),
            Vec3::new(0.24, 0.22, 0.045),
            COL_SHTORA_GLOW,
            MAT_EMISSIVE,
            ROLE_FIXED,
        );
    }

    // Gunner sight (+X = left) & Commander cupola (-X = right) with 12.7mm NSVT MG.
    push_box(
        &mut turret,
        Vec3::new(0.68, 0.74, 0.62),
        Vec3::new(0.28, 0.22, 0.34),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.68, 0.74, 0.79),
        Vec3::new(0.18, 0.14, 0.04),
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_hatch(&mut turret, Vec3::new(-0.56, 0.66, -0.22), 0.31, 0.10, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.56, 0.66, -0.18), 0.28, 0.06, ROLE_PRIMARY);
    push_commander_mg(&mut turret, Vec3::new(-0.56, 0.76, 0.08), 1.05);

    // Rear turret stowage boxes & horizontal snorkel tube.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.36, -1.62),
        Vec3::new(1.56, 0.38, 0.34),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.98, 0.56, -1.58),
        Vec3::new(0.98, 0.56, -1.58),
        0.09,
        0.09,
        8,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Twin 6-tube 902B Tucha smoke discharger banks.
    push_smoke_pod(&mut turret, Vec3::new(1.36, 0.34, -0.26), 0.52, 0.42, 3, 2, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.36, 0.34, -0.26), -0.52, 0.42, 3, 2, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(-0.92, 0.66, -1.16), 1.62, -0.18);

    // Long 125mm 2A46M-5 smoothbore gun barrel (to z = +5.95).
    let by = 0.33;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.24),
        Vec3::new(0.0, by, 3.24),
        0.108,
        0.092,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Bore evacuator.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.18),
        Vec3::new(0.0, by, 3.36),
        0.092,
        0.140,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.36),
        Vec3::new(0.0, by, 3.92),
        0.140,
        0.140,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.92),
        Vec3::new(0.0, by, 4.08),
        0.140,
        0.088,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 4.06),
        Vec3::new(0.0, by, 5.88),
        0.086,
        0.076,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 5.82),
        Vec3::new(0.0, by, 5.95),
        0.088,
        0.084,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.30, 0.12],
        muzzle_offset: [0.0, by, 5.97],
    }
}

fn build_bmp3() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side + track runs (length 6.70m, width 3.20m).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.28,
            0.38,
            -2.16,
            2.18,
            6,
            0.30,
            -2.76,
            0.60,
            0.27,
            2.78,
            0.66,
            0.26,
            0.06,
            true,
        );
    }

    // Low amphibious wedge-nose hull.
    let lower_profile = [
        (-3.32, 0.42),
        (2.42, 0.42),
        (3.35, 0.96),
        (1.82, 1.56),
        (-3.26, 1.56),
        (-3.35, 0.92),
    ];
    push_extruded_x_profile(&mut hull, &lower_profile, -1.06, 1.06, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.34, 0.92),
        (3.35, 0.96),
        (1.82, 1.56),
        (-3.26, 1.56),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.58, 1.58, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Thin upper amphibious fenders & side skirts.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.57, 0.86, 0.0),
            Vec3::new(0.08, 0.36, 6.18),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Bow 7.62mm PKT MG blisters.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.78, 1.18, 2.58),
            Vec3::new(0.28, 0.22, 0.34),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.78, 1.18, 2.74),
            Vec3::new(sx * 0.78, 1.18, 3.12),
            0.018,
            0.015,
            6,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Rear hydrojet water propulsion nozzles.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.68, 0.64, -3.18),
            Vec3::new(sx * 0.68, 0.64, -3.38),
            0.16,
            0.14,
            10,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Angled front amphibious trim vane folded across nose lip.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.06, 3.16),
        Vec3::new(2.86, 0.08, 0.56),
        Quat::from_rotation_x(0.38),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Driver central hatch, rear troop hatches & engine deck grilles.
    push_hatch(&mut hull, Vec3::new(0.0, 1.56, 1.66), 0.24, 0.05, ROLE_PRIMARY);
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.58, -2.28),
        Vec3::new(1.88, 0.06, 1.24),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 1.28, 1.12, 3.16, 1.28, 1.20, -3.32);

    // Compact low rounded dome turret (`turret_pivot = [0.0, 1.56, 0.32]`).
    let mut turret = MeshData::new();
    let segs = 12;
    let mut bot_poly = Vec::with_capacity(segs);
    let mut mid_poly = Vec::with_capacity(segs);
    let mut top_poly = Vec::with_capacity(segs);
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * TAU;
        let rx = a.cos();
        let rz = a.sin();
        bot_poly.push((rx * 1.12, rz * 1.14));
        mid_poly.push((rx * 0.96, rz * 0.98));
        top_poly.push((rx * 0.68, rz * 0.70));
    }
    push_frustum_y_polygon(&mut turret, &bot_poly, &mid_poly, 0.0, 0.34, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_frustum_y_polygon(&mut turret, &mid_poly, &top_poly, 0.34, 0.56, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);

    // Gun mantlet fairing.
    push_box(
        &mut turret,
        Vec3::new(-0.08, 0.25, 1.02),
        Vec3::new(0.56, 0.34, 0.44),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Paired 100mm 2A70 main barrel + longer slim coaxial 30mm 2A72 barrel!
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.24, 1.16),
        Vec3::new(0.0, 0.24, 3.95),
        0.078,
        0.068,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.24, 3.88),
        Vec3::new(0.0, 0.24, 3.98),
        0.076,
        0.072,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Longer slim coaxial 30mm barrel alongside (-X).
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.17, 0.26, 1.18),
        Vec3::new(-0.17, 0.26, 4.24),
        0.036,
        0.028,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.17, 0.26, 4.28),
        Vec3::new(0.07, 0.07, 0.12),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Barrel clamp collar linking 100mm and 30mm barrels.
    push_box(
        &mut turret,
        Vec3::new(-0.085, 0.25, 2.75),
        Vec3::new(0.24, 0.12, 0.09),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Hatches, optics, smoke pods & antenna.
    push_hatch(&mut turret, Vec3::new(-0.32, 0.56, -0.18), 0.24, 0.05, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.32, 0.56, -0.18), 0.24, 0.05, ROLE_PRIMARY);
    push_box(&mut turret, Vec3::new(0.36, 0.64, 0.36), Vec3::new(0.22, 0.16, 0.24), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut turret, Vec3::new(0.36, 0.64, 0.49), Vec3::new(0.14, 0.10, 0.03), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_smoke_pod(&mut turret, Vec3::new(0.96, 0.24, 0.42), 0.36, 0.36, 3, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-0.96, 0.24, 0.42), -0.36, 0.36, 3, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(-0.56, 0.52, -0.52), 1.48, -0.16);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.56, 0.32],
        muzzle_offset: [0.0, 0.24, 3.98],
    }
}

fn build_brdm2() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 4 beefy off-road tires grounded cleanly at y = 0.0 (width 2.35m, length 5.75m).
    for sx in [-1.0_f32, 1.0_f32] {
        for wz in [1.62_f32, -1.48_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 0.99, 0.52, wz),
                0.52,
                0.34,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        // Iconic retracted small BRDM-2 belly auxiliary wheels tucked under mid-waist.
        push_wheel(
            &mut hull,
            Vec3::new(sx * 0.88, 0.54, 0.07),
            0.24,
            0.16,
            10,
            false,
            COL_GUNMETAL,
            ROLE_FIXED,
        );
    }

    // Iconic watertight boat-shaped amphibious armored hull sharing a 6-vertex waist seam.
    let low_bot = [
        (-0.84, -2.62),
        (0.84, -2.62),
        (0.92, 1.56),
        (0.28, 2.62),
        (-0.28, 2.62),
        (-0.92, 1.56),
    ];
    let waist = [
        (-1.16, -2.74),
        (1.16, -2.74),
        (1.17, 1.58),
        (0.36, 2.875),
        (-0.36, 2.875),
        (-1.17, 1.58),
    ];
    let roof = [
        (-0.88, -2.62),
        (0.88, -2.62),
        (0.92, 0.72),
        (0.76, 1.38),
        (-0.76, 1.38),
        (-0.92, 0.72),
    ];
    push_frustum_y_polygon(&mut hull, &low_bot, &waist, 0.44, 1.02, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_frustum_y_polygon(&mut hull, &waist, &roof, 1.02, 1.66, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Armored front windshield shutters flush on the sloped bow glacis.
    let shutter_rot = Quat::from_rotation_x(-1.166);
    for sx in [-1.0_f32, 1.0_f32] {
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 0.42, 1.48, 1.84),
            Vec3::new(0.54, 0.24, 0.06),
            shutter_rot,
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
        // Slightly raised armored shutter plate above vision slit.
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 0.42, 1.58, 1.76),
            Vec3::new(0.56, 0.08, 0.20),
            Quat::from_rotation_x(0.28),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Side hull exhaust pipes.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.06, 1.24, -1.05),
            Vec3::new(sx * 1.06, 1.24, -2.35),
            0.052,
            0.052,
            8,
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Rear engine intake louver box & crew roof hatches.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.68, -1.78),
        Vec3::new(1.28, 0.10, 1.15),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 0.72, 1.16, 2.38, 0.80, 1.20, -2.72);
    push_antenna(&mut hull, Vec3::new(0.76, 1.64, -2.32), 1.55, -0.18);

    // Small conical mid turret with 14.5mm KPVT heavy MG (`turret_pivot = [0.0, 1.66, 0.28]`).
    let mut turret = MeshData::new();
    let segs = 10;
    let mut t_bot = Vec::with_capacity(segs);
    let mut t_top = Vec::with_capacity(segs);
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * TAU;
        t_bot.push((a.cos() * 0.62, a.sin() * 0.62));
        t_top.push((a.cos() * 0.43, a.sin() * 0.43));
    }
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.52, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.0, 0.52, -0.06), 0.26, 0.04, ROLE_PRIMARY);

    // Gun mantlet, optic hood & 14.5mm KPVT barrel + cooling jacket.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.25, 0.56),
        Vec3::new(0.30, 0.22, 0.28),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.20, 0.42, 0.36),
        Vec3::new(0.14, 0.14, 0.20),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.25, 0.66),
        Vec3::new(0.0, 0.25, 1.08),
        0.044,
        0.040,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.25, 1.06),
        Vec3::new(0.0, 0.25, 1.56),
        0.024,
        0.020,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Flared KPVT flash hider cone.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.25, 1.54),
        Vec3::new(0.0, 0.25, 1.66),
        0.022,
        0.036,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Coaxial PKT stub.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.11, 0.24, 0.66),
        Vec3::new(-0.11, 0.24, 0.94),
        0.016,
        0.013,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.66, 0.28],
        muzzle_offset: [0.0, 0.25, 1.68],
    }
}

fn build_msta_s() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side + track runs (length 7.15m, width 3.38m).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.35,
            0.55,
            -2.26,
            2.26,
            6,
            0.36,
            -2.92,
            0.64,
            0.32,
            2.90,
            0.66,
            0.30,
            0.08,
            true,
        );
    }

    // Low wide tracked SPG hull chassis.
    let tub_profile = [
        (-3.50, 0.42),
        (2.58, 0.42),
        (3.56, 0.88),
        (2.14, 1.38),
        (-3.54, 1.38),
        (-3.56, 0.94),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.56, 0.92),
        (3.56, 0.88),
        (2.14, 1.38),
        (-3.54, 1.38),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.67, 1.67, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts + front stabilizer/dozer blade rib.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.68, 0.90, 0.0),
            Vec3::new(0.08, 0.56, 6.50),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.68, 0.58, 0.0),
            Vec3::new(0.06, 0.14, 6.50),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 0.72, 3.46),
        Vec3::new(2.86, 0.28, 0.12),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Driver center hood + front barrel travel lock + rear engine louver deck.
    push_hatch(&mut hull, Vec3::new(0.0, 1.38, 1.98), 0.26, 0.05, ROLE_PRIMARY);
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.40, 1.36, 2.74),
            Vec3::new(sx * 0.16, 1.78, 2.58),
            0.048,
            0.044,
            6,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.40, -2.98),
        Vec3::new(2.24, 0.06, 0.92),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 1.38, 1.12, 3.38, 1.38, 1.18, -3.55);

    // Big boxy tall rear-center turret (`turret_pivot = [0.0, 1.38, -0.35]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.66, -2.42),
        (1.66, -2.42),
        (1.66, 1.56),
        (1.42, 2.02),
        (-1.42, 2.02),
        (-1.66, 1.56),
    ];
    let t_top = [
        (-1.54, -2.28),
        (1.54, -2.28),
        (1.54, 1.38),
        (1.28, 1.72),
        (-1.28, 1.72),
        (-1.54, 1.38),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 1.56, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side external stowage boxes & rear ammo bustle / conveyor rack.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut turret,
            Vec3::new(sx * 1.72, 0.62, -0.38),
            Vec3::new(0.24, 0.66, 2.86),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.86, -2.62),
        Vec3::new(2.74, 0.72, 0.44),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    // Iconic rear ammunition conveyor chute door.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.36, -2.76),
        Vec3::new(0.92, 0.46, 0.46),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Roof hatches, commander cupola + 12.7mm NSVT AA MG, antennas & smoke pods.
    push_hatch(&mut turret, Vec3::new(-0.74, 1.56, 0.36), 0.32, 0.08, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.74, 1.56, 0.36), 0.32, 0.06, ROLE_PRIMARY);
    push_commander_mg(&mut turret, Vec3::new(-0.74, 1.64, 0.68), 1.02);
    push_smoke_pod(&mut turret, Vec3::new(1.52, 0.72, 1.66), 0.38, 0.38, 3, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.52, 0.72, 1.66), -0.38, 0.38, 3, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(1.22, 1.56, -2.08), 1.68, -0.18);

    // Long elevated 152mm 2A64 howitzer barrel (elevated 12° upward) with 3-baffle muzzle brake!
    let elev = 12.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let rot_g = Quat::from_rotation_x(-elev);
    let breech = Vec3::new(0.0, 0.74, 1.62);

    push_rotated_box(
        &mut turret,
        breech + dir * 0.28,
        Vec3::new(0.88, 0.68, 0.68),
        rot_g,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        breech + dir * 0.50,
        breech + dir * 1.92,
        0.155,
        0.125,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        breech + dir * 2.40,
        breech + dir * 3.38,
        0.178,
        0.178,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        breech + dir * 1.88,
        breech + dir * 6.02,
        0.112,
        0.098,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Distinctive wide 3-baffle muzzle brake.
    for baffle in 0..4 {
        let off = 6.06 + baffle as f32 * 0.17;
        push_rotated_box(
            &mut turret,
            breech + dir * off,
            Vec3::new(0.40, 0.28, 0.085),
            rot_g,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut turret,
        breech + dir * 6.00,
        breech + dir * 6.60,
        0.092,
        0.092,
        10,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    let tip = breech + dir * 6.62;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.38, -0.35],
        muzzle_offset: tip.to_array(),
    }
}

fn build_infantry_rus() -> UnitMeshPair {
    let mut m = MeshData::new();

    // Boots grounded cleanly at y = 0.0 (slightly wider squat advance stance).
    let l_foot = Vec3::new(0.15, 0.0, 0.10);
    let r_foot = Vec3::new(-0.15, 0.0, -0.09);
    push_box(&mut m, l_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.115, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    push_box(&mut m, r_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.115, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    // Legs & kneepads.
    let l_knee = Vec3::new(0.15, 0.48, 0.08);
    let r_knee = Vec3::new(-0.15, 0.47, -0.01);
    let l_hip = Vec3::new(0.125, 0.88, 0.0);
    let r_hip = Vec3::new(-0.125, 0.88, 0.0);
    push_capped_cylinder(&mut m, l_foot + Vec3::Y * 0.09, l_knee, 0.078, 0.086, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, l_knee, l_hip, 0.090, 0.102, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_foot + Vec3::Y * 0.09, r_knee, 0.078, 0.086, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_knee, r_hip, 0.090, 0.102, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, l_knee + Vec3::Z * 0.06, l_knee + Vec3::Z * 0.10, 0.052, 0.046, 8, COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);
    push_capped_cylinder(&mut m, r_knee + Vec3::Z * 0.06, r_knee + Vec3::Z * 0.10, 0.052, 0.046, 8, COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);

    // Pelvis & heavy 6B45 armored vest / 6Sh117 mag pouches.
    push_box(&mut m, Vec3::new(0.0, 0.92, 0.0), Vec3::new(0.37, 0.18, 0.25), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut m, Vec3::new(0.0, 1.22, 0.0), Vec3::new(0.43, 0.46, 0.27), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut m, Vec3::new(0.0, 1.21, 0.02), Vec3::new(0.41, 0.39, 0.32), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    // Neck collar armor guard characteristic of Ratnik 6B45.
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.43, 0.0), Vec3::new(0.0, 1.49, 0.0), 0.145, 0.135, 10, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    for px in [-0.13, -0.045, 0.045, 0.13] {
        push_box(&mut m, Vec3::new(px, 1.12, 0.19), Vec3::new(0.072, 0.15, 0.065), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }

    // Larger rounded Ratnik pack with rolled sleeping mat on top.
    push_box(&mut m, Vec3::new(0.0, 1.22, -0.24), Vec3::new(0.35, 0.40, 0.20), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_capped_cylinder(&mut m, Vec3::new(-0.19, 1.45, -0.23), Vec3::new(0.19, 1.45, -0.23), 0.068, 0.068, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);

    // Neck, head (skin), 6B47 helmet with goggles on rim!
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.46, 0.0), Vec3::new(0.0, 1.54, 0.01), 0.062, 0.058, 8, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.54, 0.02), Vec3::new(0.0, 1.69, 0.02), 0.098, 0.092, 10, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.62, 0.0), Vec3::new(0.0, 1.73, 0.0), 0.146, 0.140, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.73, 0.0), Vec3::new(0.0, 1.80, 0.0), 0.138, 0.072, 10, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    // Goggles strap & twin dark tinted lenses resting on front helmet rim.
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.67, 0.0), Vec3::new(0.0, 1.70, 0.0), 0.149, 0.149, 12, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    push_box(&mut m, Vec3::new(0.0, 1.685, 0.148), Vec3::new(0.18, 0.068, 0.048), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(&mut m, Vec3::new(0.0, 1.685, 0.155), Vec3::new(0.022, 0.070, 0.042), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);

    // Arms holding AK-74M forward (+Z).
    let l_shoulder = Vec3::new(0.24, 1.37, 0.0);
    let r_shoulder = Vec3::new(-0.24, 1.37, 0.0);
    let l_elbow = Vec3::new(0.18, 1.19, 0.24);
    let r_elbow = Vec3::new(-0.24, 1.16, 0.10);
    let l_hand = Vec3::new(-0.04, 1.26, 0.44);
    let r_hand = Vec3::new(-0.10, 1.22, 0.24);
    push_capped_cylinder(&mut m, l_shoulder, l_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, l_elbow, l_hand, 0.056, 0.045, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_shoulder, r_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut m, r_elbow, r_hand, 0.056, 0.045, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut m, l_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);
    push_box(&mut m, r_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);

    // AK-74M rifle aimed along +Z (iconic curved banana magazine + cylindrical muzzle brake).
    let ax = -0.08;
    let ay = 1.28;
    push_box(&mut m, Vec3::new(ax, ay, 0.30), Vec3::new(0.048, 0.072, 0.54), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut m, Vec3::new(ax, ay - 0.015, 0.02), Vec3::new(0.036, 0.080, 0.22), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    // Curved banana magazine (two angled segments sweeping down-forward).
    push_rotated_box(
        &mut m,
        Vec3::new(ax, ay - 0.09, 0.37),
        Vec3::new(0.032, 0.11, 0.064),
        Quat::from_rotation_x(-0.26),
        COL_WOOD_LOG,
        MAT_PAINT,
        ROLE_FIXED,
    );
    push_rotated_box(
        &mut m,
        Vec3::new(ax, ay - 0.18, 0.415),
        Vec3::new(0.030, 0.10, 0.060),
        Quat::from_rotation_x(-0.52),
        COL_WOOD_LOG,
        MAT_PAINT,
        ROLE_FIXED,
    );
    // Gas tube above barrel, barrel, front sight post, cylindrical AK-74 muzzle brake.
    push_capped_cylinder(&mut m, Vec3::new(ax, ay + 0.042, 0.42), Vec3::new(ax, ay + 0.042, 0.66), 0.012, 0.012, 6, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_capped_cylinder(&mut m, Vec3::new(ax, ay + 0.008, 0.56), Vec3::new(ax, ay + 0.008, 0.80), 0.013, 0.012, 6, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    push_capped_cylinder(&mut m, Vec3::new(ax, ay + 0.008, 0.79), Vec3::new(ax, ay + 0.008, 0.86), 0.019, 0.019, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut m, Vec3::new(ax, ay + 0.045, 0.77), Vec3::new(0.014, 0.052, 0.024), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    UnitMeshPair {
        hull: m,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [ax, ay + 0.008, 0.86],
    }
}

fn build_tunguska() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // GM-352 tracked chassis (~7.9m long, ~3.25m wide).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.31,
            0.56,
            -2.48,
            2.48,
            6,
            0.36,
            -3.22,
            0.68,
            0.32,
            3.24,
            0.72,
            0.30,
            0.08,
            true,
        );
    }

    // Lower hull tub.
    let tub_profile = [
        (-3.82, 0.44),
        (2.88, 0.44),
        (3.94, 0.92),
        (2.38, 1.48),
        (-3.86, 1.48),
        (-3.90, 0.98),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.02, 1.02, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Wide upper GM-352 deck.
    let upper_profile = [
        (-3.92, 0.98),
        (3.94, 0.92),
        (2.38, 1.48),
        (-3.88, 1.48),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.62, 1.62, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts + rubber flaps.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.63, 0.96, 0.0),
            Vec3::new(0.08, 0.56, 7.05),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.63, 0.64, 0.0),
            Vec3::new(0.06, 0.14, 7.05),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Driver center hatch + periscopes, rear engine cooling grilles.
    push_hatch(&mut hull, Vec3::new(0.0, 1.48, 2.08), 0.27, 0.05, ROLE_PRIMARY);
    for px in [-0.22, 0.0, 0.22] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.53, 2.40),
            Vec3::new(0.13, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.72, 1.52, -2.85),
            Vec3::new(0.98, 0.08, 1.42),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.38, 1.24, -2.75),
            Vec3::new(0.14, 0.28, 1.22),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_headlights_and_tails(&mut hull, 1.34, 1.18, 3.74, 1.38, 1.22, -3.90);

    // Boxy Tunguska AA turret (`turret_pivot = [0.0, 1.48, -0.10]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.26, -1.68),
        (1.26, -1.68),
        (1.28, 1.02),
        (0.92, 1.38),
        (-0.92, 1.38),
        (-1.28, 1.02),
    ];
    let t_top = [
        (-1.16, -1.58),
        (1.16, -1.58),
        (1.18, 0.90),
        (0.84, 1.22),
        (-0.84, 1.22),
        (-1.18, 0.90),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 1.18, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Roof hatches, optical sight box, smoke pods, antennas.
    push_hatch(&mut turret, Vec3::new(-0.56, 1.18, 0.14), 0.28, 0.06, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.56, 1.18, 0.14), 0.28, 0.06, ROLE_PRIMARY);
    push_box(
        &mut turret,
        Vec3::new(-0.56, 1.34, 0.78),
        Vec3::new(0.32, 0.28, 0.34),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.56, 1.34, 0.96),
        Vec3::new(0.20, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_smoke_pod(&mut turret, Vec3::new(1.16, 0.34, 1.12), 0.42, 0.38, 3, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.16, 0.34, 1.12), -0.42, 0.38, 3, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(0.94, 1.18, -1.42), 1.50, -0.15);

    // Elevated weapon/SAM elevation angle (16° upward).
    let elev = 16.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let rot_g = Quat::from_rotation_x(-elev);
    let mut last_tip = Vec3::new(0.0, 0.65, 2.5);

    for sx in [-1.0_f32, 1.0_f32] {
        // Side-mounted twin over/under 30mm 2A38M autocannon housing.
        let gun_base = Vec3::new(sx * 1.36, 0.56, 0.18);
        push_rotated_box(
            &mut turret,
            gun_base + dir * 0.12,
            Vec3::new(0.26, 0.44, 0.94),
            rot_g,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        for oy in [-0.10_f32, 0.10_f32] {
            let offset_y = Vec3::new(0.0, oy * elev.cos(), -oy * elev.sin());
            push_capped_cylinder(
                &mut turret,
                gun_base + offset_y + dir * 0.52,
                gun_base + offset_y + dir * 2.52,
                0.044,
                0.036,
                8,
                COL_GUNMETAL_LIGHT,
                MAT_METAL,
                ROLE_FIXED,
            );
            push_capped_cylinder(
                &mut turret,
                gun_base + offset_y + dir * 2.46,
                gun_base + offset_y + dir * 2.66,
                0.056,
                0.048,
                8,
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
        last_tip = Vec3::new(0.0, (gun_base + dir * 2.68).y, (gun_base + dir * 2.68).z);

        // 4+4 angled 9M311 SAM launch canisters (2x2 stacked cluster on outer flank!).
        push_box(
            &mut turret,
            Vec3::new(sx * 1.56, 0.58, -0.22),
            Vec3::new(0.28, 0.18, 0.34),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        let sam_center = Vec3::new(sx * 1.84, 0.60, -0.18);
        for row in [-1.0_f32, 1.0_f32] {
            for col in [-1.0_f32, 1.0_f32] {
                let lateral = Vec3::new(col * 0.155, row * 0.16 * elev.cos(), -row * 0.16 * elev.sin());
                let p_rear = sam_center + lateral - dir * 1.24;
                let p_front = sam_center + lateral + dir * 1.38;
                push_capped_cylinder(
                    &mut turret,
                    p_rear,
                    p_front,
                    0.132,
                    0.132,
                    10,
                    COL_ACCENT,
                    MAT_PAINT,
                    ROLE_SECONDARY,
                );
                // Dark end caps.
                push_capped_cylinder(
                    &mut turret,
                    p_front - dir * 0.04,
                    p_front + dir * 0.05,
                    0.142,
                    0.138,
                    10,
                    COL_GUNMETAL,
                    MAT_METAL,
                    ROLE_FIXED,
                );
                push_capped_cylinder(
                    &mut turret,
                    p_rear - dir * 0.05,
                    p_rear + dir * 0.04,
                    0.142,
                    0.138,
                    10,
                    COL_GUNMETAL,
                    MAT_METAL,
                    ROLE_FIXED,
                );
            }
        }
    }

    // Front circular tracking radar dish.
    push_radar_dish(
        &mut turret,
        Vec3::new(0.0, 0.72, 1.40),
        Vec3::new(0.0, 0.14, 0.99).normalize(),
        0.42,
        0.18,
        14,
        ROLE_SECONDARY,
    );

    // Top rear folding search radar dish.
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.28, -0.96),
        Vec3::new(0.54, 0.22, 0.50),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 1.38, -0.98),
        Vec3::new(0.0, 2.08, -0.98),
        0.11,
        0.095,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 2.28, -0.86),
        Vec3::new(1.12, 0.56, 0.12),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 2.28, -0.79),
        Vec3::new(1.00, 0.42, 0.03),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        let wr = Quat::from_rotation_y(-sx * 0.26);
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 0.78, 2.28, -0.78),
            Vec3::new(0.52, 0.50, 0.10),
            wr,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 0.78, 2.28, -0.72),
            Vec3::new(0.44, 0.36, 0.03),
            wr,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.48, -0.10],
        muzzle_offset: last_tip.to_array(),
    }
}

fn build_shturm_s() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Low wide amphibious MT-LB hull (~6.45m long, ~2.86m wide).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.18,
            0.36,
            -2.18,
            2.18,
            6,
            0.27,
            -2.76,
            0.58,
            0.24,
            2.74,
            0.62,
            0.25,
            0.06,
            false,
        );
    }

    // Boat-like amphibious lower tub.
    let tub_profile = [
        (-3.16, 0.36),
        (2.42, 0.36),
        (3.23, 0.90),
        (2.06, 1.38),
        (-3.18, 1.38),
        (-3.22, 0.86),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -0.96, 0.96, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Wide low MT-LB upper body.
    let upper_profile = [
        (-3.22, 0.86),
        (3.23, 0.90),
        (2.06, 1.38),
        (-3.18, 1.38),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.43, 1.43, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side amphibious fenders + trim wave deflector.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.44, 0.88, 0.0),
            Vec3::new(0.06, 0.24, 6.18),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.02, 2.98),
        Vec3::new(2.58, 0.07, 0.38),
        Quat::from_rotation_x(0.45),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Twin front MT-LB armored windshields & hatches + mid engine grille + exhaust.
    for sx in [-0.62_f32, 0.62_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.40, 2.12),
            Vec3::new(0.48, 0.14, 0.18),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx, 1.40, 2.21),
            Vec3::new(0.36, 0.08, 0.04),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
        push_hatch(&mut hull, Vec3::new(sx, 1.38, 1.62), 0.25, 0.05, ROLE_PRIMARY);
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.40, 0.18),
        Vec3::new(1.56, 0.06, 1.36),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.38, 1.24, 0.45),
        Vec3::new(-1.38, 1.24, -1.68),
        0.072,
        0.072,
        8,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Clamshell bay petals flanking the rear launcher ring.
    for sx in [-1.0_f32, 1.0_f32] {
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 0.72, 1.46, -1.65),
            Vec3::new(0.54, 0.06, 1.24),
            Quat::from_rotation_z(-sx * 0.78),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    push_headlights_and_tails(&mut hull, 1.12, 1.08, 3.06, 1.16, 1.08, -3.20);
    push_antenna(&mut hull, Vec3::new(1.16, 1.38, -2.85), 1.55, -0.16);

    // Rear-mounted pop-up Ataka ATGM launcher + optical guidance pod (`turret_pivot = [0.0, 1.38, -1.65]`).
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::ZERO,
        Vec3::Y * 0.16,
        0.52,
        0.48,
        12,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Elevating twin-strut launcher cradle arm.
    for sx in [-0.16_f32, 0.16_f32] {
        push_capped_cylinder(
            &mut turret,
            Vec3::new(sx, 0.14, -0.16),
            Vec3::new(sx, 0.88, 0.12),
            0.058,
            0.048,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.16, 0.22),
        Vec3::new(0.0, 0.72, 0.06),
        0.036,
        0.032,
        6,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.90, 0.12),
        Vec3::new(0.56, 0.14, 0.36),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Prominent Ataka cylindrical ATGM launch tube elevated 8°.
    let elev = 8.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let tube_center = Vec3::new(0.0, 1.06, 0.18);
    push_capped_cylinder(
        &mut turret,
        tube_center - dir * 0.84,
        tube_center + dir * 1.12,
        0.138,
        0.138,
        12,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    for off in [-0.82_f32, -0.22, 0.42, 1.08] {
        push_capped_cylinder(
            &mut turret,
            tube_center + dir * off,
            tube_center + dir * (off + 0.08),
            0.150,
            0.150,
            12,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // Optical guidance & laser tracker pod mounted alongside launch arm.
    push_box(
        &mut turret,
        Vec3::new(0.36, 0.96, 0.24),
        Vec3::new(0.30, 0.26, 0.42),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.36, 0.96, 0.46),
        Vec3::new(0.20, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    let tip = tube_center + dir * 1.16;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.38, -1.65],
        muzzle_offset: tip.to_array(),
    }
}

fn build_ural4320() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 chunky rugged off-road wheels grounded cleanly at y = 0.0 (~7.4m long, ~2.50m wide).
    let wheel_r = 0.56;
    let wheel_z = [2.66_f32, -1.28, -2.62];
    for &az in &wheel_z {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.04, wheel_r, az),
                wheel_r,
                0.38,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-0.94, wheel_r, az),
            Vec3::new(0.94, wheel_r, az),
            0.08,
            0.08,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(0.0, wheel_r, az),
            Vec3::new(0.26, 0.26, 0.24),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Twin steel ladder frame rails & side fuel tanks.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.46, 1.04, -0.02),
            Vec3::new(0.14, 0.24, 7.26),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.98, 0.88, -0.18),
        Vec3::new(0.98, 0.88, 0.92),
        0.26,
        0.26,
        10,
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut hull,
        Vec3::new(-0.96, 0.88, 0.24),
        Vec3::new(0.42, 0.40, 0.88),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Spare tire behind cab.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.56, 0.56),
        Vec3::new(0.0, 1.56, 0.88),
        0.52,
        0.52,
        12,
        COL_RUBBER,
        MAT_RUBBER,
        ROLE_FIXED,
    );

    // Iconic Russian protruding bumper, long sloped hood, radiator grille & swept fenders.
    push_box(
        &mut hull,
        Vec3::new(0.0, 0.92, 3.60),
        Vec3::new(2.44, 0.28, 0.22),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Long hood block tapering subtly forward.
    let hood_profile = [
        (1.88, 1.24),
        (3.52, 1.24),
        (3.54, 1.84),
        (1.88, 2.02),
    ];
    push_extruded_x_profile(&mut hull, &hood_profile, -0.68, 0.68, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    // Slatted vertical radiator grille nose face.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.54, 3.55),
        Vec3::new(1.16, 0.48, 0.05),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        // Flared front curved fender hoods over front wheels.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.98, 1.28, 2.68),
            Vec3::new(0.56, 0.14, 1.52),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 0.98, 1.06, 3.38),
            Vec3::new(0.54, 0.12, 0.56),
            Quat::from_rotation_x(0.82),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Rear tandem mudguards.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.08, 1.18, -1.95),
            Vec3::new(0.32, 0.08, 2.78),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // Upright square Russian cab (z = 0.92..1.94).
    let cab_profile = [
        (0.92, 1.22),
        (1.94, 1.22),
        (1.94, 2.02),
        (1.76, 2.66),
        (0.92, 2.68),
    ];
    push_extruded_x_profile(&mut hull, &cab_profile, -1.16, 1.16, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // 2-pane flat windshield + side windows + mirrors + snorkel.
    let ws_rot = Quat::from_rotation_x(-0.26);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.34, 1.88),
        Vec3::new(1.96, 0.52, 0.06),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    for px in [-0.98, 0.0, 0.98] {
        push_rotated_box(
            &mut hull,
            Vec3::new(px, 2.34, 1.90),
            Vec3::new(0.08, 0.56, 0.08),
            ws_rot,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.17, 2.30, 1.44),
            Vec3::new(0.04, 0.44, 0.66),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.32, 2.30, 1.76),
            Vec3::new(0.28, 0.04, 0.04),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.44, 2.22, 1.76),
            Vec3::new(0.05, 0.28, 0.14),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.18, 1.62, 1.98),
        Vec3::new(-1.18, 2.86, 1.98),
        0.055,
        0.055,
        8,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Long cargo flatbed + drop sides + arched olive canvas tarpaulin (`ROLE_SECONDARY`).
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.28, -1.58),
        Vec3::new(2.46, 0.20, 4.22),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.19, 1.66, -1.58),
            Vec3::new(0.08, 0.56, 4.20),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        for i in 0..5 {
            let rz = -3.44 + i as f32 * 0.92;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.24, 1.66, rz),
                Vec3::new(0.04, 0.54, 0.08),
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.66, -3.66),
        Vec3::new(2.38, 0.56, 0.08),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    let tarp_xy = [
        (-1.20, 1.92),
        (1.20, 1.92),
        (1.18, 2.66),
        (0.90, 2.94),
        (0.36, 3.06),
        (-0.36, 3.06),
        (-0.90, 2.94),
        (-1.18, 2.66),
    ];
    push_extruded_z_profile(&mut hull, &tarp_xy, -3.66, 0.52, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for i in 0..5 {
        let hz = -3.38 + i as f32 * 0.92;
        push_extruded_z_profile(&mut hull, &tarp_xy, hz - 0.04, hz + 0.04, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 2.48, -3.68),
        Vec3::new(1.80, 1.00, 0.04),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_headlights_and_tails(&mut hull, 0.98, 1.32, 3.44, 0.98, 1.12, -3.68);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.48, 3.68],
    }
}

fn build_ka52_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 3-point wheeled landing gear strictly grounded at y = 0.0.
    for sx in [-0.22_f32, 0.22_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx, 0.24, 3.42),
            0.24,
            0.14,
            10,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.24, 3.42),
        Vec3::new(0.0, 1.50, 3.22),
        0.072,
        0.088,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx * 1.34, 0.38, -0.34),
            0.38,
            0.24,
            12,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.28, 0.38, -0.34),
            Vec3::new(sx * 0.88, 1.62, -0.18),
            0.088,
            0.105,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Wide aggressive Russian side-by-side fuselage (~14.2m overall length).
    let fuse_profile = [
        (-1.95, 1.56),
        (2.45, 1.34),
        (4.95, 1.44),
        (6.48, 1.72),
        (6.58, 1.98),
        (5.15, 2.38),
        (3.45, 2.86),
        (1.65, 2.94),
        (-1.55, 2.88),
        (-2.05, 2.52),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.94, 0.94, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Distinct blunt dark radar nose cap + chin GOES-451 EO/FLIR ball turret.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.88, 6.22),
        Vec3::new(0.0, 1.84, 6.72),
        0.54,
        0.26,
        12,
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.34, 5.18),
        Vec3::new(0.0, 1.34, 5.66),
        0.26,
        0.22,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.34, 5.68),
        Vec3::new(0.24, 0.16, 0.06),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Iconic wide stepped side-by-side dark glass canopy.
    let canopy_profile = [
        (2.05, 2.24),
        (5.28, 2.02),
        (4.28, 2.80),
        (3.05, 3.04),
        (2.15, 2.94),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.88, 0.88, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    // Center armored windshield mullion pillar.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.52, 4.62),
        Vec3::new(0.11, 0.78, 0.10),
        Quat::from_rotation_x(-0.62),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Right (-X) flank-mounted 30mm 2A42 chin autocannon!
    push_box(
        &mut hull,
        Vec3::new(-1.08, 1.54, 1.55),
        Vec3::new(0.32, 0.34, 1.35),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.08, 1.54, 2.15),
        Vec3::new(-1.08, 1.54, 4.48),
        0.056,
        0.046,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.08, 1.54, 4.40),
        Vec3::new(-1.08, 1.54, 4.64),
        0.068,
        0.060,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Bulky twin engine nacelles + side intakes + EVU exhaust suppressor boxes.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.92, 2.52, 0.08),
            Vec3::new(0.58, 0.68, 3.68),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.92, 2.52, 1.94),
            Vec3::new(0.46, 0.50, 0.12),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.18, 2.48, -1.35),
            Vec3::new(0.30, 0.36, 0.92),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Broad stub weapon wings with 6 pylons (Vikhr ATGM racks + rocket pods + tanks).
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.88, 2.18, 0.92),
            Vec3::new(sx * 0.88, 2.18, -0.78),
            Vec3::new(sx * 3.62, 1.88, 0.42),
            Vec3::new(sx * 3.62, 1.88, -0.68),
            0.22,
            0.12,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Wingtip ECM pod fairing.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 3.66, 1.88, -0.76),
            Vec3::new(sx * 3.66, 1.88, 0.58),
            0.13,
            0.12,
            8,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Inner pylon: fuel drop tank.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.62, 1.84, 0.08),
            Vec3::new(0.10, 0.40, 0.92),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.62, 1.56, -0.96),
            Vec3::new(sx * 1.62, 1.56, 1.12),
            0.20,
            0.20,
            10,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Mid pylon: B-8V20A rocket pod.
        push_box(
            &mut hull,
            Vec3::new(sx * 2.38, 1.78, 0.0),
            Vec3::new(0.10, 0.36, 0.72),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 2.38, 1.52, -0.72),
            Vec3::new(sx * 2.38, 1.52, 0.98),
            0.17,
            0.17,
            10,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 2.38, 1.52, 0.95),
            Vec3::new(sx * 2.38, 1.52, 1.05),
            0.14,
            0.14,
            10,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        // Outer pylon: 6-tube Vikhr ATGM rack!
        push_box(
            &mut hull,
            Vec3::new(sx * 3.12, 1.72, -0.06),
            Vec3::new(0.10, 0.34, 0.64),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 3.12, 1.48, 0.02),
            Vec3::new(0.46, 0.30, 1.62),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        for ox in [-0.14_f32, 0.0, 0.14] {
            for oy in [-0.07_f32, 0.07] {
                push_capped_cylinder(
                    &mut hull,
                    Vec3::new(sx * 3.12 + ox, 1.48 + oy, 0.78),
                    Vec3::new(sx * 3.12 + ox, 1.48 + oy, 0.88),
                    0.056,
                    0.056,
                    6,
                    COL_RUBBER_DARK,
                    MAT_RUBBER,
                    ROLE_FIXED,
                );
            }
        }
    }

    // Thick Ka-52 tail boom + horizontal stabilizer + twin endplate vertical fins + central fin.
    let boom_bot = [
        (-0.62, -1.85),
        (0.62, -1.85),
        (0.24, -6.92),
        (-0.24, -6.92),
    ];
    let boom_top = [
        (-0.50, -1.85),
        (0.50, -1.85),
        (0.16, -6.92),
        (-0.16, -6.92),
    ];
    push_frustum_y_polygon(&mut hull, &boom_bot, &boom_top, 1.88, 2.58, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.20, 2.34, -5.68),
            Vec3::new(sx * 0.20, 2.34, -6.78),
            Vec3::new(sx * 2.02, 2.34, -5.98),
            Vec3::new(sx * 2.02, 2.34, -6.88),
            0.12,
            0.08,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Twin endplate vertical tail fins!
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 2.02, 1.82, -5.85),
            Vec3::new(sx * 2.02, 1.82, -6.98),
            Vec3::new(sx * 2.02, 3.48, -6.28),
            Vec3::new(sx * 2.02, 3.48, -7.12),
            0.12,
            0.07,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    // Tall central swept vertical fin.
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.42, -5.70),
        Vec3::new(0.0, 2.42, -7.18),
        Vec3::new(0.0, 4.18, -6.68),
        Vec3::new(0.0, 4.18, -7.62),
        0.24,
        0.10,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 4.20, -7.15),
        Vec3::new(0.12, 0.14, 0.88),
        COL_TAILLIGHT,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Hull coaxial base gearbox reaching cleanly up to turret pivot [0.0, 3.25, 0.50].
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.86, 0.50),
        Vec3::new(0.0, 3.25, 0.50),
        0.34,
        0.28,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // `turret` mesh = stacked coaxial twin 3-blade rotors pivoted at [0.0, 3.25, 0.50].
    let mut turret = MeshData::new();
    // Lower rotor hub + 3 blades at 0°, 120°, 240°.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, -0.04, 0.0),
        Vec3::new(0.0, 0.28, 0.0),
        0.36,
        0.32,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for i in 0..3 {
        let yaw = i as f32 * (TAU / 3.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.14, 0.0), yaw, 0.42, 6.80, 0.46, 0.065, 0.07);
    }
    // Exposed coaxial inter-rotor shaft.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.26, 0.0),
        Vec3::new(0.0, 0.96, 0.0),
        0.13,
        0.13,
        10,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    // Upper rotor hub + 3 blades staggered at 60°, 180°, 300°.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.90, 0.0),
        Vec3::new(0.0, 1.18, 0.0),
        0.32,
        0.28,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 1.18, 0.0),
        Vec3::new(0.0, 1.38, 0.0),
        0.24,
        0.07,
        10,
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    for i in 0..3 {
        let yaw = (PI / 3.0) + i as f32 * (TAU / 3.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 1.04, 0.0), yaw, 0.40, 6.80, 0.46, 0.065, -0.07);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.25, 0.50],
        muzzle_offset: [-1.08, -1.71, 4.14],
    }
}

fn build_su25_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle landing gear grounded cleanly at y = 0.0 (~15.5m long, ~14.4m wingspan).
    push_wheel(
        &mut hull,
        Vec3::new(0.0, 0.28, 4.46),
        0.28,
        0.20,
        12,
        false,
        COL_GUNMETAL_LIGHT,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.28, 4.46),
        Vec3::new(0.0, 1.68, 4.38),
        0.075,
        0.092,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx * 1.72, 0.44, -1.16),
            0.44,
            0.28,
            12,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.64, 0.44, -1.16),
            Vec3::new(sx * 1.12, 1.72, -1.04),
            0.095,
            0.112,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Rugged armored Frogfoot fuselage (~15.5m overall length).
    let fuse_profile = [
        (-7.15, 1.88),
        (-3.55, 1.64),
        (5.05, 1.64),
        (7.25, 2.02),
        (7.42, 2.26),
        (4.95, 2.74),
        (2.45, 2.94),
        (-5.65, 2.90),
        (-7.15, 2.68),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.78, 0.78, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Chisel armored nose glass laser rangefinder window + pitot tube.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.12, 7.36),
        Vec3::new(0.46, 0.30, 0.14),
        Quat::from_rotation_x(-0.32),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.28, 2.22, 7.15),
        Vec3::new(0.28, 2.22, 8.02),
        0.024,
        0.012,
        6,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Raised single-seat dark glass bubble canopy.
    let canopy_profile = [
        (2.15, 2.86),
        (4.98, 2.68),
        (4.22, 3.30),
        (3.25, 3.48),
        (2.38, 3.24),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.46, 0.46, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.26, 3.92),
        Vec3::new(0.94, 0.12, 0.10),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Twin iconic side-mounted engine nacelles with circular intakes & exhaust nozzles!
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.24, 2.22, -4.45),
            Vec3::new(sx * 1.24, 2.22, 1.78),
            0.62,
            0.58,
            14,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.24, 2.22, 1.72),
            Vec3::new(sx * 1.24, 2.22, 1.88),
            0.48,
            0.48,
            12,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.24, 2.22, -4.96),
            Vec3::new(sx * 1.24, 2.22, -4.42),
            0.46,
            0.52,
            12,
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.24, 2.22, -5.02),
            Vec3::new(sx * 1.24, 2.22, -4.92),
            0.36,
            0.38,
            12,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // High straight slightly drooped wings (~14.4m wingspan) + wingtip split-airbrake pods + 8 pylons!
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.72, 2.78, 1.38),
            Vec3::new(sx * 0.72, 2.78, -2.02),
            Vec3::new(sx * 7.20, 2.40, -0.78),
            Vec3::new(sx * 7.20, 2.40, -2.36),
            0.28,
            0.10,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Wingtip split-airbrake ECM pods.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 7.24, 2.40, -2.62),
            Vec3::new(sx * 7.24, 2.40, -0.46),
            0.18,
            0.16,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // 4 underwing pylons per wing (8 total!).
        let pylons = [
            (2.42_f32, 2.66_f32, -0.68_f32, 0), // inner drop tank
            (3.66, 2.58, -0.98, 1),             // rocket pod
            (4.86, 2.52, -1.24, 2),             // heavy bomb
            (5.98, 2.45, -1.48, 3),             // light AA missile rail
        ];
        for (px, py, pz, kind_idx) in pylons {
            push_box(
                &mut hull,
                Vec3::new(sx * px, py - 0.24, pz),
                Vec3::new(0.09, 0.44, 1.05),
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
            match kind_idx {
                0 => {
                    push_capped_cylinder(
                        &mut hull,
                        Vec3::new(sx * px, py - 0.56, pz - 1.38),
                        Vec3::new(sx * px, py - 0.56, pz + 1.24),
                        0.24,
                        0.24,
                        10,
                        COL_ACCENT,
                        MAT_PAINT,
                        ROLE_SECONDARY,
                    );
                    push_capped_cylinder(
                        &mut hull,
                        Vec3::new(sx * px, py - 0.56, pz + 1.22),
                        Vec3::new(sx * px, py - 0.56, pz + 1.72),
                        0.24,
                        0.05,
                        10,
                        COL_ACCENT,
                        MAT_PAINT,
                        ROLE_SECONDARY,
                    );
                }
                1 => {
                    push_capped_cylinder(
                        &mut hull,
                        Vec3::new(sx * px, py - 0.52, pz - 0.92),
                        Vec3::new(sx * px, py - 0.52, pz + 0.88),
                        0.17,
                        0.17,
                        10,
                        COL_GUNMETAL_LIGHT,
                        MAT_METAL,
                        ROLE_FIXED,
                    );
                    push_capped_cylinder(
                        &mut hull,
                        Vec3::new(sx * px, py - 0.52, pz + 0.86),
                        Vec3::new(sx * px, py - 0.52, pz + 0.96),
                        0.14,
                        0.14,
                        10,
                        COL_RUBBER_DARK,
                        MAT_RUBBER,
                        ROLE_FIXED,
                    );
                }
                2 => {
                    push_capped_cylinder(
                        &mut hull,
                        Vec3::new(sx * px, py - 0.50, pz - 0.84),
                        Vec3::new(sx * px, py - 0.50, pz + 0.82),
                        0.14,
                        0.11,
                        8,
                        COL_ACCENT_DARK,
                        MAT_PAINT,
                        ROLE_SECONDARY,
                    );
                }
                _ => {
                    push_capped_cylinder(
                        &mut hull,
                        Vec3::new(sx * px, py - 0.48, pz - 0.96),
                        Vec3::new(sx * px, py - 0.48, pz + 0.96),
                        0.068,
                        0.055,
                        8,
                        COL_ACCENT,
                        MAT_PAINT,
                        ROLE_SECONDARY,
                    );
                }
            }
        }
        // Horizontal tailplanes.
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.68, 2.34, -5.58),
            Vec3::new(sx * 0.68, 2.34, -7.18),
            Vec3::new(sx * 3.36, 2.28, -6.32),
            Vec3::new(sx * 3.36, 2.28, -7.42),
            0.14,
            0.06,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // Tall broad Frogfoot single vertical tail fin!
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.74, -4.18),
        Vec3::new(0.0, 2.74, -7.28),
        Vec3::new(0.0, 5.76, -6.22),
        Vec3::new(0.0, 5.76, -7.66),
        0.30,
        0.13,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 5.80, -6.94),
        Vec3::new(0.18, 0.14, 1.38),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.92, 7.50],
    }
}

/// Military olive-drab steel scissor/pontoon girder span (`[-0.5..0.5]` in X & Z, deck at `y = 0.0`).
pub fn build_tactical_bridge_mesh() -> MeshData {
    let mut m = MeshData::new();
    let steel = [0.84, 0.86, 0.82];
    let deck = [0.34, 0.36, 0.33];
    let tread = [0.22, 0.23, 0.21];

    // Twin main girder deck & side approach ramps (deck top at y = 0.0).
    push_box(&mut m, Vec3::new(0.0, -0.22, 0.0), Vec3::new(1.0, 0.44, 0.96), deck, MAT_METAL, ROLE_FIXED);
    push_box(&mut m, Vec3::new(-0.30, 0.02, 0.0), Vec3::new(0.28, 0.04, 0.98), tread, MAT_RUBBER, ROLE_FIXED);
    push_box(&mut m, Vec3::new(0.30, 0.02, 0.0), Vec3::new(0.28, 0.04, 0.98), tread, MAT_RUBBER, ROLE_FIXED);

    // Side steel box trusses & cross-rib stiffeners (tinted via nation primary).
    for side in [-1.0f32, 1.0] {
        push_box(&mut m, Vec3::new(side * 0.47, 0.26, 0.0), Vec3::new(0.06, 0.56, 0.96), steel, MAT_METAL, ROLE_PRIMARY);
        push_box(&mut m, Vec3::new(side * 0.47, 0.54, 0.0), Vec3::new(0.08, 0.08, 0.90), steel, MAT_METAL, ROLE_PRIMARY);
        for k in -3..=3 {
            let z = (k as f32) * 0.135;
            push_box(&mut m, Vec3::new(side * 0.47, 0.24, z), Vec3::new(0.085, 0.52, 0.022), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        }
        // Subtle approach lip beams on each end.
        push_rotated_box(
            &mut m,
            Vec3::new(side * 0.30, -0.10, 0.49),
            Vec3::new(0.32, 0.08, 0.06),
            Quat::from_rotation_x(0.32),
            deck,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_rotated_box(
            &mut m,
            Vec3::new(side * 0.30, -0.10, -0.49),
            Vec3::new(0.32, 0.08, 0.06),
            Quat::from_rotation_x(-0.32),
            deck,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Underwater pontoon floats along center & edges.
    for z in [-0.30f32, 0.0, 0.30] {
        push_box(&mut m, Vec3::new(0.0, -0.78, z), Vec3::new(0.92, 0.72, 0.10), COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    }
    m
}

fn build_biber_avlb() -> UnitMeshPair {
    let mut hull = MeshData::new();
    // Leopard 1 tracked chassis grounded at y = 0.0.
    push_track_assembly(&mut hull, -1.28, 0.58, -2.45, 2.45, 7, 0.36, -3.05, 0.62, 0.34, 3.05, 0.66, 0.32, 0.10, true);
    push_track_assembly(&mut hull, 1.28, 0.58, -2.45, 2.45, 7, 0.36, -3.05, 0.62, 0.34, 3.05, 0.66, 0.32, 0.10, true);
    push_box(&mut hull, Vec3::new(0.0, 0.78, 0.0), Vec3::new(2.22, 0.72, 6.25), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(&mut hull, Vec3::new(0.0, 0.90, 3.05), Vec3::new(2.18, 0.42, 1.25), Quat::from_rotation_x(0.45), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.20, 0.25), Vec3::new(2.96, 0.16, 6.20), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    // Hydraulic front launch jib & rear support cradle.
    push_box(&mut hull, Vec3::new(0.0, 1.56, 2.55), Vec3::new(1.85, 0.58, 0.85), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_rotated_box(&mut hull, Vec3::new(0.0, 1.50, 3.25), Vec3::new(0.42, 0.42, 1.40), Quat::from_rotation_x(-0.35), COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(-0.95, 1.62, -2.10), Vec3::new(0.28, 0.76, 0.55), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.95, 1.62, -2.10), Vec3::new(0.28, 0.76, 0.55), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    // Folded 2-part horizontal scissor bridge stack riding above the hull.
    for side in [-0.95f32, 0.95] {
        push_box(&mut hull, Vec3::new(side, 2.02, 0.10), Vec3::new(0.86, 0.42, 8.60), COL_ARMOR_MID, MAT_METAL, ROLE_SECONDARY);
        push_box(&mut hull, Vec3::new(side, 2.50, 0.10), Vec3::new(0.86, 0.42, 8.60), COL_ARMOR_HI, MAT_METAL, ROLE_SECONDARY);
        for k in -3..=3 {
            let z = (k as f32) * 1.15;
            push_box(&mut hull, Vec3::new(side + side.signum() * 0.44, 2.26, z), Vec3::new(0.08, 0.92, 0.14), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        }
    }
    push_headlights_and_tails(&mut hull, 1.12, 1.15, 3.16, 1.12, 1.15, -3.14);
    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.2, 4.4],
    }
}

fn build_mtu72_avlb() -> UnitMeshPair {
    let mut hull = MeshData::new();
    // T-72 tracked chassis grounded at y = 0.0.
    push_track_assembly(&mut hull, -1.26, 0.58, -2.35, 2.35, 6, 0.36, -2.95, 0.62, 0.34, 2.95, 0.66, 0.32, 0.10, true);
    push_track_assembly(&mut hull, 1.26, 0.58, -2.35, 2.35, 6, 0.36, -2.95, 0.62, 0.34, 2.95, 0.66, 0.32, 0.10, true);
    push_box(&mut hull, Vec3::new(0.0, 0.72, 0.0), Vec3::new(2.26, 0.66, 6.00), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(&mut hull, Vec3::new(0.0, 0.86, 2.85), Vec3::new(2.20, 0.38, 1.15), Quat::from_rotation_x(0.48), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.14, 0.15), Vec3::new(3.04, 0.16, 5.95), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    // Soviet front cantilever boom & low turret ring fairing.
    push_box(&mut hull, Vec3::new(0.0, 1.44, 0.30), Vec3::new(1.85, 0.44, 2.20), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.50, 2.45), Vec3::new(1.65, 0.62, 0.90), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    // One-piece riveted girder bridge deck on top.
    for side in [-0.98f32, 0.98] {
        push_box(&mut hull, Vec3::new(side, 2.08, 0.05), Vec3::new(0.92, 0.64, 8.90), COL_ARMOR_HI, MAT_METAL, ROLE_SECONDARY);
        push_box(&mut hull, Vec3::new(side, 2.44, 0.05), Vec3::new(0.96, 0.10, 8.95), COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    }
    push_box(&mut hull, Vec3::new(0.0, 1.98, 0.05), Vec3::new(1.15, 0.22, 8.20), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_headlights_and_tails(&mut hull, 1.10, 1.10, 3.02, 1.10, 1.10, -2.98);
    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.1, 4.5],
    }
}

fn build_nh90_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();
    // Retractable tricycle landing gear grounded at y = 0.0.
    for sx in [-1.18f32, 1.18] {
        push_box(&mut hull, Vec3::new(sx, 0.42, -0.75), Vec3::new(0.14, 0.62, 0.14), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_wheel(&mut hull, Vec3::new(sx, 0.24, -0.75), 0.24, 0.18, 10, false, COL_WHEEL_HUB, ROLE_FIXED);
        // Faceted NH90 wheel sponsons.
        push_box(&mut hull, Vec3::new(sx * 0.96, 0.92, -0.50), Vec3::new(0.62, 0.52, 2.85), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    }
    push_box(&mut hull, Vec3::new(0.0, 0.42, 2.95), Vec3::new(0.14, 0.60, 0.14), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_wheel(&mut hull, Vec3::new(0.0, 0.22, 2.95), 0.22, 0.16, 10, false, COL_WHEEL_HUB, ROLE_FIXED);

    // Faceted stealth-angled NATO transport cabin.
    push_box(&mut hull, Vec3::new(0.0, 1.65, -0.25), Vec3::new(1.98, 1.56, 5.80), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    // Sliding side door recesses.
    for sx in [-1.00f32, 1.00] {
        push_box(&mut hull, Vec3::new(sx, 1.60, 0.15), Vec3::new(0.06, 1.08, 1.55), COL_ARMOR_DARK, MAT_PAINT, ROLE_SECONDARY);
        push_box(&mut hull, Vec3::new(sx, 1.78, 0.15), Vec3::new(0.07, 0.36, 0.62), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    }
    // Angled cockpit nose & armored windshield.
    push_rotated_box(&mut hull, Vec3::new(0.0, 1.38, 3.35), Vec3::new(1.78, 0.96, 1.95), Quat::from_rotation_x(0.24), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(&mut hull, Vec3::new(0.0, 1.96, 2.88), Vec3::new(1.66, 0.62, 1.25), Quat::from_rotation_x(0.58), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    // Rear loading ramp fairing.
    push_rotated_box(&mut hull, Vec3::new(0.0, 1.48, -3.55), Vec3::new(1.76, 1.18, 1.35), Quat::from_rotation_x(-0.34), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    // Twin top engine nacelles & exhausts.
    for sx in [-0.52f32, 0.52] {
        push_box(&mut hull, Vec3::new(sx, 2.66, 0.05), Vec3::new(0.68, 0.54, 3.10), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(&mut hull, Vec3::new(sx, 2.66, 1.65), Vec3::new(sx, 2.66, 1.85), 0.24, 0.22, 10, COL_GRILLE, MAT_METAL, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx, 2.66, -1.55), Vec3::new(sx, 2.66, -1.95), 0.22, 0.20, 10, COL_EXHAUST, MAT_METAL, ROLE_FIXED);
    }
    // Tail boom, swept vertical fin & stabilizer.
    push_box(&mut hull, Vec3::new(0.0, 2.15, -6.20), Vec3::new(0.62, 0.68, 5.10), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_wing_panel(&mut hull, Vec3::new(0.0, 2.40, -7.75), Vec3::new(0.0, 2.40, -9.05), Vec3::new(0.0, 4.15, -8.85), Vec3::new(0.0, 4.15, -9.55), 0.18, 0.10, COL_ARMOR_HI, MAT_PAINT, ROLE_SECONDARY);
    push_wing_panel(&mut hull, Vec3::new(0.32, 3.25, -8.35), Vec3::new(0.32, 3.25, -9.05), Vec3::new(1.65, 3.15, -8.75), Vec3::new(1.65, 3.15, -9.20), 0.12, 0.07, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.75, 0.10), Vec3::new(0.0, 3.45, 0.10), 0.20, 0.18, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    // 4-blade main rotor (span > 12m in X & Z).
    let mut turret = MeshData::new();
    push_capped_cylinder(&mut turret, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.42, 0.0), 0.44, 0.36, 12, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for b in 0..4 {
        let ang = (b as f32) * (TAU / 4.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.28, 0.0), ang, 0.38, 6.85, 0.38, 0.055, 0.08);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.35, 0.10],
        muzzle_offset: [0.0, 1.4, 4.3],
    }
}

fn build_mi8_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();
    // Wide Russian fixed wheeled gear grounded at y = 0.0.
    for sx in [-1.42f32, 1.42] {
        push_rotated_box(&mut hull, Vec3::new(sx * 0.72, 0.62, -0.45), Vec3::new(0.14, 0.92, 0.14), Quat::from_rotation_z(sx.signum() * 0.45), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_wheel(&mut hull, Vec3::new(sx, 0.28, -0.45), 0.28, 0.22, 10, false, COL_WHEEL_HUB, ROLE_FIXED);
    }
    push_box(&mut hull, Vec3::new(0.0, 0.45, 3.10), Vec3::new(0.16, 0.62, 0.16), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_wheel(&mut hull, Vec3::new(0.0, 0.22, 3.10), 0.22, 0.18, 10, false, COL_WHEEL_HUB, ROLE_FIXED);

    // Classic chunky rounded Mi-8 Hip fuselage.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.82, -2.65), Vec3::new(0.0, 1.82, 2.75), 1.18, 1.18, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.38, 0.15), Vec3::new(2.24, 0.92, 5.10), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    // Iconic external cylindrical side fuel tanks.
    for sx in [-1.34f32, 1.34] {
        push_capped_cylinder(&mut hull, Vec3::new(sx, 1.18, -1.65), Vec3::new(sx, 1.18, 1.15), 0.38, 0.38, 10, COL_ARMOR_MID, MAT_PAINT, ROLE_SECONDARY);
    }
    // Rounded glass greenhouse cockpit nose.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.72, 2.75), Vec3::new(0.0, 1.42, 4.15), 0.92, 0.56, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 2.02, 3.15), Vec3::new(1.52, 0.54, 1.25), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    // Rear clamshell cargo doors.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.88, -2.65), Vec3::new(0.0, 2.15, -4.15), 0.98, 0.48, 10, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    // Twin top TV3-117 turbine housing & intakes.
    push_box(&mut hull, Vec3::new(0.0, 3.05, 0.35), Vec3::new(1.38, 0.68, 3.30), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    for sx in [-0.42f32, 0.42] {
        push_capped_cylinder(&mut hull, Vec3::new(sx, 3.05, 2.00), Vec3::new(sx, 3.05, 2.22), 0.25, 0.22, 10, COL_GRILLE, MAT_METAL, ROLE_FIXED);
    }
    // Long Mi-8 tail boom, horizontal stabilizer & vertical fin.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.22, -3.80), Vec3::new(0.0, 2.45, -9.20), 0.48, 0.28, 10, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_wing_panel(&mut hull, Vec3::new(0.0, 2.45, -8.25), Vec3::new(0.0, 2.45, -9.55), Vec3::new(0.0, 4.35, -9.35), Vec3::new(0.0, 4.35, -10.05), 0.18, 0.10, COL_ARMOR_HI, MAT_PAINT, ROLE_SECONDARY);
    push_wing_panel(&mut hull, Vec3::new(-1.55, 2.45, -7.55), Vec3::new(-1.55, 2.45, -8.20), Vec3::new(1.55, 2.45, -7.55), Vec3::new(1.55, 2.45, -8.20), 0.10, 0.10, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 3.15, 0.20), Vec3::new(0.0, 3.85, 0.20), 0.22, 0.18, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    // 5-blade main rotor (span > 14m in X & Z).
    let mut turret = MeshData::new();
    push_capped_cylinder(&mut turret, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.46, 0.0), 0.48, 0.40, 12, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for b in 0..5 {
        let ang = (b as f32) * (TAU / 5.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.30, 0.0), ang, 0.42, 7.65, 0.42, 0.06, 0.08);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.72, 0.20],
        muzzle_offset: [0.0, 1.45, 4.3],
    }
}

fn build_eurofighter_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();
    // Sleek European Typhoon fuselage grounded on landing gear pads at y = 0.0.
    push_box(&mut hull, Vec3::new(0.0, 0.25, 3.10), Vec3::new(0.18, 0.50, 0.22), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-1.25f32, 1.25] {
        push_box(&mut hull, Vec3::new(sx, 0.32, -1.65), Vec3::new(0.22, 0.64, 0.28), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }
    push_box(&mut hull, Vec3::new(0.0, 1.48, -0.40), Vec3::new(1.56, 1.12, 9.80), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    // Pointed radome nose.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.45, 4.45), Vec3::new(0.0, 1.38, 7.60), 0.68, 0.06, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    // Bubble canopy.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.15, 2.65), Vec3::new(0.0, 2.02, 4.75), 0.46, 0.16, 10, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    // Twin rectangular ventral chin intake.
    push_box(&mut hull, Vec3::new(0.0, 0.88, 2.25), Vec3::new(1.18, 0.48, 2.40), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    // Twin EJ200 exhaust nozzles.
    for sx in [-0.36f32, 0.36] {
        push_capped_cylinder(&mut hull, Vec3::new(sx, 1.45, -5.25), Vec3::new(sx, 1.45, -6.10), 0.34, 0.30, 10, COL_EXHAUST, MAT_METAL, ROLE_FIXED);
    }
    // Iconic close-coupled forward canards & huge cropped delta main wings.
    for sx in [-1.0f32, 1.0] {
        push_wing_panel(&mut hull, Vec3::new(sx * 0.65, 1.62, 4.45), Vec3::new(sx * 0.65, 1.62, 3.40), Vec3::new(sx * 2.25, 1.60, 3.55), Vec3::new(sx * 2.25, 1.60, 3.05), 0.10, 0.06, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
        push_wing_panel(&mut hull, Vec3::new(sx * 0.72, 1.42, 1.15), Vec3::new(sx * 0.72, 1.42, -3.45), Vec3::new(sx * 5.65, 1.36, -2.55), Vec3::new(sx * 5.65, 1.36, -3.70), 0.18, 0.09, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        // Underwing AMRAAM missiles.
        push_capped_cylinder(&mut hull, Vec3::new(sx * 2.85, 1.16, -2.55), Vec3::new(sx * 2.85, 1.16, 0.55), 0.10, 0.06, 8, COL_ARMOR_HI, MAT_PAINT, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 5.65, 1.34, -4.10), Vec3::new(sx * 5.65, 1.34, -1.55), 0.09, 0.05, 8, COL_ARMOR_HI, MAT_PAINT, ROLE_FIXED);
    }
    // Single tall swept Eurofighter tail fin.
    push_wing_panel(&mut hull, Vec3::new(0.0, 2.02, -2.65), Vec3::new(0.0, 2.02, -5.20), Vec3::new(0.0, 4.88, -4.75), Vec3::new(0.0, 4.88, -5.55), 0.18, 0.09, COL_ARMOR_HI, MAT_PAINT, ROLE_SECONDARY);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.45, 7.65],
    }
}

fn build_su27_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();
    // Iconic Flanker twin-engine blended fuselage grounded at y = 0.0.
    push_box(&mut hull, Vec3::new(0.0, 0.25, 3.60), Vec3::new(0.18, 0.50, 0.24), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-1.55f32, 1.55] {
        push_box(&mut hull, Vec3::new(sx, 0.34, -2.10), Vec3::new(0.24, 0.68, 0.30), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }
    // Wide lifted central body & long tail sting.
    push_box(&mut hull, Vec3::new(0.0, 1.58, -0.45), Vec3::new(2.85, 0.96, 9.60), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.52, -5.00), Vec3::new(0.0, 1.52, -8.35), 0.36, 0.10, 10, COL_ARMOR_DARK, MAT_PAINT, ROLE_SECONDARY);
    // Long drooping Flanker nose cone & high teardrop canopy.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.62, 4.25), Vec3::new(0.0, 1.38, 8.85), 0.72, 0.06, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.34, 3.10), Vec3::new(0.0, 2.12, 5.55), 0.50, 0.18, 10, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    // Widely spaced twin underslung intakes & exhaust nacelles.
    for sx in [-0.95f32, 0.95] {
        push_box(&mut hull, Vec3::new(sx, 1.02, 0.15), Vec3::new(0.92, 0.68, 5.80), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
        push_box(&mut hull, Vec3::new(sx, 1.02, 3.10), Vec3::new(0.84, 0.60, 0.30), COL_GRILLE, MAT_METAL, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx, 1.30, -4.90), Vec3::new(sx, 1.30, -6.25), 0.42, 0.36, 10, COL_EXHAUST, MAT_METAL, ROLE_FIXED);
        // Swept main wings + horizontal tailplanes + twin vertical tail fins.
        let sgn = sx.signum();
        push_wing_panel(&mut hull, Vec3::new(sgn * 1.25, 1.56, 1.45), Vec3::new(sgn * 1.25, 1.56, -2.80), Vec3::new(sgn * 6.95, 1.48, -2.45), Vec3::new(sgn * 6.95, 1.48, -3.55), 0.18, 0.09, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_wing_panel(&mut hull, Vec3::new(sgn * 1.35, 1.48, -4.10), Vec3::new(sgn * 1.35, 1.48, -6.20), Vec3::new(sgn * 4.45, 1.42, -5.80), Vec3::new(sgn * 4.45, 1.42, -6.55), 0.12, 0.07, COL_ARMOR_MID, MAT_PAINT, ROLE_SECONDARY);
        push_wing_panel(&mut hull, Vec3::new(sgn * 1.42, 1.98, -3.00), Vec3::new(sgn * 1.42, 1.98, -5.55), Vec3::new(sgn * 1.48, 5.15, -4.95), Vec3::new(sgn * 1.48, 5.15, -5.90), 0.16, 0.09, COL_ARMOR_HI, MAT_PAINT, ROLE_SECONDARY);
        // Wingtip & underwing R-77 AAMs.
        push_capped_cylinder(&mut hull, Vec3::new(sgn * 6.95, 1.46, -4.10), Vec3::new(sgn * 6.95, 1.46, -1.35), 0.10, 0.05, 8, COL_ARMOR_HI, MAT_PAINT, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sgn * 3.65, 1.24, -2.90), Vec3::new(sgn * 3.65, 1.24, 0.25), 0.11, 0.06, 8, COL_ARMOR_HI, MAT_PAINT, ROLE_FIXED);
    }

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.42, 8.85],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_valid_mesh(label: &str, m: &MeshData) {
        assert!(!m.vertices.is_empty(), "{label}: vertices empty");
        assert!(!m.indices.is_empty(), "{label}: indices empty");
        assert_eq!(m.indices.len() % 3, 0, "{label}: indices not multiple of 3");
        for (i, v) in m.vertices.iter().enumerate() {
            for &val in v
                .pos
                .iter()
                .chain(v.normal.iter())
                .chain(v.color.iter())
                .chain(v.uv.iter())
                .chain(v.wind_and_role.iter())
                .chain(std::iter::once(&v.mat_id))
            {
                assert!(val.is_finite(), "{label}: non-finite value at vertex {i}");
            }
            assert_eq!(v.mat_id, -1.0, "{label}: expected mat_id == -1.0 at vertex {i}");
        }
        let n = m.vertices.len() as u32;
        for &idx in &m.indices {
            assert!(idx < n, "{label}: index {idx} out of bounds ({n})");
        }
    }

    fn min_max_y(m: &MeshData) -> (f32, f32) {
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for v in &m.vertices {
            min_y = min_y.min(v.pos[1]);
            max_y = max_y.max(v.pos[1]);
        }
        (min_y, max_y)
    }

    fn signed_volume(m: &MeshData) -> f32 {
        let mut vol6 = 0.0_f32;
        for tri in m.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(m.vertices[tri[0] as usize].pos);
            let p1 = Vec3::from_array(m.vertices[tri[1] as usize].pos);
            let p2 = Vec3::from_array(m.vertices[tri[2] as usize].pos);
            vol6 += p0.dot(p1.cross(p2));
        }
        vol6 / 6.0
    }

    fn min_max_xz(m: &MeshData) -> (f32, f32, f32, f32) {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for v in &m.vertices {
            min_x = min_x.min(v.pos[0]);
            max_x = max_x.max(v.pos[0]);
            min_z = min_z.min(v.pos[2]);
            max_z = max_z.max(v.pos[2]);
        }
        (min_x, max_x, min_z, max_z)
    }

    #[test]
    fn silhouette_ids_round_trip() {
        let pairs = [
            ("leopard2", UnitMeshKind::Leopard2),
            ("puma", UnitMeshKind::Puma),
            ("fennek", UnitMeshKind::Fennek),
            ("pzh2000", UnitMeshKind::Pzh2000),
            ("gepard", UnitMeshKind::Gepard),
            ("wiesel_tow", UnitMeshKind::WieselTow),
            ("man_kat1", UnitMeshKind::ManKat1),
            ("tiger_heli", UnitMeshKind::TigerHeli),
            ("nh90_heli", UnitMeshKind::Nh90Heli),
            ("tornado_jet", UnitMeshKind::TornadoJet),
            ("eurofighter_jet", UnitMeshKind::EurofighterJet),
            ("biber_avlb", UnitMeshKind::BiberAvlb),
            ("infantry_deu", UnitMeshKind::InfantryDeu),
            ("t90", UnitMeshKind::T90),
            ("bmp3", UnitMeshKind::Bmp3),
            ("brdm2", UnitMeshKind::Brdm2),
            ("msta_s", UnitMeshKind::MstaS),
            ("tunguska", UnitMeshKind::Tunguska),
            ("shturm_s", UnitMeshKind::ShturmS),
            ("ural_4320", UnitMeshKind::Ural4320),
            ("ka52_heli", UnitMeshKind::Ka52Heli),
            ("mi8_heli", UnitMeshKind::Mi8Heli),
            ("su25_jet", UnitMeshKind::Su25Jet),
            ("su27_jet", UnitMeshKind::Su27Jet),
            ("mtu72_avlb", UnitMeshKind::Mtu72Avlb),
            ("infantry_rus", UnitMeshKind::InfantryRus),
            // China (PLA)
            ("ztz99a", UnitMeshKind::Ztz99a),
            ("zbd04a", UnitMeshKind::Zbd04a),
            ("zbl08_rec", UnitMeshKind::Zbl08Rec),
            ("plz05", UnitMeshKind::Plz05),
            ("pgz09", UnitMeshKind::Pgz09),
            ("aft10", UnitMeshKind::Aft10),
            ("sx2190", UnitMeshKind::Sx2190),
            ("z10_heli", UnitMeshKind::Z10Heli),
            ("z8_heli", UnitMeshKind::Z8Heli),
            ("jh7_jet", UnitMeshKind::Jh7Jet),
            ("j10c_jet", UnitMeshKind::J10cJet),
            ("gql111_avlb", UnitMeshKind::Gql111Avlb),
            ("infantry_chn", UnitMeshKind::InfantryChn),
            // France
            ("leclerc", UnitMeshKind::Leclerc),
            ("vbci", UnitMeshKind::Vbci),
            ("amx10rc", UnitMeshKind::Amx10rc),
            ("caesar", UnitMeshKind::Caesar),
            ("crotale_ng", UnitMeshKind::CrotaleNg),
            ("vab_mephisto", UnitMeshKind::VabMephisto),
            ("trm10000", UnitMeshKind::Trm10000),
            ("tiger_had_heli", UnitMeshKind::TigerHadHeli),
            ("caracal_heli", UnitMeshKind::CaracalHeli),
            ("mirage2000d_jet", UnitMeshKind::Mirage2000dJet),
            ("rafale_jet", UnitMeshKind::RafaleJet),
            ("sprat_avlb", UnitMeshKind::SpratAvlb),
            ("infantry_fra", UnitMeshKind::InfantryFra),
            // Great Britain
            ("challenger2", UnitMeshKind::Challenger2),
            ("warrior", UnitMeshKind::Warrior),
            ("scimitar", UnitMeshKind::Scimitar),
            ("as90", UnitMeshKind::As90),
            ("stormer_hvm", UnitMeshKind::StormerHvm),
            ("fv102_striker", UnitMeshKind::Fv102Striker),
            ("man_sv", UnitMeshKind::ManSv),
            ("apache_heli", UnitMeshKind::ApacheHeli),
            ("merlin_heli", UnitMeshKind::MerlinHeli),
            ("harrier_jet", UnitMeshKind::HarrierJet),
            ("typhoon_gbr_jet", UnitMeshKind::TyphoonGbrJet),
            ("titan_avlb", UnitMeshKind::TitanAvlb),
            ("infantry_gbr", UnitMeshKind::InfantryGbr),
        ];
        assert_eq!(UnitMeshKind::all().len(), pairs.len());
        for (id, kind) in pairs {
            assert_eq!(UnitMeshKind::from_silhouette_id(id), kind);
            assert!(UnitMeshKind::all().contains(&kind));
        }
        assert!(UnitMeshKind::InfantryDeu.is_infantry());
        assert!(UnitMeshKind::InfantryRus.is_infantry());
        assert!(UnitMeshKind::InfantryChn.is_infantry());
        assert!(UnitMeshKind::InfantryFra.is_infantry());
        assert!(UnitMeshKind::InfantryGbr.is_infantry());
        assert!(!UnitMeshKind::Leopard2.is_infantry());
        assert!(!UnitMeshKind::T90.is_infantry());
        assert!(UnitMeshKind::TigerHeli.is_helicopter());
        assert!(UnitMeshKind::Ka52Heli.is_helicopter());
        assert!(UnitMeshKind::Z10Heli.is_helicopter());
        assert!(UnitMeshKind::Z8Heli.is_helicopter());
        assert!(UnitMeshKind::TigerHadHeli.is_helicopter());
        assert!(UnitMeshKind::CaracalHeli.is_helicopter());
        assert!(UnitMeshKind::ApacheHeli.is_helicopter());
        assert!(UnitMeshKind::MerlinHeli.is_helicopter());
        assert!(!UnitMeshKind::TornadoJet.is_helicopter());
        assert!(!UnitMeshKind::Gepard.is_helicopter());
        assert!(UnitMeshKind::TornadoJet.is_aircraft());
        assert!(UnitMeshKind::Su25Jet.is_aircraft());
        assert!(UnitMeshKind::Jh7Jet.is_aircraft());
        assert!(UnitMeshKind::J10cJet.is_aircraft());
        assert!(UnitMeshKind::Mirage2000dJet.is_aircraft());
        assert!(UnitMeshKind::RafaleJet.is_aircraft());
        assert!(UnitMeshKind::HarrierJet.is_aircraft());
        assert!(UnitMeshKind::TyphoonGbrJet.is_aircraft());
        assert!(!UnitMeshKind::TigerHeli.is_aircraft());
        assert!(!UnitMeshKind::ManKat1.is_aircraft());
    }

    #[test]
    fn all_unit_meshes_valid_and_grounded() {
        for &kind in UnitMeshKind::all() {
            let pair = build_unit_mesh(kind);
            assert_valid_mesh(&format!("{kind:?}::hull"), &pair.hull);
            let (min_y, max_y) = min_max_y(&pair.hull);
            assert!(
                min_y.abs() <= 0.02,
                "{kind:?}::hull min_y={min_y} should be grounded at 0.0"
            );
            assert!(max_y > 1.0, "{kind:?}::hull max_y={max_y} unexpectedly low");
            let vol = signed_volume(&pair.hull);
            assert!(vol > 0.1, "{kind:?}::hull expected positive signed volume, got {vol}");

            let no_turret = kind.is_infantry()
                || kind.is_aircraft()
                || matches!(
                    kind,
                    UnitMeshKind::ManKat1
                        | UnitMeshKind::Ural4320
                        | UnitMeshKind::BiberAvlb
                        | UnitMeshKind::Mtu72Avlb
                        | UnitMeshKind::Sx2190
                        | UnitMeshKind::Gql111Avlb
                        | UnitMeshKind::Trm10000
                        | UnitMeshKind::SpratAvlb
                        | UnitMeshKind::ManSv
                        | UnitMeshKind::TitanAvlb
                );

            if no_turret {
                assert!(pair.turret.is_none(), "{kind:?} should not have a turret");
                let min_mz = if kind.is_infantry() { 0.5 } else { 1.0 };
                assert!(
                    pair.muzzle_offset[2] > min_mz,
                    "{kind:?} muzzle should face +Z, got {:?}",
                    pair.muzzle_offset
                );
            } else {
                let turret = pair
                    .turret
                    .as_ref()
                    .unwrap_or_else(|| panic!("{kind:?} should have a turret"));
                assert_valid_mesh(&format!("{kind:?}::turret"), turret);
                let (tmin_y, tmax_y) = min_max_y(turret);
                assert!(
                    tmin_y >= -0.05 && tmax_y > 0.3,
                    "{kind:?}::turret unexpected y range [{tmin_y}, {tmax_y}]"
                );
                let tvol = signed_volume(turret);
                assert!(tvol > 0.01, "{kind:?}::turret expected positive signed volume, got {tvol}");
                assert!(pair.muzzle_offset[2] > 1.0, "{kind:?} muzzle should face +Z");
                if kind.is_helicopter() {
                    let (min_x, max_x, min_z, max_z) = min_max_xz(turret);
                    assert!(
                        (max_x - min_x) > 10.0 && (max_z - min_z) > 10.0,
                        "{kind:?} rotor span unexpectedly small: x=[{min_x},{max_x}], z=[{min_z},{max_z}]"
                    );
                }
            }
        }
    }

    #[test]
    fn t90_has_emissive_shtora_eyes() {
        let pair = build_unit_mesh(UnitMeshKind::T90);
        let turret = pair.turret.expect("T90 turret");
        let emissive_verts: Vec<_> = turret
            .vertices
            .iter()
            .filter(|v| (v.wind_and_role[0] - MAT_EMISSIVE).abs() < 1e-4)
            .collect();
        assert!(!emissive_verts.is_empty(), "T90 must have emissive Shtora-1 verts");
        assert!(emissive_verts.iter().any(|v| v.pos[0] > 0.3));
        assert!(emissive_verts.iter().any(|v| v.pos[0] < -0.3));
        assert!(emissive_verts.iter().all(|v| v.wind_and_role[1] == ROLE_FIXED));
    }

    #[test]
    fn vfx_meshes_are_valid() {
        let tracer = build_tracer_mesh();
        assert_valid_mesh("tracer", &tracer);
        let mut max_r = 0.0_f32;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for v in &tracer.vertices {
            let r = (v.pos[0] * v.pos[0] + v.pos[1] * v.pos[1]).sqrt();
            max_r = max_r.max(r);
            min_z = min_z.min(v.pos[2]);
            max_z = max_z.max(v.pos[2]);
        }
        assert!((max_r - 0.18).abs() < 0.01, "tracer max_r={max_r}");
        assert!(((max_z - min_z) - 1.0).abs() < 1e-3, "tracer len={}", max_z - min_z);

        let sphere = build_sphere_mesh(12, 16);
        assert_valid_mesh("sphere", &sphere);
        for v in &sphere.vertices {
            let len = Vec3::from_array(v.pos).length();
            assert!((len - 1.0).abs() < 1e-3, "sphere vertex radius={len}");
        }
        // Check outward triangle winding on sphere.
        for tri in sphere.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(sphere.vertices[tri[0] as usize].pos);
            let p1 = Vec3::from_array(sphere.vertices[tri[1] as usize].pos);
            let p2 = Vec3::from_array(sphere.vertices[tri[2] as usize].pos);
            let n = (p1 - p0).cross(p2 - p0);
            let center = p0 + p1 + p2;
            assert!(n.dot(center) > 0.0, "inward winding on sphere triangle {tri:?}");
        }

        let ring = build_ring_mesh(0.85, 1.0, 24);
        assert_valid_mesh("ring", &ring);
        for tri in ring.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(ring.vertices[tri[0] as usize].pos);
            let p1 = Vec3::from_array(ring.vertices[tri[1] as usize].pos);
            let p2 = Vec3::from_array(ring.vertices[tri[2] as usize].pos);
            let n = (p1 - p0).cross(p2 - p0);
            assert!(n.y > 0.0, "ring triangle should face +Y, got normal {n:?}");
        }
    }
}
