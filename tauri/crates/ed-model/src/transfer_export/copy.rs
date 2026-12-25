//! Dummies and materials out of a model, and into another (`ModelDataTransfer.cs`).

use std::collections::{HashMap, HashSet};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sb_assets::flver::flver2::{Flver2, GxItem, GxList, Material, Texture, TilingType};
use sb_assets::flver::Dummy;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_edit::Compound;
use sb_io::{Color, Vector2, Vector3};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model_core::transfer::{
    TransferDummy, TransferFile, TransferGxItem, TransferGxList, TransferMaterial, TransferTexture,
};
use crate::model_core::{ModelBank, ModelDoc, ModelObject, ObjectKind};
use crate::model_edits::{gone, AddObject};

/// What to do with a dummy whose bone the model doesn't have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelMissingBone")]
pub enum MissingBone {
    /// It isn't added.
    #[default]
    Skip,
    /// It gets neither a parent nor an attach bone in its place.
    TopLevel,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelCopyMaterials")]
pub enum MaterialMode {
    /// Each is added, with another name if its own is taken.
    #[default]
    AddRenamed,
    /// One with a name that the model has replaces the MTD, textures and GX list there.
    ReplaceSameName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelCopyOptions")]
pub struct CopyOptions {
    pub missing_bone: MissingBone,
    /// Added to the reference ID of each dummy.
    pub id_offset: i32,
    pub materials: MaterialMode,
    pub copy_gx: bool,
}

/// What a copy did, or would do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelCopyReport")]
pub struct CopyReport {
    pub dummies: usize,
    pub materials_added: usize,
    pub materials_replaced: usize,
    pub gx_lists: usize,
    /// Why dummies are left out, one text for each.
    pub skipped: Vec<String>,
    /// The bones that the dummies name and the model doesn't have.
    pub missing_bones: Vec<String>,
}

/// Objects by their places.
#[derive(Debug, Clone, Copy)]
pub struct Taken<'a> {
    pub dummies: &'a [usize],
    pub materials: &'a [usize],
}

/// `name` is that of the model. Places that the model doesn't have are left out.
pub fn extract(flver: &Flver2, taken: Taken, name: &str, game: &str) -> TransferFile {
    let bone = |index: i16| Some(flver.nodes.get(usize::try_from(index).ok()?)?.name.clone());
    let vector = |Vector3 { x, y, z }| Some(vec![x, y, z]);
    let dummy = |dummy: &Dummy| {
        let Color { a, r, g, b } = dummy.color;
        TransferDummy {
            reference_id: dummy.reference_id,
            position: vector(dummy.position),
            forward: vector(dummy.forward),
            upward: vector(dummy.upward),
            parent_bone: bone(dummy.parent_bone_index),
            attach_bone: bone(dummy.attach_bone_index),
            color: Some([a, r, g, b].map(i32::from).to_vec()),
            follow_attach_bone: dummy.follow_attach_bone,
            use_upward_vector: dummy.use_upward_vector,
            unk30: dummy.unk30,
            unk34: dummy.unk34,
        }
    };
    let texture = |texture: &Texture| TransferTexture {
        param_name: Some(texture.param_name.clone()),
        path: Some(texture.path.clone()),
        tiling_scale: Some(vec![texture.tiling_scale.x, texture.tiling_scale.y]),
        tiling_type_u: texture.tiling_type_u as i32,
        tiling_type_v: texture.tiling_type_v as i32,
        unk14: texture.unk14,
        unk18: texture.unk18,
        unk1c: texture.unk1c,
    };
    let item = |item: &GxItem| TransferGxItem {
        id: Some(item.id.clone()),
        unk04: item.unk04,
        data: Some(STANDARD.encode(&item.data)),
    };
    let gx = |list: &GxList| TransferGxList {
        terminator_id: list.terminator_id,
        terminator_length: list.terminator_length,
        items: list.items.iter().map(item).collect(),
    };
    let material = |material: &Material| TransferMaterial {
        name: Some(material.name.clone()),
        mtd: Some(material.mtd.clone()),
        textures: material.textures.iter().map(texture).collect(),
        gx: usize::try_from(material.gx_index).ok().and_then(|index| flver.gx_lists.get(index)).map(gx),
    };
    TransferFile {
        game: Some(game.to_owned()),
        source_model: Some(name.to_owned()),
        dummies: taken.dummies.iter().filter_map(|index| flver.dummies.get(*index)).map(dummy).collect(),
        materials: taken.materials.iter().filter_map(|index| flver.materials.get(*index)).map(material).collect(),
        ..TransferFile::default()
    }
}

/// Refuses numbers that no model can have, as the user can have written the file.
pub(super) fn check(file: &TransferFile, words: &Localization) -> Result<()> {
    for dummy in &file.dummies {
        let color = dummy.color.iter().flatten().take(4);
        if let Some(number) = color.copied().find(|number| u8::try_from(*number).is_err()) {
            let message = words.format("MODEL_Transfer_Wrong_Color", &[&dummy.reference_id, &number]);
            return Err(AppError::invalid(message));
        }
    }
    for material in &file.materials {
        let types = material.textures.iter().flat_map(|texture| [texture.tiling_type_u, texture.tiling_type_v]);
        for number in types {
            if tiling(number).is_none() {
                let name = material.name.as_deref().unwrap_or_default();
                let message = words.format("MODEL_Transfer_Wrong_Tiling", &[&name, &number]);
                return Err(AppError::invalid(message));
            }
        }
    }
    Ok(())
}

fn tiling(number: i32) -> Option<TilingType> {
    TilingType::try_from(u8::try_from(number).ok()?).ok()
}

/// The step that puts the data into a model, or `None` when there is nothing to add.
pub fn plan(
    project: &Project,
    doc: DocId,
    data: &TransferFile,
    options: &CopyOptions,
) -> Result<(Option<Compound>, CopyReport)> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let words = project.shared.get::<Localization>();
    let mut report = CopyReport::default();
    let mut actions: Vec<Box<dyn Action>> = Vec::new();

    // Materials refer to the lists by index, so these come first
    let (new_lists, indices) = if options.copy_gx { gx_lists(model.flver(), data) } else { <_>::default() };
    report.gx_lists = new_lists.len();
    let gx_index = |material: usize| indices.get(material).copied().flatten().unwrap_or(-1);

    let (replaced, added) = materials(model, data, options, gx_index);
    report.materials_replaced = replaced.len();
    report.materials_added = added.len();
    if !new_lists.is_empty() || !replaced.is_empty() {
        let description = Description::new(words.get("MODEL_Transfer_Header"));
        actions.push(Box::new(PutMaterials { doc, count: new_lists.len(), new_lists, replaced, description }));
    }
    for material in added {
        actions.push(Box::new(AddObject::new(project, doc, ModelObject::Material(material))?));
    }

    for dummy in dummies(model.flver(), data, options, &words, &mut report) {
        actions.push(Box::new(AddObject::new(project, doc, ModelObject::Dummy(dummy))?));
        report.dummies += 1;
    }

    if actions.is_empty() {
        return Ok((None, report));
    }
    let materials = report.materials_added + report.materials_replaced;
    let source = data.source_model.as_deref().unwrap_or("?");
    let name = words.format("MODEL_Transfer_History", &[&report.dummies, &materials, &source]);
    Ok((Some(Compound::new(Description::new(name), actions)), report))
}

/// The lists that the model doesn't have, and for each material the index that its list is going to have.
fn gx_lists(flver: &Flver2, data: &TransferFile) -> (Vec<GxList>, Vec<Option<i32>>) {
    let mut new = Vec::new();
    let index = |material: &TransferMaterial| {
        let list = gx_list(material.gx.as_ref()?)?;
        let place = flver.gx_lists.iter().chain(&new).position(|other| *other == list);
        let place = place.unwrap_or_else(|| {
            new.push(list);
            flver.gx_lists.len() + new.len() - 1
        });
        i32::try_from(place).ok()
    };
    let indices = data.materials.iter().map(index).collect();
    (new, indices)
}

/// `None` when the data of an item can't be read.
fn gx_list(source: &TransferGxList) -> Option<GxList> {
    let item = |item: &TransferGxItem| {
        let text: String = item.data.iter().flat_map(|text| text.chars()).filter(|c| !" \t\r\n".contains(*c)).collect();
        let data = STANDARD.decode(text).ok()?;
        Some(GxItem { id: item.id.clone().unwrap_or_default(), unk04: item.unk04, data })
    };
    Some(GxList {
        items: source.items.iter().map(item).collect::<Option<_>>()?,
        terminator_id: source.terminator_id,
        terminator_length: source.terminator_length,
    })
}

fn textures(source: &TransferMaterial) -> Vec<Texture> {
    let texture = |texture: &TransferTexture| Texture {
        param_name: texture.param_name.clone().unwrap_or_default(),
        path: texture.path.clone().unwrap_or_default(),
        tiling_scale: match texture.tiling_scale.as_deref() {
            Some([x, y, ..]) => Vector2::new(*x, *y),
            _ => Vector2::new(1.0, 1.0),
        },
        tiling_type_u: tiling(texture.tiling_type_u).unwrap_or(TilingType::None),
        tiling_type_v: tiling(texture.tiling_type_v).unwrap_or(TilingType::None),
        unk14: texture.unk14,
        unk18: texture.unk18,
        unk1c: texture.unk1c,
    };
    source.textures.iter().map(texture).collect()
}

/// Those to change and those to add.
fn materials(
    model: &ModelDoc,
    data: &TransferFile,
    options: &CopyOptions,
    gx_index: impl Fn(usize) -> i32,
) -> (Vec<Replaced>, Vec<Material>) {
    let there = &model.flver().materials;
    let mut names: HashSet<String> = there.iter().map(|material| material.name.clone()).collect();
    let (mut replaced, mut added) = (Vec::new(), Vec::new());
    for (index, source) in data.materials.iter().enumerate() {
        let (mtd, textures) = (source.mtd.clone().unwrap_or_default(), textures(source));
        let same = || there.iter().position(|material| Some(&material.name) == source.name.as_ref());
        if let Some(place) =
            Some(options.materials).filter(|mode| *mode == MaterialMode::ReplaceSameName).and_then(|_| same())
        {
            let object = model.objects(ObjectKind::Material)[place];
            let gx_index = options.copy_gx.then(|| gx_index(index));
            replaced.push(Replaced { object, mtd, textures, gx_index });
            continue;
        }
        let name = unique_name(&names, source.name.as_deref().unwrap_or("Material"));
        names.insert(name.clone());
        let place = (there.len() + added.len()) as i32;
        added.push(Material { name, mtd, textures, gx_index: gx_index(index), index: place });
    }
    (replaced, added)
}

fn unique_name(taken: &HashSet<String>, name: &str) -> String {
    let numbered = (1..).map(|number| format!("{name}_{number}"));
    std::iter::once(name.to_owned()).chain(numbered).find(|name| !taken.contains(name)).unwrap_or_default()
}

fn dummies(
    flver: &Flver2,
    data: &TransferFile,
    options: &CopyOptions,
    words: &Localization,
    report: &mut CopyReport,
) -> Vec<Dummy> {
    let mut bones: HashMap<&str, i16> = HashMap::new();
    for (index, node) in (0..=i16::MAX).zip(&flver.nodes) {
        bones.entry(&node.name).or_insert(index);
    }
    let parents = data.dummies.iter().map(|dummy| &dummy.parent_bone);
    for bone in parents.chain(data.dummies.iter().map(|dummy| &dummy.attach_bone)).flatten() {
        if !bones.contains_key(&bone[..]) && !report.missing_bones.contains(bone) {
            report.missing_bones.push(bone.clone());
        }
    }
    // Err has the name of one that isn't there
    let find = |bone: &Option<String>| match bone {
        None => Ok(-1),
        Some(name) => bones.get(&name[..]).copied().ok_or_else(|| name.clone()),
    };
    let vector = |numbers: &Option<Vec<f32>>| match numbers.as_deref() {
        Some([x, y, z, ..]) => Vector3::new(*x, *y, *z),
        _ => Vector3::ZERO,
    };
    let mut added = Vec::new();
    for source in &data.dummies {
        let id = i64::from(source.reference_id) + i64::from(options.id_offset);
        let Ok(reference_id) = i16::try_from(id) else {
            report.skipped.push(words.format("MODEL_Transfer_Skip_Id_Range", &[&source.reference_id, &id]));
            continue;
        };
        let (parent, attach) = (find(&source.parent_bone), find(&source.attach_bone));
        let missing = parent.as_ref().err().or(attach.as_ref().err());
        if let Some(bone) = missing.filter(|_| options.missing_bone == MissingBone::Skip) {
            report.skipped.push(words.format("MODEL_Transfer_Skip_Bone", &[&source.reference_id, bone]));
            continue;
        }
        let (parent, attach) = (parent.unwrap_or(-1), attach.unwrap_or(-1));
        let color = match source.color.as_deref() {
            Some([a, r, g, b, ..]) => {
                let [a, r, g, b] = [a, r, g, b].map(|number| u8::try_from(*number).unwrap_or(u8::MAX));
                Color { a, r, g, b }
            }
            _ => Color { a: 255, r: 255, g: 255, b: 255 },
        };
        added.push(Dummy {
            position: vector(&source.position),
            forward: vector(&source.forward),
            upward: vector(&source.upward),
            reference_id,
            parent_bone_index: parent,
            attach_bone_index: attach,
            // In the games a dummy follows its attach bone exactly when it has one
            follow_attach_bone: source.follow_attach_bone && attach != -1,
            use_upward_vector: source.use_upward_vector,
            color,
            unk30: source.unk30,
            unk34: source.unk34,
        });
    }
    added
}

/// What a material gets, or had while the step is done.
struct Replaced {
    object: u32,
    mtd: String,
    textures: Vec<Texture>,
    /// `None` leaves it as it is.
    gx_index: Option<i32>,
}

/// Adds GX lists at the end, and changes materials.
struct PutMaterials {
    doc: DocId,
    /// While they aren't in the model.
    new_lists: Vec<GxList>,
    count: usize,
    replaced: Vec<Replaced>,
    description: Description,
}

impl PutMaterials {
    fn swap(model: &mut ModelDoc, replaced: &mut Replaced) -> Result<()> {
        let index = model.index(ObjectKind::Material, replaced.object).ok_or_else(gone)?;
        let material = &mut model.flver_mut().materials[index];
        std::mem::swap(&mut material.mtd, &mut replaced.mtd);
        std::mem::swap(&mut material.textures, &mut replaced.textures);
        if let Some(gx_index) = &mut replaced.gx_index {
            std::mem::swap(&mut material.gx_index, gx_index);
        }
        Ok(())
    }

    fn changes(&self) -> Changes {
        Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None }
    }
}

impl Action for PutMaterials {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let model = project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        // Of a name that the data has twice the last one counts
        self.replaced.iter_mut().try_for_each(|replaced| Self::swap(model, replaced))?;
        model.flver_mut().gx_lists.append(&mut self.new_lists);
        Ok(self.changes())
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let model = project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        self.replaced.iter_mut().rev().try_for_each(|replaced| Self::swap(model, replaced))?;
        let lists = &mut model.flver_mut().gx_lists;
        self.new_lists = lists.split_off(lists.len().saturating_sub(self.count));
        Ok(self.changes())
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
