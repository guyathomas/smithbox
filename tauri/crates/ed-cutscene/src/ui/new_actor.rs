//! Adding an actor to a cut: a character of the map, a new one there, or just a character (`CutsceneActorsTool.cs`).

use std::sync::Arc;

use ed_map::actions::{create, new_object};
use ed_map::session::{EntityData, EntityKind, MapSession};
use ed_param::bank::ParamBanks;
use sb_anim::ClipFormat;
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_core::reference_helpers::character_files;
use sb_fields::{FieldPath, Value};
use sb_io::{Matrix4x4, Vector3};
use sb_project::project_model::{containers_game, read_options, AliasType, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_resources::animation_data::{AnimatedModel, AnimationPackage, ModelKind};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::scene::{is_human, Scene};
use super::views::CutsceneViews;
use super::{no_cut, words};
use crate::core::actors::{add_actor, add_to_havok, change_havok, suggest_name, ActorTemplate, NewActor};
use crate::core::bank::{actor_template, animation_reader, commit, snapshot, CutsceneBank};
use crate::core::placement::{facing_of, player, Stand};
use crate::core::{paths, Content, Event};

pub(super) fn register(r: &mut Registry) {
    r.query("cutscene/characters", characters);
    r.query("cutscene/param-rows", param_rows);
    r.query("cutscene/actors/name", name_of);
    r.task("cutscene/character/read", |cx, args: OfCharacter| read_character(&cx, &args.character));
    r.task("cutscene/actors/add", |cx, args: AddActor| add(&cx, args));
}

/// The one whose animations were read last. The binders are big, so there is only one.
#[derive(Debug, Clone)]
pub(super) struct ReadCharacter {
    name: String,
    package: Arc<AnimationPackage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "CutsceneCharacter")]
pub struct Character {
    pub id: String,
    pub alias: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfCutsceneCharacter")]
pub struct OfCharacter {
    pub character: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfCutsceneParam")]
pub struct OfParam {
    /// `NpcParam` or `CharaInitParam`.
    pub param: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutsceneParamRows {
    /// The param can be missing, or the Param Editor be off.
    pub is_loaded: bool,
    pub rows: Vec<ParamRowName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ParamRowName {
    pub id: i32,
    pub name: Option<String>,
}

/// Where a new actor is from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[ts(rename = "NewActorSource")]
pub enum Source {
    /// An enemy that the map has.
    Part { name: String },
    /// A new one in the map, which has to be open in the Map Editor. -1 is no row.
    Dummy { map: String, npc_param: i32, chara_init: i32 },
    /// No part of a map.
    Character,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "NameNewActor")]
pub struct NameActor {
    pub view: u32,
    pub character: String,
    pub source: Source,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct NewActorName {
    /// None for a new part, which gets its name when it is made.
    pub name: Option<String>,
    /// Why it can't be used.
    pub refusal: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddCutActor")]
pub struct AddActor {
    pub view: u32,
    pub cut: u32,
    pub source: Source,
    /// The one of `cutscene/character/read`.
    pub character: String,
    pub animation: String,
    pub loops: bool,
    pub position: (f32, f32, f32),
    /// In degrees.
    pub facing: f32,
    /// What a human wears, in games whose files say it.
    pub equip: Option<i32>,
}

fn characters(project: &Project, (): ()) -> Result<Vec<Character>> {
    let aliases = project.parts.get::<ProjectModel>().ok().map(|model| &model.aliases);
    let alias = |id: &str| aliases.and_then(|aliases| aliases.name(AliasType::Characters, id)).map(str::to_owned);
    let files = character_files(project.parts.get::<ProjectModel>()?);
    Ok(files.into_iter().map(|id| Character { alias: alias(&id), id }).collect())
}

fn param_rows(project: &Project, args: OfParam) -> Result<CutsceneParamRows> {
    let banks = project.parts.get::<ParamBanks>().ok();
    let Some(param) = banks.and_then(|banks| banks.primary.get(&args.param)) else {
        return Ok(CutsceneParamRows::default());
    };
    let rows = param.param().rows().iter().map(|row| ParamRowName {
        id: row.id,
        name: row.name.as_deref().filter(|name| !name.is_empty()).map(str::to_owned),
    });
    Ok(CutsceneParamRows { is_loaded: true, rows: rows.collect() })
}

fn refusal(project: &Project, content: &Content, name: &str) -> Option<String> {
    let is_taken = || content.resources.iter().any(|resource| resource.data.name.eq_ignore_ascii_case(name));
    let key = match paths::has_shape(name, "c0000_0000") {
        false => "CUTSCENE_Actor_Add_Name_Shape",
        true if is_taken() => "CUTSCENE_Actor_Add_Name_Taken",
        true => return None,
    };
    Some(words(project, key, &[&name]))
}

fn name_for(scene: &Scene, character: &str, source: &Source) -> Option<String> {
    match source {
        Source::Part { name } => Some(name.clone()),
        Source::Dummy { .. } => None,
        Source::Character => {
            let actors = scene.actors.iter().map(|actor| &*actor.resource.data.name);
            let names = actors.chain(scene.cameras.iter().map(|camera| &*camera.resource.data.name));
            Some(suggest_name(scene.content, names, character))
        }
    }
}

fn name_of(project: &Project, args: NameActor) -> Result<NewActorName> {
    let Some((shown, scene)) = Scene::of_view(project, args.view)? else { return Ok(NewActorName::default()) };
    let name = name_for(&scene, &args.character, &args.source);
    let refusal = name.as_deref().and_then(|name| refusal(project, shown.content, name));
    Ok(NewActorName { name, refusal })
}

/// The event of the animation that a new actor goes into: the player's, or else the first of the cut.
pub(super) fn animation_event<'a>(scene: &Scene<'a>) -> Option<&'a Arc<Event>> {
    let of_player = player(scene.content, scene.cut).and_then(|(player, _)| player.parent.id());
    let places = scene.content.resources.iter().map(|resource| resource.id);
    let mut all = places.filter(|id| scene.placements.iter().any(|placement| placement.animation == *id));
    let own = of_player.filter(|id| scene.placements.iter().any(|placement| placement.animation == *id));
    let animation = own.or_else(|| all.next())?;
    scene.cut.events().find(|event| event.resource.id() == Some(animation))
}

/// Reads the animations of a character, for `cutscene/actors/add`, and gives their names.
fn read_character(cx: &TaskContext, character: &str) -> Result<Vec<String>> {
    let known = |project: &Project| {
        let read = project.parts.get::<CutsceneViews>()?.character.clone();
        Ok(read.filter(|read| read.name.eq_ignore_ascii_case(character)))
    };
    if let Some(read) = cx.read(known)? {
        return Ok(names(&read.package));
    }
    let (files, game, options) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let game = model.descriptor.project_type;
        let options = read_options(containers_game(game)?, &project.shared.get::<Settings>());
        Ok((model.files.clone(), game, options))
    })?;
    // Its animations are beside it, also if there is no such file
    let container = VfsPath::new(&format!("/chr/{character}.chrbnd.dcx"))?;
    let model =
        AnimatedModel { kind: ModelKind::Character, name: character, container: &container, animation_source: None };
    let package = AnimationPackage::load(files.fs(), game, &options, &model)?;
    let package = package.filter(|package| !package.animations().is_empty());
    let missing = || {
        let words = cx.shared().get::<sb_settings::Localization>();
        AppError::not_found(words.format("CUTSCENE_Actor_Add_No_Animations", &[&character]))
    };
    let package = Arc::new(package.ok_or_else(missing)?);
    let names = names(&package);
    cx.edit(|project| {
        let read = ReadCharacter { name: character.to_owned(), package };
        project.parts.get_mut::<CutsceneViews>()?.character = Some(read);
        Ok(())
    })?;
    Ok(names)
}

fn names(package: &AnimationPackage) -> Vec<String> {
    package.animations().iter().map(|animation| animation.name.clone()).collect()
}

/// Makes a new `DummyEnemy` in a map that is open in the Map Editor, where it is a step of its own.
fn add_part(project: &mut Project, args: &AddActor, map: &str, rows: [(&[&str], i32); 2]) -> Result<String> {
    let failure = AppError::refused(words(project, "CUTSCENE_ActorsTool_Dummy_Failed", &[&args.character, &map]));
    let failed = || failure.clone();
    let session = project.parts.get::<MapSession>()?;
    let missing = || AppError::refused(words(project, "CUTSCENE_ActorsTool_Map_Editor_Needed", &[&map]));
    let open = session.find(map).ok_or_else(missing)?;
    let id = open.id();
    let object = new_object(open, EntityKind::Part, "DummyEnemy").map_err(|_| failed())?;
    let EntityData::Entry(entry) = &object.data else { return Err(failed()) };
    let (x, y, z) = args.position;
    let mut values: Vec<(FieldPath, Value)> = vec![
        ("ModelName".parse()?, Value::String(args.character.clone())),
        ("Position".parse()?, Value::Vector3(Vector3::new(x, y, z))),
        ("Rotation".parse()?, Value::Vector3(Vector3::new(0.0, args.facing, 0.0))),
    ];
    let fields = &entry.object_type().fields;
    for (names, row) in rows {
        // The games have different names for the field
        let name = names.iter().find(|name| fields.iter().any(|field| field.name == **name));
        if let Some(name) = name {
            values.push((name.parse()?, Value::I32(row)));
        }
    }
    let added = create(project, id, object, values, None, None)?.ok_or_else(failed)?;
    let part = *added.objects.first().ok_or_else(failed)?;
    added.step.run(project)?;
    let name = project
        .parts
        .get::<MapSession>()?
        .entity(part)?
        .entry()
        .map(|entry| entry.name().to_owned())
        .ok_or_else(failed)?;
    tracing::info!("{}", words(project, "CUTSCENE_ActorsTool_Dummy_Created", &[&name, &map]));
    Ok(name)
}

/// What the new actor is made from, taken along out of the lock.
struct Job {
    doc: sb_contract::DocId,
    cutscene: String,
    cut: String,
    before: Arc<Content>,
    /// The animation it goes into, and the event of that.
    animation: u32,
    event: u32,
    template: ActorTemplate,
    name: String,
    package: Arc<AnimationPackage>,
    reader: sb_resources::animation_data::AnimationReader,
    /// Where it stands in the space of the animation.
    stand: Stand,
    frame_count: usize,
    frame_duration: f32,
}

fn prepare(project: &mut Project, args: &AddActor, other: Option<ActorTemplate>) -> Result<Job> {
    let shown_cut = |project: &Project| -> Result<sb_contract::DocId> {
        let bank = project.parts.get::<CutsceneBank>()?;
        let shown = project.parts.get::<CutsceneViews>()?.get(args.view)?.shown(bank);
        let shown = shown.filter(|shown| shown.cut.id == args.cut).ok_or_else(no_cut)?;
        Ok(shown.cutscene.doc)
    };
    let doc = shown_cut(project)?;
    let before = snapshot(project, doc)?;
    let refuse = |project: &Project, key: &str| AppError::refused(words(project, key, &[]));
    let read = project.parts.get::<CutsceneViews>()?.character.clone();
    let read = read.filter(|read| read.name.eq_ignore_ascii_case(&args.character));
    let missing = || AppError::not_found(words(project, "CUTSCENE_Actor_Add_No_Animations", &[&args.character]));
    let package = read.ok_or_else(missing)?.package;
    let template = ActorTemplate::find(&before, before.cut(args.cut).map(|cut| &**cut));
    let template = template.or(other).ok_or_else(|| refuse(project, "CUTSCENE_Actor_Add_No_Template"))?;

    let (_, scene) = Scene::of_view(project, args.view)?.ok_or_else(no_cut)?;
    let event = animation_event(&scene).ok_or_else(|| refuse(project, "CUTSCENE_Actor_Add_No_Hkt"))?;
    let animation = event.resource.id().ok_or_else(no_cut)?;
    // As long as the other clips of the animation, or else as its event
    let is_in = |resource: &Arc<crate::core::Resource>| resource.parent.id() == Some(animation);
    let cameras = scene.cameras.iter().filter(|camera| is_in(camera.resource)).map(|camera| camera.track);
    let actors = scene.actors.iter().filter(|actor| is_in(actor.resource)).map(|actor| actor.track);
    let clips: Vec<_> = cameras.chain(actors).filter_map(|track| track?.clip.as_ref()).collect();
    let longest = clips.iter().map(|clip| clip.frame_count).max();
    let frame_count = longest.unwrap_or_else(|| usize::try_from(event.data.duration).unwrap_or(0).max(2));
    let frame_duration = clips.first().map_or(1.0 / scene.content.framerate(), |clip| clip.frame_duration);
    let placement = scene.placements.iter().find(|placement| placement.animation == animation);
    let start = event.data.start_frame as f32;
    let placement = placement.map_or(Matrix4x4::IDENTITY, |placement| placement.at(start));
    let (x, y, z) = args.position;
    let stand = Stand {
        position: Vector3::new(x, y, z).transform(&placement.invert().unwrap_or(Matrix4x4::IDENTITY)),
        facing: args.facing - facing_of(&placement),
    };
    let (event, name) = (event.id, name_for(&scene, &args.character, &args.source));
    let cut = scene.cut.name.clone();

    // The part comes last: it is a step of the Map Editor, and nothing else can fail that is known by now
    let name = match (&args.source, name) {
        (Source::Dummy { map, npc_param, chara_init }, _) => {
            let mut rows: [(&[&str], i32); 2] =
                [(&["NPCParamID", "NpcParamId"], *npc_param), (&["CharaInitID", "CharaInitParamId"], *chara_init)];
            if !is_human(&args.character) || args.equip.is_some() {
                rows[1].0 = &[];
            }
            add_part(project, args, map, rows)?
        }
        (_, name) => name.ok_or_else(no_cut)?,
    };
    if let Some(refusal) = refusal(project, &before, &name) {
        return Err(AppError::refused(refusal));
    }
    let cutscene = project.parts.get::<CutsceneBank>()?.cutscene(doc)?.name.clone();
    let reader = animation_reader(project)?;
    Ok(Job {
        doc,
        cutscene,
        cut,
        before,
        animation,
        event,
        template,
        name,
        package,
        reader,
        stand,
        frame_count,
        frame_duration,
    })
}

/// Writes the actor into the Havok file outside of the lock, because that takes a while. The answer is its name.
fn add(cx: &TaskContext, args: AddActor) -> Result<String> {
    let has_template = |project: &Project| {
        let (shown, scene) = Scene::of_view(project, args.view)?.ok_or_else(no_cut)?;
        Ok(ActorTemplate::find(shown.content, Some(scene.cut)).is_some())
    };
    let other = if cx.read(has_template)? { None } else { actor_template(cx)? };
    let job = cx.edit(|project| prepare(project, &args, other))?;
    let animation = job.package.animations().iter().position(|animation| animation.name == args.animation);
    let clip = animation.and_then(|animation| job.package.clip(animation)).ok_or_else(|| {
        let words = cx.shared().get::<sb_settings::Localization>();
        AppError::invalid(words.format("CUTSCENE_Actor_Add_No_Clip", &[&args.animation]))
    })?;
    let actor = NewActor { name: job.name.clone(), skeleton: job.package.skeleton().clone(), clip, loops: args.loops };
    let place = actor.place_at(0.0, job.stand);
    let mut after = Content::clone(&job.before);
    let format = std::cell::Cell::new(ClipFormat::Auto);
    let changed = change_havok(&mut after, job.animation, |data| {
        cx.check()?;
        let (data, written) = add_to_havok(&job.reader, data, &actor, &place, job.frame_count, job.frame_duration)?;
        format.set(written.format);
        Ok(data)
    });
    cx.check()?;
    cx.edit(|project| {
        changed.map_err(|error| AppError {
            message: words(project, "CUTSCENE_Actor_Add_Failed", &[&job.name, &error.message]),
            ..error
        })?;
        // Its Havok files are as a whole in the step, so that of another edit would be lost
        let now = project.parts.get::<CutsceneBank>()?.content(job.doc)?;
        if now.havok != job.before.havok
            || now.cut_of(job.event).is_none()
            || refusal(project, now, &job.name).is_some()
        {
            return Err(AppError::conflict(words(project, "CUTSCENE_Actor_Add_Changed", &[&job.name])));
        }
        let mut new_id = || project.new_id();
        add_actor(&mut after, job.event, &job.name, job.template, args.equip, &mut new_id)?;
        commit(project, args.view, job.doc, "CUTSCENE_Actor_Add", job.before, after)?;
        let format = match format.get() {
            ClipFormat::Spline => "CUTSCENE_Camera_Format_Spline",
            _ => "CUTSCENE_Camera_Format_Interleaved",
        };
        let format = words(project, format, &[]);
        let about: [&dyn sb_settings::localization::Argument; 4] = [&job.name, &job.cutscene, &job.cut, &format];
        tracing::info!("{}", words(project, "CUTSCENE_Actor_Added", &about));
        Ok(job.name)
    })
}
