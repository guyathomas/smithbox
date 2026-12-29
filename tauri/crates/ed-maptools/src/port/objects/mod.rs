//! Object and asset conversions share the same allocator and validation.
//! AEG file names are lower case on disk. The game uses upper case in binders
//! and MSB model links.
mod legacy;
mod modern;

use super::{
    game::Game,
    manifest::Manifest,
    params::{Rows, Target},
    stage::Stage,
};
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::SoulsFile;
use std::collections::BTreeMap;

pub struct Objects<'a> {
    pub input: &'a Game,
    pub output: &'a Game,
    pub stage: &'a mut Stage,
    pub manifest: &'a mut Manifest,
    pub rows: &'a mut Rows,
    pub target: &'a Target,
}
pub type Names = BTreeMap<String, String>;

fn basename(s: &str) -> &str {
    s.rsplit(['/', '\\']).next().unwrap_or_default()
}

pub fn replace(name: &str, source: &str, target: &str) -> String {
    if source.is_empty() {
        return name.to_owned();
    }
    let mut result = String::new();
    let mut at = 0;
    for (i, matched) in name.to_ascii_lowercase().match_indices(&source.to_ascii_lowercase()) {
        result.push_str(&name[at..i]);
        result.push_str(target);
        at = i + matched.len();
    }
    result.push_str(&name[at..]);
    result
}

fn path(asset: &str, kind: &str) -> String {
    let lower = asset.to_ascii_lowercase();
    format!("/asset/aeg/{}/{lower}{kind}", &lower[..6])
}

impl Objects<'_> {
    fn save(
        &mut self,
        cx: &TaskContext,
        path: &str,
        template: &Bnd4,
        files: Vec<BinderFile>,
        compression: DcxType,
    ) -> Result<()> {
        let binder = Bnd4 { files, ..template.clone() };
        let bytes = self.output.pack(cx, binder.to_bytes()?, compression)?;
        let (back, _) = self.output.decode::<Bnd4>(&bytes)?;
        if back.files.len() != binder.files.len()
            || back.files.iter().zip(&binder.files).any(|(a, b)| a.name != b.name || a.id != b.id || a.bytes != b.bytes)
        {
            return Err(AppError::invalid(format!("Asset binder readback failed for {path}.")));
        }
        if path.ends_with(".geomhkxbnd.dcx") {
            self.stage.havok(path, &back.files)?;
        }
        self.stage.put(self.output, path, bytes)
    }
}
