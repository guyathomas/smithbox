//! Game paths and fixed-width model identifiers. An object can change
//! group, but it cannot become an AEG (or change the width of its ID).
use sb_contract::{AppError, ProjectType, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub(super) const GEOMETRY: &[&str] =
    &[".geombnd.dcx", "_h.geomhkxbnd.dcx", "_l.geomhkxbnd.dcx", "_h.geomhkx.dcx", "_l.geomhkx.dcx"];

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) enum Layout {
    Aeg,
    Ac6Environment,
    Object,
}

impl Layout {
    pub fn of(game: ProjectType) -> Option<Self> {
        use ProjectType::*;
        match game {
            ER | NR => Some(Self::Aeg),
            AC6 => Some(Self::Ac6Environment),
            DS3 | SDT | BB | DS1R => Some(Self::Object),
            _ => None,
        }
    }
    pub fn suffixes(self) -> &'static [&'static str] {
        if self == Self::Object {
            &[".objbnd.dcx"]
        } else {
            GEOMETRY
        }
    }
    pub fn folder(self, name: &str) -> String {
        match self {
            Self::Object => "/obj/".to_owned(),
            Self::Ac6Environment => "/asset/environment/geometry/".to_owned(),
            Self::Aeg => format!("/asset/aeg/{}/", name[..6].to_ascii_lowercase()),
        }
    }
    pub fn path(self, name: &str, suffix: &str) -> String {
        format!("{}{}{suffix}", self.folder(name), name.to_ascii_lowercase())
    }
    pub fn model(self, name: &str) -> String {
        self.path(name, self.suffixes()[0])
    }
    pub fn tpf(self, container: &str, low: bool) -> String {
        let file = format!("{}{}.tpf.dcx", container.to_ascii_lowercase(), if low { "_l" } else { "" });
        if self == Self::Ac6Environment {
            format!("/asset/environment/texture/{file}")
        } else {
            format!("/asset/aet/{}/{file}", &file[..6])
        }
    }
    pub fn normalize(self, source: &str) -> Result<String> {
        let name = source.trim().to_ascii_lowercase();
        let valid = if self == Self::Object { object(&name) } else { grouped(&name, "aeg") };
        if !valid {
            return Err(AppError::invalid("Invalid model name for this game"));
        }
        Ok(name)
    }
    pub fn target(self, source: &str, requested: &str) -> Result<String> {
        let name = self.normalize(requested)?;
        if source.len() != name.len() || name.eq_ignore_ascii_case(source) {
            return Err(AppError::invalid("Use a different model ID of the same width"));
        }
        Ok(name)
    }
    pub fn param(self) -> &'static str {
        if self == Self::Object {
            "ObjectParam"
        } else {
            "AssetEnvironmentGeometryParam"
        }
    }
    pub fn display(self, name: &str) -> String {
        if self == Self::Object {
            name.to_ascii_lowercase()
        } else {
            name.to_ascii_uppercase()
        }
    }
    pub fn candidates(self, source: &str, group: Option<u16>) -> impl Iterator<Item = String> {
        let obj = self == Self::Object;
        let id = row(source);
        let order = if obj { 10_000 } else { 1_000 };
        let (first, count, start) = match group.filter(|_| source.len() != 5) {
            Some(g) => {
                let first = i32::from(g.min(999)) * 1000;
                (first, 1000, first)
            }
            None => (id / order * order, order, id + 1),
        };
        let width = source.len() - 1;
        (start..first + count).chain((first..start).rev()).map(move |v| {
            if obj {
                format!("o{v:0width$}")
            } else {
                format!("aeg{:03}_{:03}", v / 1000, v % 1000)
            }
        })
    }
}

fn digits(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_digit)
}
fn object(s: &str) -> bool {
    matches!(s.len(), 5 | 7) && s.starts_with(['o', 'O']) && digits(&s.as_bytes()[1..])
}
pub(super) fn grouped(name: &str, prefix: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 10
        && b[..3].eq_ignore_ascii_case(prefix.as_bytes())
        && b[6] == b'_'
        && digits(&b[3..6])
        && digits(&b[7..])
}
/// Only for a normalized model or container.
pub(super) fn row(name: &str) -> i32 {
    if object(name) {
        name[1..].parse().unwrap()
    } else {
        name[3..6].parse::<i32>().unwrap() * 1000 + name[7..].parse::<i32>().unwrap()
    }
}
pub(super) fn stem(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(base, _)| base)
}
pub(super) fn container(path: &str) -> Option<String> {
    let file = path.rsplit(['\\', '/']).next()?.get(..10)?;
    grouped(file, "aet").then(|| file.to_ascii_lowercase())
}
pub(super) fn replace(text: &str, old: &str, new: &str) -> String {
    if old.is_empty() || old.len() != new.len() || !old.is_ascii() || !new.is_ascii() {
        return text.to_owned();
    }
    let mut patched = text.as_bytes().to_vec();
    let lower = text.to_ascii_lowercase();
    for (start, _) in lower.match_indices(&old.to_ascii_lowercase()) {
        for (out, b) in patched[start..].iter_mut().zip(new.bytes()) {
            *out = if out.is_ascii_uppercase() { b.to_ascii_uppercase() } else { b.to_ascii_lowercase() };
        }
    }
    String::from_utf8(patched).expect("only replaces ASCII by ASCII")
}
pub(super) fn retarget(path: &str, old: &str, new: &str) -> String {
    let mut result = replace(path, old, new);
    if old[..6] != new[..6] {
        for s in ['\\', '/'] {
            result = replace(&result, &format!("{s}{}{s}", &old[..6]), &format!("{s}{}{s}", &new[..6]));
        }
    }
    result
}
pub(super) fn object_path(path: &str, new: &str, variant: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    let ext = file.rfind('.').map_or("", |i| &file[i..]);
    let group = if variant.len() == 7 { format!("{}\\", &variant[..3]) } else { String::new() };
    let root = path.to_ascii_lowercase().find("\\model\\").map_or("N:\\data\\Model\\", |i| &path[..i + 7]);
    format!("{root}obj\\{group}{variant}\\tex\\{new}{ext}")
}
pub(super) fn object_texture(name: &str, old: &str, new: &str) -> String {
    if name.to_ascii_lowercase().contains(&old.to_ascii_lowercase()) {
        replace(name, old, new)
    } else {
        format!("{new}_{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linked_reference_names() {
        let v: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/variant/names.json")).unwrap();
        let name = "aeg001_379";
        assert_eq!(v["AssetRow"], row(name));
        assert_eq!(v["ObjectRow"], row("o120045"));
        assert_eq!(v["Aet"], Layout::Aeg.tpf("aet012_343", false));
        assert_eq!(v["Low"], Layout::Ac6Environment.tpf("aet999_007", true));
        assert_eq!(
            v["Paths"],
            serde_json::json!([
                Layout::Aeg.model(name),
                Layout::Ac6Environment.model(name),
                Layout::Object.model("o120045")
            ])
        );
        assert_eq!(container(r"N:\AET012_345_a.tga").as_deref(), Some("aet012_345"));
        assert_eq!(object_texture("STONE_n", "o1101", "o1234"), "o1234_STONE_n");
    }
    #[test]
    fn candidates_obey_object_and_asset_group_rules() {
        assert_eq!(
            Layout::Aeg.candidates("aeg123_998", None).take(3).collect::<Vec<_>>(),
            ["aeg123_999", "aeg123_998", "aeg123_997"]
        );
        assert_eq!(Layout::Object.candidates("o1101", Some(912)).next().unwrap(), "o1102");
        assert_eq!(Layout::Object.candidates("o110100", Some(912)).next().unwrap(), "o912000");
        assert_eq!(Layout::Aeg.candidates("aeg001_111", Some(998)).next().unwrap(), "aeg998_000");
        for invalid in ["aeg001_0023", "aeg001_0/2", "o11012", "aet001_002", "ééééé", "o1/12"] {
            for layout in [Layout::Object, Layout::Aeg] {
                assert!(layout.normalize(invalid).is_err())
            }
        }
        assert!(Layout::Object.target("o1101", "o120001").is_err());
    }
}
