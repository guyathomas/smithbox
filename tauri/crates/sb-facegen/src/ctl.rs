use crate::util::{check_length, count, has_start, len32, product, read_label, read_start, write_label};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

const MAGIC: &str = "FRCTL001";

/// The races of a FaceGen model, in file order.
pub const RACE_NAMES: [&str; 5] = ["All", "Afro", "Asia", "Eind", "Euro"];

/// FaceGen controls: the named sliders of a FaceGen model, as directions in the space of the EGM and EGT mode
/// coefficients, and the age, gender and caricature statistics of each race. Every FromSoftware game with FaceGen has
/// the same file, si.ctl. Extension: .ctl (.ctlbe big-endian)
///
/// The layout after the linear controls follows FaceSouls (github.com/lexlayer93/FaceSouls), MIT licence,
/// Copyright (c) lexlayer93.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ctl {
    pub big_endian: bool,
    /// Must match the basis version of the EGM.
    pub geometry_basis_version: u32,
    /// Must match the basis version of the EGT.
    pub texture_basis_version: u32,
    /// GS: the number of symmetric geometry modes, and the length of their coefficient vectors.
    pub geometry_symmetric_modes: i32,
    /// GA
    pub geometry_asymmetric_modes: i32,
    /// TS
    pub texture_symmetric_modes: i32,
    /// TA
    pub texture_asymmetric_modes: i32,
    /// The shape sliders (61). FaceParam has the value of control n in faceGeoDataNN.
    pub geometry_symmetric_controls: Vec<LinearControl>,
    pub geometry_asymmetric_controls: Vec<LinearControl>,
    /// The texture sliders (36). FaceParam has the value of control n in faceTexDataNN.
    pub texture_symmetric_controls: Vec<LinearControl>,
    pub texture_asymmetric_controls: Vec<LinearControl>,
    /// One for each of [`RACE_NAMES`].
    pub races: Vec<Race>,
}

/// A named slider. Its value is the dot product of its coefficients with those of the modes. The vectors have unit
/// length, so setting the value q moves the face by (q - current) * coefficients.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LinearControl {
    pub coefficients: Vec<f32>,
    pub label: String,
}

/// Age or gender: value = offset + coefficients * modes, for geometry and texture separately.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OffsetControl {
    pub geometry_coefficients: Vec<f32>,
    pub geometry_offset: f32,
    pub texture_coefficients: Vec<f32>,
    pub texture_offset: f32,
}

/// How far a face looks like another race: offset + geometry * modes + texture * modes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RaceMorph {
    /// The race this morph moves towards. Not stored: the order gives it.
    pub target_race: String,
    pub geometry_coefficients: Vec<f32>,
    pub texture_coefficients: Vec<f32>,
    pub offset: f32,
}

/// The controls of a race, and what caricature is measured against: the mean face and the density (whitening) matrices,
/// row by row.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Race {
    /// Not stored: the order gives it.
    pub name: String,
    pub age: OffsetControl,
    pub gender: OffsetControl,
    /// One towards each other race, in the order of [`RACE_NAMES`].
    pub morphs: Vec<RaceMorph>,
    /// GS values.
    pub geometry_mean: Vec<f32>,
    /// TS values.
    pub texture_mean: Vec<f32>,
    /// (GS + TS)² values.
    pub combined_density: Vec<f32>,
    /// GS² values.
    pub geometry_density: Vec<f32>,
    /// TS² values.
    pub texture_density: Vec<f32>,
}

/// The number of symmetric geometry and texture modes.
#[derive(Clone, Copy)]
struct Modes {
    gs: i32,
    ts: i32,
}

impl Modes {
    fn sum(self) -> Result<i32> {
        self.gs.checked_add(self.ts).ok_or_else(|| Error::invalid_data("The model has too many modes."))
    }
}

fn read_floats(br: &mut Reader, counts: &[i32]) -> Result<Vec<f32>> {
    br.read_f32s(product(counts)?)
}

fn write_floats(bw: &mut Writer, values: &[f32], counts: &[i32], what: &str) -> Result<()> {
    check_length(&format!("CTL {what}"), product(counts)? as i64, values)?;
    bw.write_f32s(values);
    Ok(())
}

fn read_controls(br: &mut Reader, dimension: i32) -> Result<Vec<LinearControl>> {
    let count = count(br.read_i32()?)?;
    let read = |_| Ok(LinearControl { coefficients: read_floats(br, &[dimension])?, label: read_label(br)? });
    (0..count).map(read).collect()
}

fn write_controls(bw: &mut Writer, controls: &[LinearControl], dimension: i32) -> Result<()> {
    bw.write_i32(len32(controls)?);
    for control in controls {
        let what = format!("coefficients of {}", control.label);
        write_floats(bw, &control.coefficients, &[dimension], &what)?;
        write_label(bw, &control.label, false)?;
    }
    Ok(())
}

impl OffsetControl {
    fn read(br: &mut Reader, Modes { gs, ts }: Modes) -> Result<Self> {
        Ok(Self {
            geometry_coefficients: read_floats(br, &[gs])?,
            geometry_offset: br.read_f32()?,
            texture_coefficients: read_floats(br, &[ts])?,
            texture_offset: br.read_f32()?,
        })
    }

    fn write(&self, bw: &mut Writer, Modes { gs, ts }: Modes) -> Result<()> {
        write_floats(bw, &self.geometry_coefficients, &[gs], "age/gender geometry coefficients")?;
        bw.write_f32(self.geometry_offset);
        write_floats(bw, &self.texture_coefficients, &[ts], "age/gender texture coefficients")?;
        bw.write_f32(self.texture_offset);
        Ok(())
    }
}

impl RaceMorph {
    fn read(br: &mut Reader, target: &str, Modes { gs, ts }: Modes) -> Result<Self> {
        Ok(Self {
            target_race: target.to_owned(),
            geometry_coefficients: read_floats(br, &[gs])?,
            texture_coefficients: read_floats(br, &[ts])?,
            offset: br.read_f32()?,
        })
    }

    fn write(&self, bw: &mut Writer, Modes { gs, ts }: Modes) -> Result<()> {
        write_floats(bw, &self.geometry_coefficients, &[gs], "race morph geometry coefficients")?;
        write_floats(bw, &self.texture_coefficients, &[ts], "race morph texture coefficients")?;
        bw.write_f32(self.offset);
        Ok(())
    }
}

impl Ctl {
    /// The race the character creators use.
    pub fn all_races(&self) -> Option<&Race> {
        self.races.first()
    }

    fn modes(&self) -> Modes {
        Modes { gs: self.geometry_symmetric_modes, ts: self.texture_symmetric_modes }
    }
}

impl SoulsFile for Ctl {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_start(br, MAGIC, 32)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        // Offset 8 has a basis version, which is a hash, so the byte order is taken from GS
        let mut ctl = Self { big_endian: read_start(br, MAGIC, 16)?, ..Self::default() };
        ctl.geometry_basis_version = br.read_u32()?;
        ctl.texture_basis_version = br.read_u32()?;
        ctl.geometry_symmetric_modes = br.read_i32()?;
        ctl.geometry_asymmetric_modes = br.read_i32()?;
        ctl.texture_symmetric_modes = br.read_i32()?;
        ctl.texture_asymmetric_modes = br.read_i32()?;

        ctl.geometry_symmetric_controls = read_controls(br, ctl.geometry_symmetric_modes)?;
        ctl.geometry_asymmetric_controls = read_controls(br, ctl.geometry_asymmetric_modes)?;
        ctl.texture_symmetric_controls = read_controls(br, ctl.texture_symmetric_modes)?;
        ctl.texture_asymmetric_controls = read_controls(br, ctl.texture_asymmetric_modes)?;

        let modes @ Modes { gs, ts } = ctl.modes();
        let sum = modes.sum()?;
        for name in RACE_NAMES {
            ctl.races.push(Race {
                name: name.to_owned(),
                age: OffsetControl::read(br, modes)?,
                gender: OffsetControl::read(br, modes)?,
                ..Race::default()
            });
        }
        for race in &mut ctl.races {
            let targets = RACE_NAMES.iter().filter(|&&target| target != race.name);
            race.morphs = targets.map(|target| RaceMorph::read(br, target, modes)).collect::<Result<_>>()?;
        }
        for race in &mut ctl.races {
            race.geometry_mean = read_floats(br, &[gs])?;
            race.texture_mean = read_floats(br, &[ts])?;
            race.combined_density = read_floats(br, &[sum, sum])?;
            race.geometry_density = read_floats(br, &[gs, gs])?;
            race.texture_density = read_floats(br, &[ts, ts])?;
        }
        Ok(ctl)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        let modes @ Modes { gs, ts } = self.modes();
        let sum = modes.sum()?;
        check_length("CTL races", RACE_NAMES.len() as i64, &self.races)?;

        bw.write_ascii(MAGIC, false);
        bw.write_u32(self.geometry_basis_version);
        bw.write_u32(self.texture_basis_version);
        bw.write_i32(gs);
        bw.write_i32(self.geometry_asymmetric_modes);
        bw.write_i32(ts);
        bw.write_i32(self.texture_asymmetric_modes);

        write_controls(bw, &self.geometry_symmetric_controls, gs)?;
        write_controls(bw, &self.geometry_asymmetric_controls, self.geometry_asymmetric_modes)?;
        write_controls(bw, &self.texture_symmetric_controls, ts)?;
        write_controls(bw, &self.texture_asymmetric_controls, self.texture_asymmetric_modes)?;

        for race in &self.races {
            race.age.write(bw, modes)?;
            race.gender.write(bw, modes)?;
        }
        for race in &self.races {
            check_length(&format!("CTL morphs of race {}", race.name), RACE_NAMES.len() as i64 - 1, &race.morphs)?;
            for morph in &race.morphs {
                morph.write(bw, modes)?;
            }
        }
        for race in &self.races {
            write_floats(bw, &race.geometry_mean, &[gs], "geometry mean")?;
            write_floats(bw, &race.texture_mean, &[ts], "texture mean")?;
            write_floats(bw, &race.combined_density, &[sum, sum], "combined density")?;
            write_floats(bw, &race.geometry_density, &[gs, gs], "geometry density")?;
            write_floats(bw, &race.texture_density, &[ts, ts], "texture density")?;
        }
        Ok(())
    }
}
