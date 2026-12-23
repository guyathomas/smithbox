//! FMOD event projects whose events play sounds of banks with another name: `SoundFevCatalog.cs`.
//!
//! Dark Souls has two such projects for most of its banks, and Scholar of the First Sin has 16 in one binder. A bank's own
//! project, which has its name, isn't among them.

use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};
use sb_contract::Result;
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use sb_sound::{file_stem, FevFile};

use super::cached::Cached;
use super::files::{named, SoundFiles};

#[derive(Default)]
pub(super) struct EventProjects {
    projects: Vec<EventProject>,
    /// The projects of a bank, by its name in lower case.
    by_bank: IndexMap<String, Vec<usize>>,
}

pub(super) struct EventProject {
    /// `frpg.fev`, with a lower case ending like in C#.
    pub name: String,
    data: Vec<u8>,
    parsed: Cached<FevFile>,
}

impl SoundFiles {
    /// Reads every project of the game the first time. One that can't be read is left out.
    pub(super) fn event_projects(&self, check: &dyn Fn() -> Result<()>) -> Result<&EventProjects> {
        self.event_projects.get_or_build(check, || {
            let mut found = EventProjects::default();
            for path in &self.event_project_files {
                check()?;
                if let Err(error) = found.add_file(self, path) {
                    tracing::warn!("Couldn't read the event project {}: {error}", path.as_str());
                }
            }
            Ok(found)
        })
    }
}

impl EventProjects {
    fn add_file(&mut self, files: &SoundFiles, path: &VfsPath) -> Result<()> {
        let Some(data) = files.read(path)? else { return Ok(()) };
        if path.has_extension(".fev") {
            self.add(path.file_name(), data.to_vec());
            return Ok(());
        }
        for file in files.read_binder(&data)? {
            if let Some(name) = named(&file, ".fev").map(str::to_owned) {
                self.add(&name, file.bytes);
            }
        }
        Ok(())
    }

    fn add(&mut self, name: &str, data: Vec<u8>) {
        let own = file_stem(name);
        let mut seen = HashSet::new();
        for bank in FevFile::read_bank_names(&data).iter().filter(|bank| !bank.eq_ignore_ascii_case(own)) {
            let bank = to_lower_invariant(bank);
            if seen.insert(bank.clone()) {
                self.by_bank.entry(bank).or_default().push(self.projects.len());
            }
        }
        if !seen.is_empty() {
            self.projects.push(EventProject { name: format!("{own}.fev"), data, parsed: Cached::default() });
        }
    }

    /// Those with events for a bank, except its own.
    pub fn of_bank(&self, bank: &str) -> impl Iterator<Item = &EventProject> {
        let projects = self.by_bank.get(&to_lower_invariant(bank)).map_or(&[][..], |projects| projects);
        projects.iter().map(|project| &self.projects[*project])
    }

    /// All of them, by the first bank that has them: the first one with an event is the one that plays.
    pub fn all(&self) -> impl Iterator<Item = &EventProject> {
        let order: IndexSet<usize> = self.by_bank.values().flatten().copied().collect();
        order.into_iter().map(|project| &self.projects[project])
    }
}

impl EventProject {
    pub fn read(&self) -> Result<&FevFile> {
        self.parsed.get_or_build(&|| Ok(()), || Ok(FevFile::read(&self.data)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_come_by_their_first_bank() {
        let project = |name: &str| EventProject { name: name.to_owned(), data: Vec::new(), parsed: Cached::default() };
        // The first and the last one have a bank together
        let found = EventProjects {
            projects: ["a", "b", "c"].map(project).into(),
            by_bank: IndexMap::from([("x".to_owned(), vec![0, 2]), ("y".to_owned(), vec![1, 2])]),
        };
        assert_eq!(found.all().map(|project| project.name.as_str()).collect::<Vec<_>>(), ["a", "c", "b"]);
    }
}
