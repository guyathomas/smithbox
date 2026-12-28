use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_assets::{matbin, mtd};
use sb_contract::Part;
use sb_io::encoding::to_lower_invariant;
use sb_params::format_f32;

use super::{key_of, Entry, EntryList, EntryRef, Material, MaterialSource};

/// What the materials of each shader have in common (`MaterialTemplates.cs`), counted when it is asked for. Those of the
/// project count too, as they were when this was made.
#[derive(Debug, Default)]
pub struct Templates {
    materials: HashMap<Shader, Vec<Arc<Material>>>,
    counted: Mutex<HashMap<Shader, Arc<Vec<TemplateEntry>>>>,
}

/// The path is in lower case.
type Shader = (MaterialSource, String);

/// A param, sampler or texture as most materials of a shader have it. A sampler has no path, as each has another.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateEntry {
    pub list: EntryList,
    pub entry: Entry,
    /// How many times the materials have an entry of this name.
    pub count: usize,
}

impl Part for Templates {}

impl Templates {
    pub fn new<'a>(materials: impl IntoIterator<Item = &'a Arc<Material>>) -> Self {
        let mut shaders = HashMap::<_, Vec<_>>::new();
        for material in materials {
            shaders.entry(shader_of(material)).or_default().push(material.clone());
        }
        Self { materials: shaders, counted: Mutex::default() }
    }

    /// Number of materials used to build the shader template.
    pub fn material_count(&self, material: &Material) -> usize {
        self.materials.get(&shader_of(material)).map_or(0, Vec::len)
    }

    /// The params in the order in which they first come in a material of this shader, then the samplers or textures.
    pub fn entries(&self, source: MaterialSource, shader_path: &str) -> Arc<Vec<TemplateEntry>> {
        self.count(&(source, to_lower_invariant(shader_path)))
    }

    /// What all other materials of the shader have and this one doesn't. Nothing when there are no others.
    pub fn missing(&self, material: &Material) -> Vec<TemplateEntry> {
        let shader = shader_of(material);
        let count = self.materials.get(&shader).map_or(0, Vec::len);
        if count < 2 {
            return Vec::new();
        }
        let names: HashSet<_> = material.entries().map(|(list, _, entry)| (list, entry.name())).collect();
        // This one is counted too, and doesn't have it
        let is_missing = |entry: &&TemplateEntry| {
            entry.count >= count - 1 && !names.contains(&(entry.list, entry.entry.as_ref().name()))
        };
        self.count(&shader).iter().filter(is_missing).cloned().collect()
    }

    fn count(&self, shader: &Shader) -> Arc<Vec<TemplateEntry>> {
        if let Some(entries) = self.counted.lock().get(shader) {
            return entries.clone();
        }
        let materials = self.materials.get(shader).map_or(&[][..], Vec::as_slice);
        let list = |list: EntryList| common_entries(list, materials.iter().flat_map(move |m| m.list(list)));
        let mut entries = list(EntryList::Params);
        entries.extend(list(shader.0.texture_list()));
        let entries = Arc::new(entries);
        self.counted.lock().insert(shader.clone(), entries.clone());
        entries
    }
}

fn shader_of(material: &Material) -> Shader {
    (material.source(), to_lower_invariant(material.shader_path()))
}

/// One entry for each name, in the order in which the names first come.
fn common_entries<'a>(list: EntryList, entries: impl Iterator<Item = EntryRef<'a>>) -> Vec<TemplateEntry> {
    let mut by_name = IndexMap::<&str, Vec<EntryRef>>::new();
    for entry in entries {
        by_name.entry(entry.name()).or_default().push(entry);
    }
    let common = |(name, entries): (&str, Vec<EntryRef>)| {
        let count = entries.len();
        let entry = match entries[0] {
            EntryRef::MtdParam(_) | EntryRef::MatbinParam(_) => {
                let type_of = |entry: &EntryRef| entry.value().and_then(|value| value.value_type());
                let of_type = commonest(&entries, type_of);
                commonest(&of_type, |entry| entry.value().map(|value| value.signature()))[0].to_owned()
            }
            EntryRef::Sampler(_) => {
                // 0 and -0 are one here and so is every NaN, as for .NET when it compares vectors
                let part = |value: f32| match value {
                    0.0 => 0,
                    value if value.is_nan() => f32::NAN.to_bits(),
                    value => value.to_bits(),
                };
                let unk14 = |entry: &EntryRef| match entry {
                    EntryRef::Sampler(sampler) => (part(sampler.unk14.x), part(sampler.unk14.y)),
                    _ => (0, 0),
                };
                commonest(&entries, unk14)[0].to_owned()
            }
            EntryRef::Texture(_) => commonest(&entries, texture_key)[0].to_owned(),
        };
        let entry = match entry {
            Entry::MatbinParam(param) => Entry::MatbinParam(matbin::Param { key: key_of(name), ..param }),
            Entry::Sampler(sampler) => {
                Entry::Sampler(matbin::Sampler { key: key_of(name), path: String::new(), ..sampler })
            }
            entry => entry,
        };
        TemplateEntry { list, entry, count }
    };
    by_name.into_iter().map(common).collect()
}

/// Those with the key that most have. Of several such keys the one that comes first.
fn commonest<'a, K: Hash + Eq>(entries: &[EntryRef<'a>], key: impl Fn(&EntryRef<'a>) -> K) -> Vec<EntryRef<'a>> {
    let mut groups = IndexMap::<K, Vec<EntryRef>>::new();
    for entry in entries {
        groups.entry(key(entry)).or_default().push(*entry);
    }
    let most = groups.values().map(Vec::len).max();
    groups.into_values().find(|group| Some(group.len()) == most).unwrap_or_default()
}

fn texture_key(entry: &EntryRef) -> String {
    let EntryRef::Texture(texture) = entry else { return String::new() };
    let mtd::Texture { extended, uv_number, shader_data_index, path, unk_floats, .. } = texture;
    let floats: Vec<_> = unk_floats.iter().map(|value| format_f32(*value)).collect();
    format!("{extended}|{uv_number}|{shader_data_index}|{path}|{}", floats.join(","))
}
