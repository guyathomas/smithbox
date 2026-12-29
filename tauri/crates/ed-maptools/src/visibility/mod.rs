//! The editor eyes, temporary focus, Nightreign session choices and saved
//! game-presence changes each have a different lifetime.
mod detail;
mod patterns;

use ed_map::{
    actions, page, scene,
    session::{select, EntityKind, MapSession, MapViews, OpenMap},
    visibility::{self, Preview},
};
use sb_contract::{list::SelectMode, AppError, Project, ProjectType, Registry, Result};
use sb_edit::Edit;
use sb_fields::Value;
use sb_project::project_model::{AliasType, ProjectModel};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("map/visibility/session-supported", |p, (): ()| {
        Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::NR)
    });
    r.query("map/visibility/page", overview);
    r.edit("map/visibility/editor", editor);
    r.edit("map/visibility/game", game);
    r.query("map/visibility/detail", detail::scan);
    r.edit("map/visibility/candidates", detail::apply);
    r.query("map/visibility/session", visibility::info);
    r.edit("map/visibility/preview", |p, args: Configure| {
        visibility::preview(p, args.view, args.instance, args.options)
    });
    patterns::register(r);
}

#[derive(Deserialize, TS)]
struct Configure {
    view: u32,
    instance: u32,
    options: Preview,
}

#[derive(Serialize, TS)]
struct Overview {
    focused: Vec<String>,
    dummy: bool,
    edition: bool,
    session: bool,
    selected: usize,
    hidden: usize,
    total: usize,
}

fn overview(p: &Project, view: u32) -> Result<Overview> {
    let ui = p.parts.get::<MapViews>()?.get(view)?;
    let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
    let session = p.parts.get::<MapSession>()?;
    let mut total = 0;
    let mut hidden = 0;
    for map in session.maps() {
        total += map.objects().len();
        hidden += map.objects().iter().filter(|&&id| page::is_hidden(p, id)).count();
    }
    Ok(Overview {
        focused: visibility::focused(p),
        dummy: supports_dummy(game),
        edition: game == ProjectType::ER,
        session: game == ProjectType::NR,
        selected: ui.objects().len(),
        hidden,
        total,
    })
}

#[derive(Deserialize, TS)]
struct Editor {
    view: u32,
    action: EyeAction,
}

#[derive(Deserialize, TS)]
enum EyeAction {
    Selection(Mode),
    All(Mode),
    Tag { tag: String, visible: bool },
    Focus,
    ClearFocus,
}

#[derive(Deserialize, TS)]
enum Mode {
    Show,
    Hide,
    Flip,
}
impl Mode {
    fn visible(&self) -> Option<bool> {
        match self {
            Self::Show => Some(true),
            Self::Hide => Some(false),
            Self::Flip => None,
        }
    }
}

fn matches_tag(model: &str, map: &str, assets: &HashSet<String>, pieces: &HashSet<String>) -> bool {
    if model.is_empty() {
        return false;
    }
    assets.contains(&model.to_ascii_lowercase())
        || pieces.contains(&format!("{}_{}", map, model.trim_start_matches(['m', 'M'])).to_ascii_lowercase())
}

fn tagged(p: &Project, tag: &str) -> Result<impl Fn(&OpenMap, u32) -> bool> {
    let aliases = &p.parts.get::<ProjectModel>()?.aliases;
    let tagged = |kind| {
        aliases
            .list(kind)
            .iter()
            .filter(|e| e.tags.iter().any(|name| name == tag))
            .map(|e| e.id.to_ascii_lowercase())
            .collect::<HashSet<_>>()
    };
    let assets = tagged(AliasType::Assets);
    let pieces = tagged(AliasType::MapPieces);
    Ok(move |map: &OpenMap, id: u32| {
        map.entity(id).is_ok_and(|e| e.kind() == EntityKind::Part)
            && matches!(map.value(id,"ModelName"),Ok(Value::String(model)) if matches_tag(&model,map.name(),&assets,&pieces))
    })
}

fn editor(p: &mut Project, args: Editor) -> Result<usize> {
    let view = args.view;
    let objects = p.parts.get::<MapViews>()?.get(view)?.objects().to_vec();
    let maps = p.parts.get::<MapSession>()?;
    match args.action {
        EyeAction::Selection(mode) => {
            page::set_objects_visible(p, view, &objects, mode.visible())?;
            Ok(objects.len())
        }
        EyeAction::Focus => {
            let focus = objects.iter().map(|&id| Ok(maps.map_of(id)?.id())).collect::<Result<HashSet<_>>>()?;
            let count = focus.len();
            if count == 0 {
                return Err(AppError::invalid("Select map objects to focus on their maps"));
            }
            visibility::focus(p, focus)?;
            Ok(count)
        }
        EyeAction::ClearFocus => {
            visibility::focus(p, HashSet::new())?;
            Ok(0)
        }
        action => {
            let mut targets = BTreeMap::<u32, Vec<u32>>::new();
            let visible = match action {
                EyeAction::Tag { tag, visible } => {
                    let matches = tagged(p, &tag)?;
                    for map in maps.maps() {
                        targets
                            .entry(map.view())
                            .or_default()
                            .extend(map.objects().iter().copied().filter(|&id| matches(map, id)));
                    }
                    Some(visible)
                }
                EyeAction::All(mode) => {
                    for map in maps.maps() {
                        targets.entry(map.view()).or_default().extend_from_slice(map.objects());
                    }
                    mode.visible()
                }
                _ => unreachable!(),
            };
            let mut count = 0;
            for (view, objects) in targets {
                count += objects.len();
                if !objects.is_empty() {
                    page::set_objects_visible(p, view, &objects, visible)?;
                }
            }
            Ok(count)
        }
    }
}

fn supports_dummy(game: ProjectType) -> bool {
    !matches!(game, ProjectType::DS2 | ProjectType::DS2S | ProjectType::DB | ProjectType::Undefined)
}

#[derive(Deserialize, TS)]
struct Game {
    view: u32,
    action: Presence,
}

#[derive(Deserialize, TS)]
enum Presence {
    Dummy,
    Normal,
    Present,
    Absent,
}

fn game(p: &mut Project, args: Game) -> Result<bool> {
    p.take_back()?;
    let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
    let maps = p.parts.get::<MapSession>()?;
    let objects = p
        .parts
        .get::<MapViews>()?
        .get(args.view)?
        .objects()
        .iter()
        .copied()
        .filter(|&id| maps.map_of(id).and_then(|m| m.entity(id)).is_ok_and(|e| e.kind() == EntityKind::Part))
        .collect::<Vec<_>>();
    if objects.is_empty() {
        return Err(AppError::invalid("Select parts to change their game presence"));
    }
    let step = match args.action {
        Presence::Dummy | Presence::Normal => {
            if !supports_dummy(game) {
                return Err(AppError::unsupported("This game has no dummy conversion"));
            }
            let mut pairs = [("Enemy", "DummyEnemy"), ("Object", "DummyObject"), ("Asset", "DummyAsset")];
            if matches!(args.action, Presence::Normal) {
                for pair in &mut pairs {
                    *pair = (pair.1, pair.0);
                }
            }
            actions::change_class(p, &objects, &pairs)?
        }
        Presence::Present | Presence::Absent => {
            if game != ProjectType::ER {
                return Err(AppError::unsupported("Game edition visibility is available in Elden Ring"));
            }
            let flag = u32::from(matches!(args.action, Presence::Absent));
            actions::set_field(p, &objects, &"GameEditionDisable".parse()?, &Value::U32(flag))?
        }
    };
    let Some(step) = step else { return Ok(false) };
    step.run(p)?;
    Ok(true)
}

#[test]
fn aliases_distinguish_areas_and_ignore_id_case() {
    let assets = HashSet::from(["aeg100_200".into()]);
    let pieces = HashSet::from(["m10_01_00_00_0001".into()]);
    let test = |id, map| matches_tag(id, map, &assets, &pieces);
    assert!(test("AEG100_200", "m10_00_00_00"));
    assert!(test("m0001", "M10_01_00_00"));
    assert!(!test("m0001", "m10_02_00_00"));
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/visibility", register);
}
