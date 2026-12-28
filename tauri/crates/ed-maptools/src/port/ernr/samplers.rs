//! Match exact shader parameter names, then named roles, then texture kind and layer.
//! An AET container can tie a normal, metallic or emissive map to its albedo.
use super::super::game::leaf;
use sb_assets::matbin::Sampler;
use std::collections::BTreeSet;

pub use super::super::textures::container;

fn parse(name: &str, array: bool) -> Option<(usize, &str)> {
    let (_, rest) =
        name.split_once("Texture2D_").or_else(|| array.then(|| name.split_once("Texture2DArray_")).flatten())?;
    let (index, role) = rest.split_once('_')?;
    Some((index.parse().ok()?, role))
}
fn role(name: &str) -> Option<&str> {
    parse(name, false).map(|(_, s)| s).filter(|s| !s.is_empty())
}
fn kind(name: &str) -> Option<(&'static str, usize)> {
    let (n, role) = parse(name, true)?;
    let lower = role.to_ascii_lowercase();
    let tag = if lower.contains("albedo") {
        "A"
    } else if lower.contains("normal") {
        "N"
    } else if lower.contains("metallic") {
        "M"
    } else if lower.contains("emissive") {
        "E"
    } else if lower.contains("mask") || lower.contains("blendedge") {
        "B"
    } else {
        return None;
    };
    Some((tag, n))
}

pub struct Layers(Vec<Option<(&'static str, usize)>>);

impl Layers {
    pub fn new(source: &[Sampler]) -> Self {
        let mut layers = vec![None; source.len()];
        let mut known = source
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.path.is_empty())
            .filter_map(|(i, s)| kind(&s.r#type).map(|(role, n)| (i, role, n)))
            .collect::<Vec<_>>();
        known.sort_by_key(|&(_, _, n)| n);
        let matching = |tag: &str| known.iter().filter(|(_, t, _)| *t == tag).map(|(i, _, _)| *i).collect::<Vec<_>>();
        let albedos = matching("A");
        let path = |i: usize| {
            let p = leaf(&source[i].path);
            container(p).unwrap_or(p)
        };
        for tag in ["A", "B", "N", "M", "E"] {
            let mut left = matching(tag);
            if tag == "A" || tag == "B" || albedos.is_empty() {
                for (layer, idx) in left.into_iter().enumerate() {
                    layers[idx] = Some((tag, layer));
                }
                continue;
            }
            let mut holes = vec![];
            for (layer, &i) in albedos.iter().enumerate() {
                if let Some(n) = left.iter().position(|&idx| path(idx).eq_ignore_ascii_case(path(i))) {
                    layers[left.remove(n)] = Some((tag, layer));
                } else {
                    holes.push(layer);
                }
            }
            for (layer, idx) in holes.into_iter().zip(left) {
                layers[idx] = Some((tag, layer));
            }
        }
        Self(layers)
    }

    pub fn choose(&self, source: &[Sampler], used: &BTreeSet<usize>, target: &str) -> Option<usize> {
        let free = || source.iter().enumerate().filter(|(i, _)| !used.contains(i));
        if let Some((i, _)) = free().find(|(_, s)| s.r#type == target) {
            return Some(i);
        }
        if let Some(r) = role(target) {
            if let Some((i, _)) = free().find(|(_, s)| role(&s.r#type) == Some(r)) {
                return Some(i);
            }
        }
        let (tag, _) = kind(target)?;
        let layer = target.rsplit_once('_').and_then(|(_, n)| n.parse().ok()).unwrap_or_default();
        free().find_map(|(i, _)| (self.0[i] == Some((tag, layer))).then_some(i))
    }
}
