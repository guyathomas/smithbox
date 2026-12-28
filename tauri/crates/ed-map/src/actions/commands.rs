use sb_contract::{Changes, DocId, Project, PropertyEdit, Registry, Result};
use sb_edit::Edit;
use sb_io::Vector3;
use sb_maps::query_core::Random;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::add::{classes, create, new_object};
use super::change_kind::change_class;
use super::delete::{broken_by_deleting, clear_references, delete, describe_references};
use super::duplicate::{duplicate, DuplicateOptions};
use super::fields::{copy_array, edit_property, edited, set_groups, NewGroups};
use super::order::{reorder, Direction};
use super::relocate::{broken_by_moving, move_objects, MoveOptions};
use super::rename::{rename_after_models, rename_all};
use super::replicate::{replicate, ReplicateOptions};
use super::rows::params_of;
use super::step::MapStep;
use super::transforms::{apply_saved, Saved};
use super::{atlas_commands, clipboard};
use crate::entities::FieldUse;
use crate::generators::{create_rows, LoadedGenerators};
use crate::session::{EntityData, EntityKind, MapSession};

/// All edits answer null when there was nothing to change.
pub fn register(r: &mut Registry) {
    r.query("map/object/classes", |project, args: OfMap| {
        let map = project.parts.get::<MapSession>()?.map(args.map)?;
        let names = |kind| classes(map, kind).into_iter().map(str::to_owned).collect();
        let [parts, regions, events] = [EntityKind::Part, EntityKind::Region, EntityKind::Event].map(names);
        let rows = [
            EntityKind::DS2GeneratorRegist,
            EntityKind::DS2Generator,
            EntityKind::DS2Event,
            EntityKind::DS2EventLocation,
            EntityKind::DS2ObjectInstance,
        ];
        let rows = if LoadedGenerators::has(project, args.map) { rows.to_vec() } else { Vec::new() };
        Ok(Classes { parts, regions, events, rows })
    });
    r.edit("map/object/create", create_object);
    r.edit("map/object/delete", |project, args: Delete| {
        run(project, |project| delete(project, &args.objects, args.clear_references))
    });
    r.edit("map/object/duplicate", |project, args: Duplicate| {
        run(project, |project| {
            let settings = project.shared.get::<Settings>();
            let options = DuplicateOptions::from_settings(&settings, args.map);
            let options = DuplicateOptions { node: args.node, group: args.group, ..options };
            Ok(duplicate(project, &args.objects, &options, &mut Random::new())?.map(|copies| copies.step))
        })
    });
    r.edit("map/object/replicate", |project, args: OfObjects| {
        run(project, |project| {
            let options = ReplicateOptions::from_settings(&project.shared.get::<Settings>());
            Ok(replicate(project, &args.objects, &options, &mut Random::new())?.map(|copies| copies.step))
        })
    });
    r.edit("map/object/move", |project, args: MoveObjects| {
        run(project, |project| {
            let settings = project.shared.get::<Settings>();
            let options = MoveOptions {
                map: args.map,
                node: args.node,
                clear_references: args.clear_references,
                keep_world: settings.map_editor.MapEditor_Keep_World_Position_Across_Maps,
            };
            move_objects(project, &args.objects, &options)
        })
    });
    r.edit("map/object/apply-saved", |project, args: ApplySaved| {
        run(project, |project| apply_saved(project, &args.objects, args.value))
    });
    r.edit("map/object/reorder", |project, args: Reorder| {
        run(project, |project| reorder(project, &args.objects, args.direction))
    });
    r.edit("map/object/change-class", |project, args: ChangeClass| {
        run(project, |project| {
            let old = old_classes(project, &args.objects)?;
            let new: Vec<_> = old.iter().map(|old| (old.as_str(), args.class.as_str())).collect();
            change_class(project, &args.objects, &new)
        })
    });
    r.edit("map/object/rename", |project, args: Rename| {
        run(project, |project| rename_all(project, &args.objects, &args.name, follows(project)))
    });
    r.edit("map/object/rename-after-model", |project, args: OfObjects| {
        run(project, |project| rename_after_models(project, &args.objects, follows(project)))
    });
    r.query("map/object/broken-references", broken_references);
    clipboard::register(r);
    atlas_commands::register(r);

    r.edit("map/field/edit", |project, args: EditField| {
        project.take_back()?;
        let Some(step) = edit_property(project, &args.objects, &args.edit)? else { return Ok(None) };
        if args.live {
            return project.live(step.history(), Box::new(step)).map(Some);
        }
        step.run(project).map(Some)
    });
    r.edit("map/field/copy-array", |project, args: CopyArray| {
        run(project, |project| {
            let source = project.parts.get::<MapSession>()?.map_of(args.from)?.value(args.from, &args.path)?;
            let values: Vec<_> = (0..source.len().unwrap_or_default()).filter_map(|index| source.item(index)).collect();
            copy_array(project, &args.to, &args.path.parse()?, &values)
        })
    });
    r.edit("map/field/set-groups", |project, args: SetGroups| {
        run(project, |project| {
            let new = |groups: GroupsOf| {
                Ok(NewGroups { object: groups.object, path: groups.path.parse()?, groups: groups.groups })
            };
            set_groups(project, args.groups.into_iter().map(new).collect::<Result<_>>()?)
        })
    });
    r.edit("map/field/clear-references", |project, args: ClearReferences| {
        run(project, |project| {
            let of = |field: FieldOf| Ok((field.object, field.path.parse()?));
            clear_references(project, &args.fields.into_iter().map(of).collect::<Result<Vec<_>>>()?)
        })
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfMap {
    pub map: DocId,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfObjects {
    pub objects: Vec<u32>,
}

/// What can be created in a map, in the order of the file format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Classes {
    pub parts: Vec<String>,
    pub regions: Vec<String>,
    pub events: Vec<String>,
    /// Dark Souls II: the kinds that are rows of the map's params, which have no classes.
    pub rows: Vec<EntityKind>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ApplySaved {
    pub objects: Vec<u32>,
    /// Which of the values in the settings.
    pub value: Saved,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct Create {
    pub map: DocId,
    /// `Part`, `Region` or `Event`, or one of the [`rows`](Classes::rows).
    pub kind: EntityKind,
    /// `Enemy`. Rows have none.
    pub class: String,
    /// Values that differ from those of a new object, such as the model of a part, which it is named after.
    pub fields: Vec<PropertyEdit>,
    /// Where the user places things in the viewport. Null without one.
    pub at: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Delete {
    pub objects: Vec<u32>,
    /// Empties the references that `map/object/broken-references` has. A map can't be saved with them.
    pub clear_references: bool,
}

/// The rest is in the settings of the Duplicate tool.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct Duplicate {
    pub objects: Vec<u32>,
    /// Null for the map that each is in.
    pub map: Option<DocId>,
    /// The node of the light file that lights go to. Another map needs it for them.
    pub node: Option<u32>,
    /// Makes a selection group of the copies.
    pub group: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MoveObjects {
    pub objects: Vec<u32>,
    /// Null for the end of the map that each is in.
    pub map: Option<DocId>,
    /// The node of the light file that lights go to. Another map needs it for them.
    pub node: Option<u32>,
    /// Empties the references that `map/object/broken-references` has. They mean nothing in the other map.
    pub clear_references: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct Reorder {
    pub objects: Vec<u32>,
    pub direction: Direction,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChangeClass {
    pub objects: Vec<u32>,
    /// `DummyEnemy`. All objects have to be of a list that has it.
    pub class: String,
}

/// Several objects get the name with a number behind it. The settings say whether references to them follow.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct Rename {
    pub objects: Vec<u32>,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct BrokenBy {
    /// They are deleted, or moved to this map.
    pub objects: Vec<u32>,
    pub map: Option<DocId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct References {
    pub references: Vec<FieldUse>,
    /// Whether to empty them too, to ask the user. Null when there are none.
    pub question: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct EditField {
    pub objects: Vec<u32>,
    pub edit: PropertyEdit,
    /// Only shows it, while it is dragged or typed.
    pub live: bool,
}

/// Copies as many items as both arrays have.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct CopyArray {
    pub from: u32,
    pub to: Vec<u32>,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetGroups {
    pub groups: Vec<GroupsOf>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct GroupsOf {
    pub object: u32,
    /// `DrawGroups`, or `DisplayGroupStruct` for the groups there with their condition.
    pub path: String,
    /// A bit for each group.
    pub groups: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ClearReferences {
    pub fields: Vec<FieldOf>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct FieldOf {
    pub object: u32,
    pub path: String,
}

/// Makes a step and does it. A live value is taken back first, or the step would keep it as the old one.
pub(super) fn run(
    project: &mut Project,
    make: impl FnOnce(&Project) -> Result<Option<MapStep>>,
) -> Result<Option<Changes>> {
    project.take_back()?;
    make(project)?.map(|step| step.run(project)).transpose()
}

/// Whether references follow a new name.
fn follows(project: &Project) -> bool {
    project.shared.get::<Settings>().map_editor.MapEditor_Properties_Enable_Referenced_Rename
}

fn create_object(project: &mut Project, args: Create) -> Result<Option<Changes>> {
    let view = project.parts.get::<MapSession>()?.map(args.map)?.view();
    let at = match args.at {
        Some([x, y, z]) => Some(Vector3::new(x, y, z)),
        None if args.fields.is_empty() && args.kind.has_transform() && crate::scene::stage(project, view).is_ok() => {
            Some(crate::scene::placement(project, view)?)
        }
        None => None,
    };
    if !params_of(args.kind).is_empty() {
        return run(project, |project| Ok(Some(create_rows(project, args.map, args.kind, at)?.step)));
    }
    run(project, |project| {
        let object = new_object(project.parts.get::<MapSession>()?.map(args.map)?, args.kind, &args.class)?;
        let mut fields = Vec::with_capacity(args.fields.len());
        if let EntityData::Entry(entry) = &object.data {
            let words = project.shared.get::<Localization>();
            for edit in &args.fields {
                if let Some(value) = edited(entry.as_ref(), edit, &words)? {
                    fields.push((edit.path().parse()?, value));
                }
            }
        }
        Ok(create(project, args.map, object, fields, None, at)?.map(|added| added.step))
    })
}

fn old_classes(project: &Project, objects: &[u32]) -> Result<Vec<String>> {
    let session: &MapSession = project.parts.get()?;
    let mut classes: Vec<String> = Vec::new();
    for object in objects {
        let class = session.entity(*object)?.entry().map(|entry| entry.kind().name);
        if let Some(class) = class.filter(|class| !classes.iter().any(|other| other == class)) {
            classes.push(class.to_owned());
        }
    }
    Ok(classes)
}

fn broken_references(project: &Project, args: BrokenBy) -> Result<References> {
    let session: &MapSession = project.parts.get()?;
    let (key, broken) = match args.map {
        Some(map) => ("MAP_Move_Dialog_Broken_References", broken_by_moving(session, &args.objects, map)?),
        None => ("MAP_Delete_Dialog_Broken_References", broken_by_deleting(session, &args.objects)?),
    };
    let words = project.shared.get::<Localization>();
    let question = || words.format(key, &[&broken.len(), &describe_references(session, &broken)]);
    let question = (!broken.is_empty()).then(question);
    Ok(References { references: broken.into_iter().map(FieldUse::from).collect(), question })
}
