//! Groups of bones with a name, which are selected at once. They are in `Selections.json` beside the work on the clips, by the names
//! of the bones, and the C# program uses the same file. Without it there are those that the names of the bones suggest.

use sb_contract::event::ViewChange;
use sb_contract::{AppError, Project, Registry, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::WriteOptions;
use sb_resources::animation_data::SkeletonData;
use sb_settings::settings::json;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bones::select_all;
use super::{bones_by_name, emit, selected_bones};
use crate::bank::opened;
use crate::work::WorkFolder;

pub(super) fn register(r: &mut Registry) {
    r.query("animation/bone-sets", |project, (): ()| bone_sets(project));
    r.edit("animation/bone-sets/select", select);
    r.edit("animation/bone-sets/edit", edit);
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct BoneSet {
    pub name: String,
    /// Those that the skeleton has, by their places in it.
    pub bones: Vec<i32>,
    /// All of them.
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct SelectBoneSet {
    /// Its place in the list.
    set: usize,
    /// To the bones that are selected.
    add: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
enum BoneSetEdit {
    /// With the selected bones.
    Add {
        name: String,
    },
    /// Gives it the selected bones.
    Update {
        set: usize,
    },
    Rename {
        set: usize,
        name: String,
    },
    Remove {
        set: usize,
    },
    /// Those that the names of the bones suggest, in place of all.
    Reset,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all(serialize = "PascalCase", deserialize = "PascalCase"), default)]
struct SetsFile {
    version: i32,
    sets: Vec<StoredSet>,
}

impl Default for SetsFile {
    fn default() -> Self {
        Self { version: 1, sets: Vec::new() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all(serialize = "PascalCase", deserialize = "PascalCase"), default)]
struct StoredSet {
    name: String,
    bones: Vec<String>,
}

/// The sets of the open character.
pub fn bone_sets(project: &Project) -> Result<Vec<BoneSet>> {
    let open = opened(project)?;
    let by_name = bones_by_name(open.character.skeleton());
    let set = |set: StoredSet| BoneSet {
        name: set.name,
        bones: set.bones.iter().filter_map(|name| by_name.get(name.as_str()).copied()).collect(),
        names: set.bones,
    };
    Ok(read(project)?.into_iter().map(set).collect())
}

fn read(project: &Project) -> Result<Vec<StoredSet>> {
    let open = opened(project)?;
    let words = &open.character.format.words;
    let path = WorkFolder::new(&open.character.set)?.path().join("Selections.json")?;
    let files = &project.parts.get::<ProjectModel>()?.files;
    let read = || match files.project().try_read(&path)? {
        Some(data) => json::from_str::<Option<SetsFile>>(&json::decode(&data)),
        None => Ok(None),
    };
    let file = read().unwrap_or_else(|error| {
        tracing::warn!(details = %error, "{}", words.format("ANIM_Sets_Read_Failed", &[&path.as_str()]));
        None
    });
    let mut sets = match file {
        Some(file) => file.sets,
        None => suggested(open.character.skeleton(), words),
    };
    sets.retain(|set| !set.name.is_empty());
    Ok(sets)
}

fn write(project: &Project, sets: Vec<StoredSet>) -> Result<()> {
    let open = opened(project)?;
    let path = WorkFolder::new(&open.character.set)?.path().join("Selections.json")?;
    let write = || {
        let text = json::to_string(&SetsFile { sets, ..SetsFile::default() }, json::Encoder::Default)?;
        project.parts.get::<ProjectModel>()?.files.write(&path, text.as_bytes(), &WriteOptions::NO_COPIES)
    };
    write().map_err(|error| {
        let message = open.character.format.words.format("ANIM_Sets_Write_Failed", &[&path.as_str()]);
        AppError { message, ..error.clone().with_details(error.to_string()) }
    })
}

/// The first bone becomes the main one.
fn select(project: &mut Project, args: SelectBoneSet) -> Result<()> {
    let sets = bone_sets(project)?;
    let set = sets.get(args.set).ok_or_else(|| AppError::not_found("The set isn't there any more"))?;
    select_all(project, set.bones.iter().rev().copied(), args.add)
}

/// Not a step: undo is for the clips.
fn edit(project: &mut Project, edit: BoneSetEdit) -> Result<()> {
    project.take_back()?;
    let mut sets = read(project)?;
    let open = opened(project)?;
    let skeleton = open.character.skeleton();
    let bones = || -> Result<Vec<String>> {
        let bones = selected_bones(project).into_iter().filter_map(|bone| usize::try_from(bone).ok());
        let names: Vec<_> = bones.map(|bone| skeleton.bones[bone].name.to_string()).collect();
        if names.is_empty() {
            return Err(AppError::invalid("No bones are selected"));
        }
        Ok(names)
    };
    let gone = || AppError::not_found("The set isn't there any more");
    let named = |name: String| {
        let name = name.trim().to_owned();
        (!name.is_empty()).then_some(name).ok_or_else(|| AppError::invalid("A set needs a name"))
    };
    match edit {
        BoneSetEdit::Add { name } => sets.push(StoredSet { name: named(name)?, bones: bones()? }),
        BoneSetEdit::Update { set } => sets.get_mut(set).ok_or_else(gone)?.bones = bones()?,
        BoneSetEdit::Rename { set, name } => sets.get_mut(set).ok_or_else(gone)?.name = named(name)?,
        BoneSetEdit::Remove { set } if set < sets.len() => drop(sets.remove(set)),
        BoneSetEdit::Remove { .. } => return Err(gone()),
        BoneSetEdit::Reset => sets = suggested(skeleton, &open.character.format.words),
    }
    write(project, sets)?;
    emit(project, ViewChange::Filter);
    Ok(())
}

/// Case, spaces and underscores don't count.
fn plain(name: &str) -> String {
    name.replace([' ', '_'], "").to_lowercase()
}

fn suggested(skeleton: &SkeletonData, words: &Localization) -> Vec<StoredSet> {
    let bones: Vec<_> = skeleton.bones.iter().map(|bone| (plain(&bone.name), bone.name.to_string())).collect();
    let named = |names: &[&str]| -> Vec<String> {
        let find = |name: &&str| bones.iter().find(|bone| bone.0 == plain(name)).map(|bone| bone.1.clone());
        names.iter().filter_map(find).collect()
    };
    let starting = |start: &str| -> Vec<String> {
        bones.iter().filter(|bone| bone.0.starts_with(start)).map(|bone| bone.1.clone()).collect()
    };
    let sets = [
        ("Spine", starting("spine")),
        ("Head", named(&["Neck", "Neck1", "Head"])),
        ("Left_Arm", named(&["L_Clavicle", "L_UpperArm", "L_Forearm", "L_Hand"])),
        ("Right_Arm", named(&["R_Clavicle", "R_UpperArm", "R_Forearm", "R_Hand"])),
        ("Left_Leg", named(&["L_Thigh", "L_Calf", "L_Foot", "L_Toe0"])),
        ("Right_Leg", named(&["R_Thigh", "R_Calf", "R_Foot", "R_Toe0"])),
        ("Left_Fingers", starting("lfinger")),
        ("Right_Fingers", starting("rfinger")),
    ];
    let set = |(key, bones): (&str, Vec<String>)| StoredSet {
        name: words.get(&format!("ANIM_Sets_Default_{key}")).to_owned(),
        bones,
    };
    sets.into_iter().filter(|(_, bones)| !bones.is_empty()).map(set).collect()
}
