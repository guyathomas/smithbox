use super::*;
use ed_param::bank::ParamBanks;
use sb_render::debug_primitives::Marker;

#[derive(Debug, Deserialize, Serialize, TS, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Sense {
    Sight,
    Listen,
    Smell,
}
impl Sense {
    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Sight => &["eye_dist", "eye_dist_normal"],
            Self::Listen => &["ear_dist"],
            Self::Smell => &["nose_dist"],
        }
    }
    fn color(self) -> [u8; 3] {
        match self {
            Self::Sight => [255, 255, 0],
            Self::Listen => [0, 255, 255],
            Self::Smell => [50, 205, 50],
        }
    }
}

pub(super) fn supports(game: ProjectType) -> bool {
    !matches!(
        game,
        ProjectType::DES
            | ProjectType::DS2
            | ProjectType::DS2S
            | ProjectType::DB
            | ProjectType::DB_NT
            | ProjectType::Undefined
    )
}

fn enemies(p: &Project, view: u32, sense: Sense) -> Result<Vec<(u32, f32)>> {
    let Some(bank) = p.parts.get::<ParamBanks>().ok().and_then(|b| b.primary.get("NpcThinkParam")) else {
        return Ok(Vec::new());
    };
    let table = bank.param();
    let Some(column) = sense.fields().iter().find_map(|name| table.column(name)) else { return Ok(Vec::new()) };
    let maps = p.parts.get::<MapSession>()?;
    let radius = |&id: &u32| {
        let map = maps.map_of(id).ok()?;
        if !map.entity(id).ok()?.role()?.is_character() {
            return None;
        }
        let think = ["ThinkParamID", "NpcThinkParamId"]
            .into_iter()
            .find_map(|name| field(map, id, name)?.as_integer().and_then(|n| i32::try_from(n).ok()))?;
        let radius = table.value(table.index_of_id(think)?, column).ok()?.to_f32().ok()?;
        radius.is_finite().then_some((id, radius))
    };
    Ok(p.parts.get::<MapViews>()?.get(view)?.objects().iter().filter_map(radius).collect())
}

#[derive(Serialize, TS)]
pub(super) struct Radii {
    sight: Option<Range>,
    listen: Option<Range>,
    smell: Option<Range>,
}

#[derive(Serialize, TS)]
struct Range {
    min: f32,
    max: f32,
    usable: usize,
    shown: bool,
}

pub(super) fn info(p: &Project, view: u32, state: &Active) -> Result<Radii> {
    let range = |sense| -> Result<Option<Range>> {
        let entries = enemies(p, view, sense)?;
        let Some(&(_, first)) = entries.first() else { return Ok(None) };
        let mut span = Range { min: first, max: first, usable: 0, shown: true };
        for (id, radius) in entries {
            span.min = span.min.min(radius);
            span.max = span.max.max(radius);
            if radius > 0. {
                span.usable += 1;
                span.shown &= state.radii.contains_key(&(id, sense));
            }
        }
        span.shown &= span.usable > 0;
        Ok(Some(span))
    };
    Ok(Radii { sight: range(Sense::Sight)?, listen: range(Sense::Listen)?, smell: range(Sense::Smell)? })
}

pub(super) fn toggle(p: &Project, view: u32, state: &mut Active, sense: Sense) -> Result<()> {
    let mut selected = enemies(p, view, sense)?;
    selected.retain(|(_, r)| *r > 0.);
    if selected.is_empty() {
        return Err(AppError::invalid("Select enemies with a positive detection radius"));
    }
    update(&mut state.radii, sense, &selected);
    Ok(())
}

fn update(radii: &mut BTreeMap<(u32, Sense), f32>, sense: Sense, selected: &[(u32, f32)]) {
    let remove = selected.iter().all(|(id, _)| radii.contains_key(&(*id, sense)));
    for &(id, radius) in selected {
        if remove {
            radii.remove(&(id, sense));
        } else {
            radii.entry((id, sense)).or_insert(radius);
        }
    }
}

pub(super) fn draw(p: &Project, state: &Active, out: &mut Overlay) -> Result<()> {
    let maps = p.parts.get::<MapSession>()?;
    for (&(id, sense), &radius) in &state.radii {
        let map = maps.map_of(id)?;
        if page::is_hidden(p, id) || !map.entity(id)?.role().is_some_and(Role::is_character) {
            continue;
        }
        let center = Places::of(p, map).world_matrix(id)?.translation();
        let matrix = Matrix4x4::from_scale(Vector3::new(radius, radius, radius)) * Matrix4x4::from_translation(center);
        out.markers.push((Marker::Detection(sense.color()), matrix));
        out.markers.push((Marker::DetectionFill(sense.color()), matrix));
    }
    Ok(())
}

#[test]
fn toggle_extends_a_partial_selection_and_preserves_other_senses() {
    use Sense::*;
    let mut active = BTreeMap::new();
    update(&mut active, Sight, &[(11, 7.)]);
    update(&mut active, Smell, &[(11, 1.)]);
    update(&mut active, Sight, &[(11, 12.), (23, 6.)]);
    assert_eq!(active[&(11, Sight)], 7.);
    assert_eq!(active[&(23, Sight)], 6.);
    update(&mut active, Sight, &[(11, 12.), (23, 6.)]);
    assert_eq!(active, BTreeMap::from([((11, Smell), 1.)]));
}
