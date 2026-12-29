use super::{Active, CharacterScaleRequest, Contents, Rename};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_resources::animation_data::{
    find_character_binders, is_animation_file, skeleton_id, GameBinder, SkeletonData, COMPENDIUM_ID,
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Kind {
    Models,
    Animations,
    Behavior,
    Script,
    Sound,
    Effects,
}

pub struct File {
    pub path: VfsPath,
    pub target: VfsPath,
    pub kind: Kind,
    pub rename: Option<Rename>,
    pub contents: Contents,
    digest: [u8; 32],
    local: bool,
}

impl File {
    pub fn needed(&self, r: &CharacterScaleRequest) -> bool {
        let c = &self.contents;
        self.rename.is_some()
            || r.models && c.models != 0
            || r.clips && c.clips != 0
            || (r.skeleton || r.clips) && c.skeleton
            || r.behavior && c.behavior != 0
            || r.time_acts && c.time_acts != 0
            || r.ragdoll && c.physics != 0
            || r.cloth && c.cloth != 0
    }
    fn stale(&self) -> AppError {
        AppError::conflict(format!(
            "{} or {} changed while scaling. Review the character again.",
            self.path, self.target
        ))
    }
    pub fn read(&self, files: &ProjectFiles) -> Result<Arc<[u8]>> {
        let data = files.fs().read(&self.path)?;
        if Sha256::digest(&data).as_slice() != self.digest {
            return Err(self.stale());
        }
        Ok(data)
    }
    pub fn validate(&self, files: &ProjectFiles) -> Result<()> {
        if self.rename.is_some() && files.fs().exists(&self.target) {
            return Err(self.stale());
        }
        match files.project().try_read(&self.path)? {
            Some(bytes) if self.local && Sha256::digest(&bytes).as_slice() == self.digest => Ok(()),
            None if !self.local => Ok(()),
            _ => Err(self.stale()),
        }
    }
}

#[derive(Default)]
pub struct Member {
    pub model: bool,
    pub physics: bool,
    pub cloth: bool,
    pub behavior: bool,
    pub project: bool,
    pub clip: bool,
    pub time_act: bool,
}

pub fn member(game: ProjectType, kind: Kind, id: i32, name: &str) -> Member {
    let name = name.replace('\\', "/").to_ascii_lowercase();
    let leaf = name.rsplit('/').next().unwrap_or_default();
    let in_folder = |folder: &str| name.contains(folder);
    let character = in_folder("/characters/");
    let hkx = leaf.ends_with(".hkx");
    let mut result = Member {
        project: hkx && (character || in_folder("/behaviors/") || in_folder("/export/")),
        time_act: leaf.ends_with(".tae"),
        ..Default::default()
    };
    match kind {
        Kind::Models => {
            result.model = leaf.contains(".flver");
            result.physics = id / 100 == 3 && hkx;
            result.cloth = leaf.ends_with("_c.hkx") || leaf.ends_with("_cloth.hkx");
        }
        Kind::Animations | Kind::Behavior => {
            result.clip = kind == Kind::Animations && is_animation_file(game, id, &name);
            result.behavior = character && (hkx || leaf.ends_with(".hkt"));
        }
        _ => {}
    }
    result
}

fn skeleton(active: &Active, path: Option<&VfsPath>) -> Result<Option<SkeletonData>> {
    let Some(path) = path else { return Ok(None) };
    let bytes = active.source.model.files.fs().read(path)?;
    let binder = GameBinder::open(active.source.game(), bytes.to_vec(), &active.reading.options())?;
    let id = skeleton_id(binder.files().iter().map(|f| f.id));
    let Some(header) = binder.file(id) else { return Ok(None) };
    let types = binder
        .file(COMPENDIUM_ID)
        .map(|c| -> Result<_> { Ok(active.animation.compendium(&binder.read_file(c)?)?) })
        .transpose()?;
    Ok(active.animation.skeleton(&binder.read_file(header)?, types.as_ref())?)
}

fn inventory(active: &Active, kind: Kind, bytes: &[u8], total: &mut Contents) -> Result<Contents> {
    let mut contents = Contents::default();
    if !matches!(kind, Kind::Models | Kind::Animations | Kind::Behavior) {
        return Ok(contents);
    }
    let binder = GameBinder::open(active.source.game(), bytes.to_vec(), &active.reading.options())?;
    let skeleton = skeleton_id(binder.files().iter().map(|f| f.id));
    for file in binder.files() {
        let item = member(active.source.game(), kind, file.id, file.name.as_deref().unwrap_or_default());
        contents.skeleton |= kind == Kind::Animations && file.id == skeleton;
        contents.models += usize::from(item.model);
        contents.clips += usize::from(item.clip);
        contents.behavior += usize::from(item.behavior);
        contents.cloth += usize::from(item.cloth);
        contents.physics += usize::from(item.physics);
        contents.time_acts += usize::from(kind != Kind::Models && item.time_act);
    }
    total.models += contents.models;
    total.clips += contents.clips;
    total.behavior += contents.behavior;
    total.cloth += contents.cloth;
    total.physics += contents.physics;
    total.time_acts += contents.time_acts;
    total.skeleton |= contents.skeleton;
    Ok(contents)
}

pub(super) fn collect(
    cx: &TaskContext,
    active: &Active,
    character: &str,
    animations: &str,
    total: &mut Contents,
    token: &mut Sha256,
) -> Result<Vec<File>> {
    let source = &active.character;
    let copy = source != character;
    let files = &active.source.model.files;
    let fs = files.fs();
    let model = active.model.path.clone();
    let own = find_character_binders(fs, &model, source)?;
    let anibnds = if animations == source {
        own
    } else {
        let path = VfsPath::new(&format!("/chr/{animations}.chrbnd.dcx"))?;
        let others = find_character_binders(fs, &path, animations)?;
        if others.is_empty() {
            return Err(AppError::refused((active.source.text)("CHRSCALE_Copy_No_Borrowed", &[animations])));
        }
        if let Some(own) = skeleton(active, own.first())? {
            let names = Rename::new(source, animations)?;
            if !skeleton(active, others.first())?.is_some_and(|other| names.same_bones(&own, &other)) {
                return Err(AppError::refused((active.source.text)(
                    "CHRSCALE_Copy_Rig_Differs",
                    &[source, animations],
                )));
            }
        }
        others
    };
    let mut paths = vec![(model, Kind::Models, source.as_str())];
    paths.extend(anibnds.into_iter().map(|path| (path, Kind::Animations, animations)));
    let behavior = VfsPath::new(&format!("/chr/{source}.behbnd.dcx"))?;
    if fs.exists(&behavior) {
        paths.push((behavior, Kind::Behavior, source));
    }
    if copy {
        for id in [source.as_str(), animations] {
            let script = VfsPath::new(&format!("/action/script/{id}.hks"))?;
            if fs.exists(&script) {
                paths.push((script, Kind::Script, id));
                break;
            }
        }
        for name in [
            format!("/cs_{source}.bnk"),
            format!("/sd/cs_{source}.bnk"),
            format!("/sfx/sfxbnd_{source}.ffxbnd.dcx"),
            format!("/sound/sprj_{source}.fev"),
            format!("/sound/sprj_{source}.fsb"),
            format!("/sound/sprj_{source}.itl"),
        ] {
            let path = VfsPath::new(&name)?;
            if fs.exists(&path) {
                paths.push((path, if name.starts_with("/sfx/") { Kind::Effects } else { Kind::Sound }, source));
            }
        }
    }
    let mut targets = BTreeSet::new();
    let mut plan = vec![];
    for (i, (path, kind, id)) in paths.into_iter().enumerate() {
        cx.check()?;
        cx.message(format!("Scanning {path}"));
        let rename = copy.then(|| Rename::new(id, character)).transpose()?;
        let target = if let Some(rename) = &rename { VfsPath::new(&rename.text(path.as_str()))? } else { path.clone() };
        if !targets.insert(target.clone()) || copy && fs.exists(&target) {
            return Err(AppError::conflict(format!("The destination {target} already exists.")));
        }
        let bytes = fs.read(&path)?;
        let digest = Sha256::digest(&bytes);
        token.update(i.to_le_bytes());
        token.update(path.key().as_bytes());
        token.update(target.key().as_bytes());
        token.update(digest);
        let local = files.project().exists(&path);
        token.update([u8::from(local)]);
        let contents = inventory(active, kind, &bytes, total)?;
        plan.push(File { path, target, kind, rename, contents, digest: digest.into(), local });
    }
    Ok(plan)
}
