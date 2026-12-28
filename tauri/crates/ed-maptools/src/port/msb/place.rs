//! Place converted models using parts native to the destination game. Templates
//! are read from vanilla, before removing earlier placements from the target.
use super::{
    super::{
        collision::Summary,
        config::HitFilter,
        game::Game,
        map_binders::Built,
        objects::{replace, Names},
        pair::{PortPair, PortRequest, Route},
        stage::Stage,
    },
    source::{Part, Source},
};
use ed_map::entities::part_references;
use fancy_regex::Regex;
use sb_contract::{AppError, Result, TaskContext};
use sb_fields::Value;
use sb_io::Vector3;
use sb_maps::read::MapFile;
use sb_msb::{er, nr, Entry, Param};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

fn renamed(path: &str, name: &str) -> String {
    static PIECE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[mh][0-9]{6}").unwrap());
    static ASSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)AEG[0-9]{3}_[0-9]{3}").unwrap());
    let regex = if name.starts_with("AEG") { &*ASSET } else { &*PIECE };
    regex.replace_all(path, name).into_owned()
}

pub struct PartNames {
    used: BTreeSet<String>,
    next: BTreeMap<String, i32>,
}
impl PartNames {
    pub fn new<E: Entry>(parts: &Param<E>) -> Self {
        Self { used: parts.entries.iter().map(|p| p.name().to_ascii_lowercase()).collect(), next: BTreeMap::new() }
    }
    pub fn next(&mut self, model: &str) -> Result<(String, i32)> {
        let n = self.next.entry(model.to_ascii_lowercase()).or_default();
        loop {
            let id = *n;
            let name = format!("{model}_{id:04}");
            *n = n.checked_add(1).ok_or_else(|| AppError::invalid("No more free instance numbers."))?;
            if self.used.insert(name.to_ascii_lowercase()) {
                return Ok((name, id));
            }
        }
    }
}

macro_rules! clear_display {
    ($display:expr) => {{
        let d = $display;
        d.display_groups.fill(0);
        d.draw_groups.fill(0);
        d.alt_display_groups.fill(0);
        d.alt_draw_groups.fill(0);
        d.alt_display_groups_mask.fill(0);
        d.alt_draw_groups_mask.fill(0);
        d.use_alt_groups = 0;
        d.no_alt_group_merge = 0;
    }};
}

pub trait Target: Entry {
    type Model: Entry;
    fn original(msb: &MapFile) -> Option<(&Param<Self>, &Param<Self::Model>)>;
    fn plain(&self, route: Route) -> bool;
    fn reset(&mut self, hit: u8, filter: &mut HitFilter) -> Result<()>;
    fn model(&self, template: &Self::Model, name: &str) -> Self::Model;
    fn place(
        &self,
        source: &Part,
        offset: Vector3,
        model: &str,
        names: &mut PartNames,
        filter: &mut HitFilter,
    ) -> Result<Self>;
}

macro_rules! common {
    ($game:ident,$variant:ident) => {
        type Model = $game::models::Model;
        fn original(msb: &MapFile) -> Option<(&Param<Self>, &Param<Self::Model>)> {
            if let MapFile::$variant(m) = msb {
                Some((&m.parts, &m.models))
            } else {
                None
            }
        }
        fn model(&self, template: &Self::Model, name: &str) -> Self::Model {
            let mut m = template.clone();
            m.name = name.into();
            m.sib_path = renamed(&m.sib_path, name);
            if self.kind().name == "Asset" {
                if let (Some(from), Some(to)) = (self.model_name().and_then(|s| s.get(..6)), name.get(..6)) {
                    m.sib_path = replace(&m.sib_path, &format!(r"\{from}\"), &format!(r"\{to}\"));
                }
            }
            m
        }
        fn place(
            &self,
            source: &Part,
            offset: Vector3,
            model: &str,
            names: &mut PartNames,
            filter: &mut HitFilter,
        ) -> Result<Self> {
            let mut part = self.clone();
            (part.name, part.instance_id) = names.next(model)?;
            part.model_name = Some(model.to_owned());
            part.sib_path = renamed(&part.sib_path, model);
            part.position = source.position + offset;
            part.rotation = source.rotation;
            part.scale = source.scale;
            if ![part.position, part.rotation, part.scale]
                .iter()
                .all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite())
            {
                return Err(AppError::invalid(format!("Invalid transform on {}.", source.name)));
            }
            part.reset(source.hit, filter)?;
            // A donor part can point to parts from another map. Neither that link
            // nor a coincidental local match is valid for a newly placed model.
            for (path, _) in part_references(&part) {
                path.set(&mut part, Value::Null)?;
            }
            Ok(part)
        }
    };
}

impl Target for er::parts::Part {
    common!(er, ER);
    fn plain(&self, route: Route) -> bool {
        if route == Route::Ds3 {
            self.kind().name != "Asset" || self.entity_id == 0
        } else {
            self.entity_id == 0 && self.entity_group_ids.iter().all(|v| *v == 0)
        }
    }
    fn reset(&mut self, hit: u8, filter: &mut HitFilter) -> Result<()> {
        use er::parts::PartData;
        self.entity_id = 0;
        self.entity_group_ids.fill(0);
        let (display, groups) = match &mut self.data {
            PartData::MapPiece(p) => (&mut p.display_data_struct, None),
            PartData::Asset(p) => (&mut p.display_data_struct, Some(&mut p.display_group_struct)),
            PartData::Collision(p) => {
                p.hit_filter_id = filter.er(hit);
                (&mut p.display_data_struct, Some(&mut p.display_group_struct))
            }
            _ => return Err(AppError::invalid("Invalid ER part template.")),
        };
        clear_display!(display);
        if let Some(groups) = groups {
            groups.condition = -1;
            groups.disp_groups.fill(0);
        }
        Ok(())
    }
}

impl Target for nr::parts::Part {
    common!(nr, NR);
    fn plain(&self, _route: Route) -> bool {
        use nr::parts::PartData;
        let e = match &self.data {
            PartData::MapPiece(p) => &p.entity_data,
            PartData::Collision(p) => &p.entity_data,
            PartData::Asset(p) if p.entity_data.entity_id == 0 => &p.entity_data,
            _ => return false,
        };
        e.variation == -1 && e.random_appear_param_id == 0
    }
    fn reset(&mut self, _hit: u8, _filter: &mut HitFilter) -> Result<()> {
        use nr::parts::PartData;
        let (e, d) = match &mut self.data {
            PartData::MapPiece(p) => (&mut p.entity_data, &mut p.display_data),
            PartData::Collision(p) => {
                p.display_group_data.disp_groups.fill(0);
                (&mut p.entity_data, &mut p.display_data)
            }
            PartData::Asset(p) => {
                p.display_group_data.disp_groups.fill(0);
                let a = &mut p.unk_a8_data;
                a.scenario_placement_key0 = -1;
                a.scenario_placement_key1 = -1;
                a.scenario_placement_step = -1;
                (&mut p.entity_data, &mut p.display_data)
            }
            _ => return Err(AppError::invalid("Invalid NR part template.")),
        };
        e.entity_id = 0;
        e.entity_group_ids.fill(0);
        e.variation = -1;
        e.random_appear_param_id = 0;
        clear_display!(d);
        Ok(())
    }
}

pub struct Placement<'a> {
    pub source: &'a Source,
    pub request: &'a PortRequest,
    pub pair: PortPair,
    pub pieces: &'a Built,
    pub collision: &'a Summary,
    pub assets: &'a Names,
}

#[derive(Default)]
pub struct Placed {
    pub counts: BTreeMap<&'static str, usize>,
    pub models: BTreeSet<String>,
}

type Templates<P> = BTreeMap<&'static str, (P, <P as Target>::Model)>;

impl Placement<'_> {
    fn templates<P: Target>(
        &self,
        cx: &TaskContext,
        output: &Game,
        vanilla: &MapFile,
        stage: &mut Stage,
    ) -> Result<Templates<P>> {
        let mut out = Templates::<P>::new();
        let mut missing = vec!["MapPiece"];
        if !self.collision.numbers.is_empty() {
            missing.push("Collision");
        }
        if !self.assets.is_empty() {
            missing.push("Asset");
        }
        let mut collect = |msb: &MapFile, from: Option<&str>| -> Result<bool> {
            let (parts, models) = P::original(msb).ok_or_else(|| AppError::invalid("Mismatched donor map."))?;
            missing.retain(|&kind| {
                let Some(p) =
                    parts.of_kind(kind).find(|p| p.plain(self.pair.route)).or_else(|| parts.of_kind(kind).next())
                else {
                    return true;
                };
                let Some(m) = models.of_kind(kind).find(|m| Some(m.name()) == p.model_name()) else { return true };
                if let Some(map) = from {
                    stage.notes.push(format!("Using {} from {map} as the {kind} template.", p.name()));
                }
                out.insert(kind, (p.clone(), m.clone()));
                false
            });
            Ok(missing.is_empty())
        };
        if !collect(vanilla, None)? && self.pair.route != Route::Ds3 {
            for map in output.maps(false) {
                if map == self.request.target_map {
                    continue;
                }
                cx.check()?;
                let Some(bytes) = output.original(&output.msb_path(&map))? else { continue };
                let donor = MapFile::read(output.kind, &bytes, &output.options)?;
                if collect(&donor, Some(&map))? {
                    break;
                }
            }
        }
        if !out.contains_key("MapPiece") {
            return Err(AppError::not_found("No suitable map piece template in the target game."));
        }
        for kind in missing {
            stage.warnings.push(format!("No {kind} template found. These models have no placements."));
        }
        Ok(out)
    }

    pub fn add<P: Target>(
        &self,
        cx: &TaskContext,
        output: &Game,
        vanilla: &MapFile,
        stage: &mut Stage,
        parts: &mut Param<P>,
        models: &mut Param<P::Model>,
    ) -> Result<Placed> {
        let templates = self.templates::<P>(cx, output, vanilla, stage)?;
        let mut names = PartNames::new(parts);
        let mut placed = Placed::default();
        let mut filter = HitFilter::default();
        let [x, y, z] = self.request.offset;
        let offset = Vector3::new(x, y, z);
        let mut existing: BTreeSet<_> = models.entries.iter().map(|m| m.name().to_ascii_lowercase()).collect();
        for (kind, prefix, list, lookup) in [
            ("MapPiece", "m", &self.source.pieces, &self.pieces.numbers),
            ("Collision", "h", &self.source.collisions, &self.collision.numbers),
            ("Asset", "", &self.source.assets, self.assets),
        ] {
            let Some((template, donor)) = templates.get(kind) else { continue };
            for value in lookup.values() {
                let name = format!("{prefix}{value}");
                let key = name.to_ascii_lowercase();
                if !placed.models.insert(key.clone()) {
                    continue;
                }
                if !existing.insert(key) {
                    return Err(AppError::conflict(format!("The model {name} already exists in the destination map.")));
                }
                models.entries.push(template.model(donor, &name));
            }
            let count = placed.counts.entry(kind).or_default();
            for source in list {
                let Some(value) = lookup.get(&source.model.to_ascii_lowercase()) else { continue };
                let model = format!("{prefix}{value}");
                parts.entries.push(template.place(source, offset, &model, &mut names, &mut filter)?);
                *count += 1;
            }
            if *count > 0 {
                stage.notes.push(format!("Placed {count} {kind} parts."));
                if kind == "Collision" && self.pair.target == sb_contract::ProjectType::ER {
                    stage.notes.push(filter.summary());
                }
            }
        }
        Ok(placed)
    }
}
