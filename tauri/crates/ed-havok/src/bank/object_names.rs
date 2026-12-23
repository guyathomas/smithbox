use std::path::Path;

use indexmap::IndexMap;
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::Assets;

use super::names::stem;
use super::{Category, HavokBank, HavokBinder, Source};
use crate::doc_model::{Alias, FileAliases};

/// Where a project keeps its files. One with the name of a file of the app replaces that.
const FOLDER: &str = "/.smithbox/Project/HAVOK/Aliases";

/// The names that users gave to the objects of Havok files (`HavokData.cs`).
#[derive(Debug, Default)]
pub struct ObjectNames {
    files: Vec<FileAliases>,
}

impl ObjectNames {
    /// Reads those of the app and those of the project. The other answer is what couldn't be read.
    pub(super) fn load(model: &ProjectModel) -> (Self, Vec<(String, AppError)>) {
        let mut files: IndexMap<String, (String, Result<Vec<u8>>)> = IndexMap::new();
        let mut problems = Vec::new();
        let folder = Assets::path("HAVOK/Aliases").join(model.descriptor.project_type.folder());
        for (name, path) in list(&folder) {
            let data = std::fs::read(&path).map_err(AppError::from);
            files.insert(to_lower_invariant(&name), (path.display().to_string(), data));
        }
        let project = model.files.project();
        match VfsPath::new(FOLDER).and_then(|folder| Ok((project.list(&folder)?, folder))) {
            Ok((listed, folder)) => {
                for file in listed.into_iter().filter(|file| !file.is_folder && is_json(&file.name)) {
                    let read = folder.join(&file.name).and_then(|path| Ok(project.read(&path)?.to_vec()));
                    files.insert(to_lower_invariant(&file.name), (format!("{folder}/{}", file.name), read));
                }
            }
            Err(error) => problems.push((FOLDER.to_owned(), error)),
        }
        let mut names = Self::default();
        for (path, data) in files.into_values() {
            match data.and_then(|data| FileAliases::read(&data)) {
                Ok(aliases) => names.files.push(aliases),
                Err(error) => problems.push((path, error)),
            }
        }
        (names, problems)
    }

    /// The name of an object, by its name in the Havok file and that of the file in its binder.
    pub fn name(&self, file: &str, object: &str) -> Option<&str> {
        self.files.iter().find(|aliases| aliases.path == file)?.name(object)
    }

    /// The answer is all names of the file.
    fn set(&mut self, file: &str, object: &str, name: &str) -> &FileAliases {
        let index = self.files.iter().position(|aliases| aliases.path == file).unwrap_or_else(|| {
            self.files.push(FileAliases { path: file.to_owned(), aliases: Vec::new() });
            self.files.len() - 1
        });
        let aliases = &mut self.files[index].aliases;
        if !aliases.iter().any(|alias| alias.id == object) {
            aliases.push(Alias { id: object.to_owned(), name: String::new() });
        }
        aliases.iter_mut().filter(|alias| alias.id == object).for_each(|alias| name.clone_into(&mut alias.name));
        &self.files[index]
    }
}

/// The files of a folder, by name. None when there is no such folder.
fn list(folder: &Path) -> Vec<(String, std::path::PathBuf)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())));
    let mut files: Vec<_> = files.filter(|(name, _)| is_json(name)).collect();
    files.sort();
    files
}

fn is_json(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".json")
}

/// `Behavior-c0000-c0000.json` (`HavokData.GetNiceFileName`).
fn alias_file(category: Category, binder: &HavokBinder, file: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("{FOLDER}/{category}-{}-{}.json", binder.name, stem(stem(file))))
}

/// Gives an object a name, by its name in the Havok file, and writes that into the project at once. There is no undo, as in
/// C#. With its developer tools C# writes into the program's source instead, which is for `havok-dev-tools`.
pub fn set_object_name(cx: &TaskContext, category: Category, file: u32, object: &str, name: &str) -> Result<()> {
    let target = |project: &Project| -> Result<_> {
        let (binder, entry) = project.parts.get::<HavokBank>()?.file(file)?;
        Ok((alias_file(category, binder, &entry.name)?, entry.name.clone()))
    };
    let (files, (path, internal)) = cx.read(|project| Ok((Source::of(project)?.files, target(project)?)))?;
    // Before the project is locked, so that two names given one after the other are written in this order
    let reservation = files.reserve(std::slice::from_ref(&path));
    let text = cx.edit(|project| {
        let bank = project.parts.get_mut::<HavokBank>()?;
        bank.names.set(&internal, object, name).write()
    })?;
    reservation.run(|| files.write(&path, text.as_bytes(), &WriteOptions::NO_COPIES))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_objects() {
        let mut names = ObjectNames::default();
        assert_eq!(names.name("a", "Root"), None);
        names.set("a", "Root", "x");
        assert_eq!(names.set("a", "Idle", "y").aliases.len(), 2);
        names.set("a", "Root", "z");
        names.set("b", "Root", "w");
        let found = [("a", "Root"), ("a", "Idle"), ("b", "Root")].map(|(file, object)| names.name(file, object));
        assert_eq!(found, [Some("z"), Some("y"), Some("w")]);
        assert_eq!(names.name("b", "Idle"), None);
    }
}
