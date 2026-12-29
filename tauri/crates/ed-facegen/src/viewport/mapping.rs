//! The three arrangements of FaceGen meshes on disk. Modern parts carry
//! their own EGM and map. DS1 shares its maps by TRI name. The Demon's
//! Souls head has no map, and has to match vertices by rest position.
use std::collections::HashMap;
use std::sync::Arc;

use ed_preview::composition::{FaceGenFiles, BUNDLE_HEAD, SHARED_HEAD};
use sb_assets::flver::Vertex;
use sb_containers::{is_file, unwrap_dcx, Bnd3Reader, Bnd4, Bnd4Reader, ReadOptions};
use sb_facegen::{Egm, F2tr, Tri};
use sb_io::{SoulsFile, Vector3};
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use sb_render::flver_model::ModelData;
use sb_resources::animation_data::GameBinder;

pub struct Entry {
    pub egm: Option<Arc<Egm>>,
    pub indices: Vec<i16>,
}

pub fn read(
    project: &ProjectModel,
    files: &FaceGenFiles,
    options: &ReadOptions,
    name: &str,
    path: Option<&VfsPath>,
    data: &ModelData,
) -> Result<Vec<Entry>, String> {
    if name.eq_ignore_ascii_case(BUNDLE_HEAD) {
        return bundle(files, data).map_err(|e| e.to_string());
    }
    let Some(path) = path else { return Ok(vec![]) };
    let Some(raw) = project.files.fs().try_read(path).map_err(|e| e.to_string())? else { return Ok(vec![]) };
    part(&raw, options, files, name).map_err(|e| e.to_string())
}

fn part(raw: &[u8], options: &ReadOptions, files: &FaceGenFiles, name: &str) -> sb_io::Result<Vec<Entry>> {
    let data = unwrap_dcx(raw, options)?.0.into_owned();
    let binder = match is_file::<Bnd4>(&data, options) {
        true => GameBinder::Bnd4(Bnd4Reader::new(data, options)?),
        false => GameBinder::Bnd3(Bnd3Reader::new(data, options)?),
    };
    let ending = |suffix: &str| {
        binder.files().iter().find(|f| f.name.as_ref().is_some_and(|n| n.to_ascii_lowercase().ends_with(suffix)))
    };
    let (egm, map) = (ending(".egm"), ending(".flver2tri"));
    if let (Some(egm), Some(map)) = (egm, map) {
        let egm = Arc::new(Egm::from_bytes(&binder.read_file(egm)?)?);
        let map = F2tr::from_bytes(&binder.read_file(map)?)?;
        Ok(map.entries.into_iter().map(|m| Entry { egm: Some(egm.clone()), indices: m.indices }).collect())
    } else if egm.is_none() && map.is_none() && name.eq_ignore_ascii_case(SHARED_HEAD) {
        shared(files)
    } else {
        Ok(Vec::new())
    }
}

fn shared(files: &FaceGenFiles) -> sb_io::Result<Vec<Entry>> {
    let Some(raw) = files.file("face.flver2tri") else { return Ok(Vec::new()) };
    let mut modes = HashMap::<String, Option<Arc<Egm>>>::new();
    let mut entries = Vec::new();
    for mesh in F2tr::from_bytes(&raw)?.entries {
        let file = mesh.name.rsplit(['/', '\\']).next().unwrap_or_default();
        let stem = file.rsplit_once('.').map_or(file, |p| p.0).to_ascii_lowercase();
        let egm = match modes.get(&stem) {
            Some(loaded) => loaded.clone(),
            None => {
                let bytes = files.file(&format!("{stem}.egm")).or_else(|| files.file(&format!("{stem}.egmbe")));
                let loaded = bytes.map(|b| Egm::from_bytes(&b).map(Arc::new)).transpose()?;
                modes.insert(stem, loaded.clone());
                loaded
            }
        };
        entries.push(Entry { egm, indices: mesh.indices });
    }
    Ok(entries)
}

fn bundle(files: &FaceGenFiles, data: &ModelData) -> sb_io::Result<Vec<Entry>> {
    let Some(tri) = files.file("face.tri").or_else(|| files.file("face.tribe")) else { return Ok(Vec::new()) };
    let Some(egm) = files.file("face.egm").or_else(|| files.file("face.egmbe")) else { return Ok(Vec::new()) };
    let tri = Tri::from_bytes(&tri)?;
    let egm = Arc::new(Egm::from_bytes(&egm)?);
    let count = tri.vertices.len().min(egm.vertex_count as usize);
    let grid = Grid::new(&tri.vertices[..count]);
    let entry = |vertices: &[Vertex]| Entry {
        indices: vertices.iter().map(|v| grid.find(v.position)).collect(),
        egm: Some(egm.clone()),
    };
    Ok(match data {
        ModelData::Flver0(model) => model.meshes.iter().map(|mesh| entry(&mesh.vertices)).collect(),
        ModelData::Flver2(model) => model.meshes.iter().map(|mesh| entry(&mesh.vertices)).collect(),
    })
}

struct Grid(HashMap<[i32; 3], Vec<(Vector3, i16)>>);
impl Grid {
    fn cell(p: Vector3) -> [i32; 3] {
        [p.x, p.y, p.z].map(|c| (c / 0.001).floor() as i32)
    }
    fn new(points: &[Vector3]) -> Self {
        let mut grid = Self(HashMap::new());
        for (index, &p) in points.iter().enumerate().take(i16::MAX as usize + 1) {
            let p = Vector3::new(p.x, p.y, -p.z);
            grid.0.entry(Self::cell(p)).or_default().push((p, index as i16));
        }
        grid
    }
    fn find(&self, p: Vector3) -> i16 {
        let mut best = 1e-4;
        let mut found = -1;
        let [cx, cy, cz] = Self::cell(p);
        let near = |c: i32| c.saturating_sub(1)..=c.saturating_add(1);
        for x in near(cx) {
            for y in near(cy) {
                for z in near(cz) {
                    if let Some(points) = self.0.get(&[x, y, z]) {
                        for &(q, i) in points {
                            let d = p.distance(q);
                            if d < best {
                                best = d;
                                found = i
                            }
                        }
                    }
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundle_head_matches_closest_across_cells_and_flips_depth() {
        let p = Vector3::new;
        let grid = Grid::new(&[p(0.00094, 0., 0.1), p(0.00099, 0., 0.1)]);
        assert_eq!(grid.find(p(0.00101, 0., -0.1)), 1);
        assert_eq!(grid.find(p(0.00111, 0., -0.1)), -1);
        assert_eq!(grid.find(p(0.00094, 0., 0.1)), -1);
    }
}
