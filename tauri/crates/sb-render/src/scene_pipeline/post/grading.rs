//! The map's sixteen-point RGB cubes. An atlas stores red along X, green along Y within each
//! blue slice, and one vertical strip per source. Source numbers can repeat across maps.
use std::sync::Arc;

use sb_assets::tpf::Tpf;
use sb_containers::{dcx, ReadOptions};
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

use super::super::{ColorGrading, LightingProfile, LutFiles};

pub(super) const SIDE: usize = 16;
pub(super) const HEIGHT: usize = SIDE * SIDE;
const BYTES: usize = SIDE * HEIGHT * 4;
const DDS_HEADER: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorGradingLuts {
    entries: Vec<(String, i32)>,
    atlas: Vec<u8>,
}

/// The two resolved slots used at one time of day. The atlas is shared by every map in a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GradingSlots {
    pub luts: Arc<ColorGradingLuts>,
    pub slots: [u32; 2],
}

fn key(name: &str) -> Option<(String, i32)> {
    let name = name.to_ascii_lowercase();
    let (area, number) = name.split_once("_cgrading")?;
    let digits = |value: &str| value.bytes().all(|byte| byte.is_ascii_digit());
    if area.len() != 6
        || !area.starts_with('m')
        || area.get(3..4)? != "_"
        || !digits(area.get(1..3)?)
        || !digits(area.get(4..)?)
        || number.len() != 4
        || !digits(number)
    {
        return None;
    }
    Some((area.to_owned(), number.parse().ok()?))
}

fn rgba(bytes: &[u8]) -> Option<&[u8]> {
    let field = |offset: usize| bytes.get(offset..offset + 4).map(|raw| u32::from_le_bytes(raw.try_into().unwrap()));
    if !bytes.starts_with(b"DDS ")
        || field(12)? != HEIGHT as u32
        || field(16)? != SIDE as u32
        || field(88)? != 32
        || field(92)? != 0xff
    {
        return None;
    }
    bytes.get(DDS_HEADER..DDS_HEADER + BYTES)
}

impl ColorGradingLuts {
    /// Load this once on a task thread. A broken texture should not hide other areas' usable tables.
    pub fn load(project: &ProjectModel, options: &ReadOptions) -> Option<Arc<Self>> {
        let profile = LightingProfile::of(project.descriptor.project_type);
        Self::load_from(
            profile.luts,
            options,
            |path| project.files.fs().try_read(path),
            |path, error| tracing::warn!("Cannot read color grading tables in {path}: {error}"),
        )
    }

    pub(super) fn load_from(
        files: LutFiles,
        options: &ReadOptions,
        mut read: impl FnMut(&VfsPath) -> sb_contract::Result<Option<Arc<[u8]>>>,
        mut failed: impl FnMut(&str, &dyn std::fmt::Display),
    ) -> Option<Arc<Self>> {
        let mut tables = vec![];
        for area in 0..100 {
            let path = VfsPath::new(&files.path(area)?).ok()?;
            let bytes = match read(&path) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => continue,
                Err(error) => {
                    failed(path.as_str(), &error);
                    continue;
                }
            };
            let data;
            let raw = if dcx::is_dcx(&bytes) {
                match dcx::decompress_with(&bytes, options) {
                    Ok((plain, _)) => {
                        data = plain;
                        data.as_slice()
                    }
                    Err(error) => {
                        failed(path.as_str(), &format_args!("cannot unpack DCX: {error}"));
                        continue;
                    }
                }
            } else {
                &bytes
            };
            let tpf = match Tpf::from_bytes_with(raw, options.ignore_asserts) {
                Ok(file) => file,
                Err(error) => {
                    failed(path.as_str(), &format_args!("cannot read TPF: {error}"));
                    continue;
                }
            };
            for entry in tpf.textures {
                let Some(key) = key(&entry.name) else { continue };
                let dds = if entry.bytes.starts_with(b"DDS ") {
                    entry.bytes
                } else {
                    match entry.headerize() {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            tracing::warn!("Cannot read color grading texture {}: {error}", entry.name);
                            continue;
                        }
                    }
                };
                if let Some(data) = rgba(&dds) {
                    tables.push((key, data.to_vec()));
                }
            }
        }
        (!tables.is_empty()).then(|| Arc::new(Self::pack(tables)))
    }

    fn pack(tables: Vec<((String, i32), Vec<u8>)>) -> Self {
        let mut entries = Vec::with_capacity(tables.len());
        let mut atlas = vec![0; tables.len() * BYTES];
        let stride = tables.len() * SIDE * 4;
        for (slot, (key, pixels)) in tables.into_iter().enumerate() {
            entries.push(key);
            for (row, source) in pixels.as_chunks::<{ SIDE * 4 }>().0.iter().enumerate() {
                let start = row * stride + slot * SIDE * 4;
                atlas[start..start + SIDE * 4].copy_from_slice(source);
            }
        }
        Self { entries, atlas }
    }

    pub fn width(&self) -> u32 {
        (self.entries.len() * SIDE) as u32
    }
    pub fn pixels(&self) -> &[u8] {
        &self.atlas
    }

    /// The owner of an exact LUT. A fallback to the other end of a blend
    /// must not make a missing id appear to be available in the editor.
    pub fn owner(&self, slot: u32, id: i32) -> Option<&str> {
        let (owner, found) = self.entries.get(slot as usize)?;
        (*found == id).then_some(owner.as_str())
    }

    pub fn find(&self, area: &str, id: i32, own_area_only: bool) -> Option<u32> {
        if id < 0 {
            return None;
        }
        let area = area.to_ascii_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, (owner, source))| *source == id && (!own_area_only || owner == &area))
            .min_by_key(|(_, (owner, _))| {
                if owner == &area {
                    0
                } else if area.get(..3).is_some_and(|prefix| owner.starts_with(prefix)) {
                    1
                } else {
                    2
                }
            })
            .map(|(index, _)| index as u32)
    }

    pub fn resolve(self: &Arc<Self>, area: &str, grade: &ColorGrading, own_area_only: bool) -> Option<GradingSlots> {
        let a = self.find(area, grade.lut_source_id, own_area_only);
        let b = self.find(area, grade.next_lut_source_id, own_area_only);
        Some(GradingSlots { luts: self.clone(), slots: [a.or(b)?, b.or(a)?] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_rows_and_prefer_exact_area_then_family_then_first() {
        let make = |owner, byte| (key(owner).unwrap(), vec![byte; BYTES]);
        let luts = Arc::new(ColorGradingLuts::pack(vec![
            make("m10_00_cgrading0001", 12),
            make("m20_01_CGrading0001", 51),
            make("m20_02_CGrading0001", 57),
        ]));
        assert_eq!(luts.find("m20_02", 1, false), Some(2));
        assert_eq!(luts.find("M20_99", 1, false), Some(1));
        assert_eq!(luts.find("m20_03", 1, true), None);
        assert_eq!(luts.find("m99_01", 1, false), Some(0));
        assert!(key("m99_01_CGrading-001").is_none());
        assert!(key("m99_01_CGrading0001.dds").is_none());
        assert_eq!(luts.width(), 48);
        for row in luts.pixels().as_chunks::<{ 48 * 4 }>().0 {
            assert_eq!([row[0], row[64], row[128]], [12, 51, 57]);
        }
        let grade = ColorGrading { lut_source_id: 11, next_lut_source_id: 1, ..Default::default() };
        assert_eq!(luts.resolve("m20_02", &grade, true).unwrap().slots, [2, 2]);
    }

    #[test]
    fn excludes_malformed_bgra_and_truncated_dds() {
        let mut dds = vec![0; DDS_HEADER + BYTES];
        dds[..4].copy_from_slice(b"DDS ");
        for (offset, field) in [(12, 256u32), (16, 16), (88, 32), (92, 0xff)] {
            dds[offset..offset + 4].copy_from_slice(&field.to_le_bytes());
        }
        assert_eq!(rgba(&dds).unwrap().len(), BYTES);
        assert!(rgba(&dds[..dds.len() - 1]).is_none());
        dds[92] = 0;
        assert!(rgba(&dds).is_none());
    }
}
