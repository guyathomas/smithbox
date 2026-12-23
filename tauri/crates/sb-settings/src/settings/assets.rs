use std::env;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The files that come with the program.
pub struct Assets;

struct Roots {
    assets: PathBuf,
    /// The rewrite's own files.
    tauri: PathBuf,
}

const SOURCE_ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/Smithbox.Data/Assets");
const SOURCE_TAURI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");

impl Assets {
    /// A file or folder of the assets, with `/` between the parts: `PARAM/ER/Defs`. It need not exist.
    ///
    /// They are in the folder `SMITHBOX_ASSETS` names, in `Assets` beside the program, or, in development, in
    /// `src/Smithbox.Data/Assets`. `Tauri/...` is what only the rewrite has: `tauri/assets` in development.
    pub fn path(path: &str) -> PathBuf {
        static ROOTS: OnceLock<Roots> = OnceLock::new();
        ROOTS.get_or_init(Roots::find).path(path)
    }
}

impl Roots {
    fn find() -> Self {
        let chosen = env::var_os("SMITHBOX_ASSETS").filter(|folder| !folder.is_empty()).map(PathBuf::from);
        let program = env::current_exe().ok().and_then(|program| program.parent().map(Path::to_owned));
        Self::among(chosen, &program.unwrap_or_default(), Path::new(SOURCE_ASSETS), Path::new(SOURCE_TAURI))
    }

    fn among(chosen: Option<PathBuf>, program: &Path, source: &Path, source_tauri: &Path) -> Self {
        let beside = program.join("Assets");
        let assets = match chosen {
            Some(folder) => folder,
            None if !beside.is_dir() && source.is_dir() => source.to_owned(),
            None => beside,
        };
        // `SMITHBOX_ASSETS` may be the folder of the C# program, which has none
        let packaged = assets.join("Tauri");
        let tauri = if !packaged.is_dir() && source_tauri.is_dir() { source_tauri.to_owned() } else { packaged };
        Self { assets, tauri }
    }

    fn path(&self, path: &str) -> PathBuf {
        let mut parts = path.split('/').filter(|part| !part.is_empty()).peekable();
        let mut full = match parts.next_if_eq(&"Tauri") {
            Some(_) => self.tauri.clone(),
            None => self.assets.clone(),
        };
        full.extend(parts);
        full
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_assets_are_found_in_every_layout() {
        let base = env::temp_dir().join(format!("sb-settings-assets-{}", std::process::id()));
        let (program, source, own) = (base.join("bin"), base.join("source"), base.join("tauri"));
        for folder in [&program, &source, &own] {
            fs::create_dir_all(folder).unwrap();
        }
        let find = |chosen| Roots::among(chosen, &program, &source, &own);

        // Development
        let roots = find(None);
        assert_eq!(roots.path("PARAM/ER/Defs"), source.join("PARAM").join("ER").join("Defs"));
        assert_eq!(roots.path("Tauri/Localization"), own.join("Localization"));
        assert_eq!(roots.path("Tauri"), own);
        assert_eq!(roots.path("TauriX/a"), source.join("TauriX").join("a"));

        // The folder of the C# program
        let other = base.join("other");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(find(Some(other.clone())).path("Themes"), other.join("Themes"));
        assert_eq!(find(Some(other)).path("Tauri/a"), own.join("a"));

        // Unpacked: beside the program, whatever else is there
        fs::create_dir_all(program.join("Assets/Tauri")).unwrap();
        assert_eq!(find(None).path("Themes"), program.join("Assets").join("Themes"));
        assert_eq!(find(None).path("Tauri/a"), program.join("Assets").join("Tauri").join("a"));

        // No assets at all: the message should name the folder beside the program, not one of the build machine
        let missing = Roots::among(None, &base.join("none"), &base.join("no-source"), &base.join("no-own"));
        assert_eq!(missing.path("Tauri/a"), base.join("none").join("Assets").join("Tauri").join("a"));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn this_checkout_has_both() {
        assert!(Assets::path("Localization/Languages.json").is_file());
        assert!(Assets::path("Tauri/Localization/English").is_dir());
    }
}
