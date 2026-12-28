//! Nightreign session controls. Preview is transient. Changing fields or
//! duplicating as a variation uses a single Map Editor history step.
use super::*;
use ed_map::{
    actions::DuplicateOptions,
    placement_rules::{
        self,
        variations::{self, Appearance, RandomAppear},
    },
    session::NewValue,
};
use sb_contract::Description;
use sb_fields::FieldPath;
use sb_maps::query_core::Random;
use sb_settings::Settings;
use std::collections::HashMap;

pub(super) fn register(r: &mut Registry) {
    r.query("map/visibility/sites", |p, a: Pattern| visibility::loaded_sites(p, a.view, a.pattern));
    r.edit("map/visibility/place", place);
    r.edit("map/visibility/variation", change);
}

#[derive(Deserialize, TS)]
struct Pattern {
    view: u32,
    pattern: i32,
}

#[derive(Serialize, TS)]
struct Placed {
    count: usize,
    repeated: Vec<String>,
}

fn place(p: &mut Project, args: Pattern) -> Result<Placed> {
    let mut info = visibility::info(p, args.view)?;
    if info.options.pattern != Some(args.pattern) {
        return Err(AppError::conflict("Select this pattern again before placing its bases"));
    }
    let mut used = HashSet::new();
    let mut repeated = Vec::new();
    let sites = visibility::loaded_sites(p, args.view, args.pattern)?;
    for site in sites {
        let Some(base) = site.base else { continue };
        if !used.insert(base.clone()) {
            repeated.push(base);
            continue;
        }
        placement_rules::show_base(p, args.view, &base, &site.map, &site.region)?;
        info.options.variations.insert(base, site.variation);
    }
    if !used.is_empty() {
        info.options.enabled = true;
        visibility::preview(p, args.view, info.instance, info.options)?;
    }
    Ok(Placed { count: used.len(), repeated })
}

#[derive(Deserialize, TS)]
struct Change {
    view: u32,
    instance: u32,
    objects: Vec<u32>,
    action: VariationAction,
}

#[derive(Deserialize, TS)]
enum VariationAction {
    Set { value: i32, plus: bool, duplicate: bool },
    Split { row: i32 },
}

fn change(p: &mut Project, req: Change) -> Result<bool> {
    p.take_back()?;
    if p.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::NR {
        return Err(AppError::unsupported("Select Nightreign parts"));
    }
    let ui = p.parts.get::<MapViews>()?.get(req.view)?;
    if ui.instance() != req.instance || ui.objects() != req.objects {
        return Err(AppError::conflict("The selection changed"));
    }
    let maps = p.parts.get::<MapSession>()?;
    let mut objects = Vec::new();
    let mut assets = HashSet::new();
    for &id in &req.objects {
        let map = maps.map_of(id)?;
        let entity = map.entity(id)?;
        let ed_map::session::EntityData::Entry(entry) = entity.data() else { continue };
        if entity.kind() != EntityKind::Part || Appearance::of(&**entry).is_none() {
            continue;
        }
        if entry.kind().name == "Asset" && variations::allows_plus_10(map.name()) {
            assets.insert(id);
        }
        objects.push(id);
    }
    if objects.is_empty() {
        return Err(AppError::invalid("Select assets or enemies with placement fields"));
    }
    let mut changes = HashMap::<u32, Vec<(FieldPath, Value)>>::new();
    let mut put = |id: u32, name: &str, value: Value| -> Result<()> {
        let path: FieldPath = name.parse()?;
        let map = maps.map_of(id)?;
        let fields = map.fields(id).ok_or_else(|| AppError::invalid("This object has no placement fields"))?;
        if path.get(fields)?.as_integer().is_none() {
            return Err(AppError::invalid("Invalid placement field"));
        }
        changes.entry(id).or_default().push((path, value));
        Ok(())
    };
    let (duplicate, operation) = match req.action {
        VariationAction::Set { value, plus, duplicate } => {
            if !(-1..=i32::MAX - 10).contains(&value) {
                return Err(AppError::invalid("Invalid variation"));
            }
            for &id in &objects {
                put(id, variations::VARIATION, Value::I32(value))?;
                if assets.contains(&id) {
                    put(id, variations::ALSO_PLUS_10, Value::U8(plus.into()))?;
                }
            }
            (duplicate, if duplicate { "Duplicate as variation" } else { "Set variation" })
        }
        VariationAction::Split { row } => {
            let [a, b] = objects.as_slice() else {
                return Err(AppError::invalid("Select two parts to split a random pair"));
            };
            let table = RandomAppear::of(p).ok_or_else(|| AppError::not_found("Load RandomAppearParam first"))?;
            if table.count(row).is_none() {
                return Err(AppError::not_found("Random appearance row not found"));
            }
            let other =
                table.complement(row).ok_or_else(|| AppError::not_found("No complementary random appearance row"))?;
            put(*a, variations::RANDOM_APPEAR, Value::I32(row))?;
            put(*b, variations::RANDOM_APPEAR, Value::I32(other))?;
            (false, "Split random pair")
        }
    };
    let step = if duplicate {
        let mut options = DuplicateOptions::from_settings(&p.shared.get::<Settings>(), None);
        options.turn = None;
        actions::duplicate(p, &objects, &options, &mut Random::new())?
            .map(|copies| copies.with_values(|id| changes.get(&id).cloned().unwrap_or_default()).step)
    } else {
        let values = changes
            .into_iter()
            .flat_map(|(object, fields)| fields.into_iter().map(move |(path, value)| NewValue { object, path, value }))
            .collect();
        actions::set_fields(p, values)?
    };
    let Some(step) = step else { return Ok(false) };
    step.described(Description::new(operation.to_string())).run(p)?;
    Ok(true)
}
