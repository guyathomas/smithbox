//! Prefer opaque materials. Retain paths that reference common assets, and
//! prevent a shell copied between areas from loading the old area's textures.
use fancy_regex::Regex;
use std::sync::LazyLock;

static SPECIAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)sky|water|glass|translucent|decal|edge|fog|cloud|moon|ocean|foliage|grass|leaf|tree|_alp|\[.*?alp")
        .unwrap()
});
static AREA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[\\/]map[\\/]m\d\d[\\/]").unwrap());
static ALBEDO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(.*[\\/])map[\\/]m\d\d[\\/]tex[\\/][^\\/]*?(\.\w+)?$").unwrap());

pub fn plain(name: &str, material: &str) -> bool {
    ![name, material].into_iter().any(|s| SPECIAL.is_match(s).unwrap_or(true))
}

pub struct Paths<'a> {
    area: String,
    same: bool,
    albedo: Option<&'a str>,
}

impl<'a> Paths<'a> {
    pub fn new(from: &str, to: &str, albedo: Option<&'a str>) -> Self {
        Self { area: to.to_ascii_lowercase(), same: from.eq_ignore_ascii_case(to), albedo }
    }

    pub fn retarget(&mut self, param: &str, path: &mut String) {
        let param = param.to_ascii_lowercase();
        if param.contains("diffuse") || param.contains("albedo") {
            if let Some(name) = self.albedo.take() {
                *path = albedo_path(path, &self.area, name);
                return;
            }
        }
        if !self.same && AREA.is_match(path).unwrap_or(true) {
            path.clear();
        }
    }
}

fn albedo_path(template: &str, area: &str, name: &str) -> String {
    if let Ok(Some(found)) = ALBEDO.captures(template) {
        let ext = found.get(2).map_or(".tif", |s| s.as_str());
        return format!(r"{}map\{area}\tex\{name}{ext}", &found[1]);
    }
    let start = template.to_ascii_lowercase().find(r"\data\");
    let root = start.map_or(r"N:\data\", |offset| &template[..offset + 6]);
    format!(r"{root}Model\map\{area}\tex\{name}.tif")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replace_only_the_first_albedo_and_keep_shared_references() {
        let mut paths = Paths::new("m11", "M25", Some("black"));
        let mut values =
            [r"X:\data\obj\wood.tga", r"E:\map\m11\tex\shadow.dds", r"E:\map\Common\tex\shadow.dds"].map(str::to_owned);
        for s in &mut values {
            paths.retarget("g_Diffuse", s)
        }
        assert_eq!(values, [r"X:\data\Model\map\m25\tex\black.tif", "", r"E:\map\Common\tex\shadow.dds"]);
        assert_eq!(albedo_path(r"D:/data/MAP/m11/TeX/stone", "m25", "black"), r"D:/data/map\m25\tex\black.tif");
        assert_eq!(albedo_path("stone", "m25", "black"), r"N:\data\Model\map\m25\tex\black.tif");
        assert!(plain("stone", "rock.matxml"));
        assert!(!plain("cloth[Rds_Alp]", "rock.matxml"));
    }
}
