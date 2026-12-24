use std::collections::{BTreeMap, HashMap, HashSet};

use sb_contract::Result;
use sb_mapfiles::{breakgeom, breakobj2, BreakGeom, BreakObj, BreakObj2};

use super::templates::TemplateLibrary;

/// The files of a map in Elden Ring and Nightreign, one for each level of detail.
pub const LODS: usize = 3;

/// An object of a map as its break data sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakPart {
    pub name: String,
    pub model: String,
    /// `ObjectInstanceID` in Dark Souls II, `InstanceID` in Elden Ring and Nightreign. The other games have none.
    pub id: i32,
}

/// What the game has of a map.
#[derive(Debug, Clone, Copy)]
pub struct Vanilla<'a, F> {
    /// The objects of its map. `None` when the game doesn't have the map.
    pub parts: Option<&'a [BreakPart]>,
    pub file: F,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Objects that have the data of the game's file.
    pub kept: usize,
    /// Objects that got a copy of another one with their model.
    pub added: usize,
}

/// The number that break data has for an asset model such as `AEG231_021` (`TryGetAssetModelID`).
pub fn asset_model_id(model: &str) -> Option<i32> {
    let number =
        |digits: &str| digits.bytes().all(|c| c.is_ascii_digit()).then(|| digits.parse::<i32>().ok()).flatten();
    if !model.is_ascii() || model.len() != 10 || !model[..3].eq_ignore_ascii_case("AEG") || &model[6..7] != "_" {
        return None;
    }
    Some(BreakGeom::ASSET_MODEL_ID_BASE + number(&model[3..6])? * 1000 + number(&model[7..])?)
}

/// The game's objects by name, of equal ones the first.
struct VanillaParts<'a>(HashMap<&'a str, (usize, &'a BreakPart)>);

impl<'a> VanillaParts<'a> {
    fn new(parts: Option<&'a [BreakPart]>) -> Self {
        let mut by_name = HashMap::new();
        for (index, part) in parts.unwrap_or_default().iter().enumerate() {
            by_name.entry(part.name.as_str()).or_insert((index, part));
        }
        Self(by_name)
    }

    /// The place of the object of the game that this one still is. Only the name and the model count: one that was
    /// moved keeps its data.
    fn unchanged(&self, part: &BreakPart) -> Option<usize> {
        let (index, vanilla) = self.0.get(part.name.as_str())?;
        (part.model.eq_ignore_ascii_case(&vanilla.model) && part.id == vanilla.id).then_some(*index)
    }
}

/// The file of a map in Demon's Souls, Dark Souls, Bloodborne and Dark Souls III (`BuildBreakObj`). It has a place for
/// each object, in their order.
pub fn break_obj(
    parts: &[BreakPart],
    vanilla: Vanilla<Option<&BreakObj>>,
    library: &TemplateLibrary,
) -> (BreakObj, Counts) {
    let format = vanilla.file.map_or_else(|| library.format(), |file| BreakObj { objects: Vec::new(), ..*file });
    // Its places only mean something with the map that it was made for
    let fits = |file: &&BreakObj| vanilla.parts.is_some_and(|parts| parts.len() == file.objects.len());
    let file = vanilla.file.filter(fits);
    let vanilla = VanillaParts::new(vanilla.parts.filter(|_| file.is_some()));
    let mut counts = Counts::default();
    let of_part = |part: &BreakPart| {
        if let (Some(file), Some(index)) = (file, vanilla.unchanged(part)) {
            let pieces = file.objects[index].clone();
            counts.kept += usize::from(pieces.is_some());
            return pieces;
        }
        let pieces = library.object(&part.model).cloned();
        counts.added += usize::from(pieces.is_some());
        pieces
    };
    let objects = parts.iter().map(of_part).collect();
    (BreakObj { objects, ..format }, counts)
}

/// The file of a map in Dark Souls II (`BuildBreakObj2`). An object without an `ObjectInstanceID` can't be in it.
pub fn break_obj2(
    parts: &[BreakPart],
    vanilla: Vanilla<Option<&BreakObj2>>,
    library: &TemplateLibrary,
) -> (BreakObj2, Counts) {
    let file = vanilla.file.map(|file| file.entries.as_slice()).unwrap_or_default();
    let mut entries = HashMap::new();
    for entry in file {
        entries.entry(entry.object_instance_id).or_insert(entry);
    }
    // The game's files also have entries with an ID of 0, which belong to no object
    let owned = vanilla.parts.unwrap_or_default().iter().filter(|part| part.id != 0);
    let owned: HashSet<_> = owned.map(|part| part.id as u32).collect();

    let vanilla = VanillaParts::new(vanilla.parts);
    let (mut built, mut counts) = (HashMap::new(), Counts::default());
    for part in parts {
        let id = part.id as u32;
        if id == 0 || built.contains_key(&id) {
            continue;
        }
        if vanilla.unchanged(part).is_some() {
            if let Some(entry) = entries.get(&id) {
                built.insert(id, (*entry).clone());
                counts.kept += 1;
            }
        } else if let Some(entry) = library.object2(&part.model) {
            built.insert(id, breakobj2::Entry { object_instance_id: id, ..entry.clone() });
            counts.added += 1;
        }
    }

    // In the order of the game's file, and then the new ones in that of the map
    let mut result = Vec::with_capacity(file.len() + counts.added);
    for entry in file {
        if let Some(kept) = built.remove(&entry.object_instance_id) {
            result.push(kept);
        } else if !owned.contains(&entry.object_instance_id) {
            result.push(entry.clone());
        }
    }
    result.extend(parts.iter().filter_map(|part| built.remove(&(part.id as u32))));
    (BreakObj2 { entries: result }, counts)
}

/// The files of a map in Elden Ring and Nightreign (`BuildBreakGeom`). `None` for one that the map shouldn't have.
pub fn break_geom(
    map: &str,
    parts: &[BreakPart],
    vanilla: Vanilla<&[Option<BreakGeom>; LODS]>,
    library: &TemplateLibrary,
) -> Result<([Option<BreakGeom>; LODS], Counts)> {
    let files = vanilla.file;
    let mut entries = HashMap::new();
    for (lod, file) in files.iter().enumerate() {
        for entry in file.iter().flat_map(|file| &file.entries) {
            entries.entry((entry.model_id, entry.instance_id)).or_insert((lod, entry));
        }
    }
    let owned = vanilla.parts.unwrap_or_default().iter();
    let owned: HashSet<_> = owned.filter_map(|part| Some((asset_model_id(&part.model)?, part.id))).collect();

    let vanilla = VanillaParts::new(vanilla.parts);
    // Nightreign has many entries of Elden Ring that belong to no asset. They stay
    let unowned = entries.iter().filter(|(key, _)| !owned.contains(key));
    let mut built: BTreeMap<_, _> = unowned.map(|(key, (lod, entry))| (*key, (*lod, (*entry).clone()))).collect();
    let mut counts = Counts::default();
    for part in parts {
        let Some(model_id) = asset_model_id(&part.model) else { continue };
        let key = (model_id, part.id);
        if built.contains_key(&key) {
            continue;
        }
        if vanilla.unchanged(part).is_some() {
            if let Some((lod, entry)) = entries.get(&key) {
                built.insert(key, (*lod, (*entry).clone()));
                counts.kept += 1;
            }
        } else if let Some(pieces) = library.asset(model_id) {
            let entry = breakgeom::Entry { model_id, instance_id: part.id, pieces: pieces.clone(), ..<_>::default() };
            built.insert(key, (library.asset_lod(model_id), entry));
            counts.added += 1;
        }
    }

    let mut by_lod: [Vec<_>; LODS] = Default::default();
    for (lod, entry) in built.into_values() {
        by_lod[lod].push(entry);
    }
    let is_open_world = map.starts_with("m60") || map.starts_with("m61");
    let mut result: [Option<BreakGeom>; LODS] = Default::default();
    for (lod, entries) in by_lod.into_iter().enumerate() {
        result[lod] = match &files[lod] {
            Some(file) => Some(BreakGeom { entries, ..*file }),
            // Every map has the first, and those of the open world have all
            None if lod == 0 || is_open_world || !entries.is_empty() => {
                let mut file = BreakGeom { entries, ..BreakGeom::default() };
                file.set_map_id(map)?;
                Some(file)
            }
            None => None,
        };
    }
    Ok((result, counts))
}
