//! Soapstone file names use a language enum and FMG type. The Text
//! Editor identifies a binder entry by number, or a loose file by name.
use super::*;
use ed_text::text_core::{language_name, Container, FmgDoc, TextBanks};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Copy)]
struct Table {
    key: &'static str,
    base: &'static str,
    category: &'static str,
    name: &'static str,
    number: i32,
}
#[derive(Default)]
struct Game {
    files: Vec<Table>,
    languages: Vec<(&'static str, &'static str)>,
}
static TABLES: LazyLock<HashMap<&'static str, Game>> = LazyLock::new(|| {
    let mut data = HashMap::<_, Game>::new();
    let mut game = "";
    for row in include_str!("fmg.tsv").lines() {
        let cells = row.split('\t').collect::<Vec<_>>();
        match cells.as_slice() {
            [name] => game = name,
            [language, folder] => data.entry(game).or_default().languages.push((language, folder)),
            [key, base, category, name, number] => data.entry(game).or_default().files.push(Table {
                key,
                base,
                category,
                name,
                number: number.parse().expect("generated binder ID"),
            }),
            _ => unreachable!("bad generated Soapstone row"),
        }
    }
    data
});

fn game(kind: FromSoftGame) -> Option<&'static Game> {
    TABLES.get(format!("{kind:?}").as_str())
}

impl Game {
    fn language(&self, file: &Container) -> Option<&'static str> {
        let path = file.file.path.as_str();
        self.languages
            .iter()
            .find(|(_, folder)| path.split(['/', '\\']).any(|s| s.eq_ignore_ascii_case(folder)))
            .or_else(|| self.languages.iter().find(|(name, _)| name.eq_ignore_ascii_case(language_name(file.language))))
            .map(|(name, _)| *name)
    }

    fn table(&self, doc: &FmgDoc) -> Option<Table> {
        let name = doc.name.strip_suffix(".fmg").unwrap_or(&doc.name);
        let matches = |row: &&Table| row.number == doc.fmg_id;
        self.files
            .iter()
            .filter(matches)
            .find(|row| row.name.eq_ignore_ascii_case(name) || row.key.eq_ignore_ascii_case(name))
            .or_else(|| (doc.fmg_id >= 0).then(|| self.files.iter().find(matches)).flatten())
            .copied()
    }
}

pub(super) fn preferred(p: &Project, kind: FromSoftGame) -> Option<&'static str> {
    let game = game(kind)?;
    let bank = &p.parts.get::<TextBanks>().ok()?.primary;
    let language = p.shared.get::<sb_settings::Settings>().text_editor.TextEditor_Primary_Category;
    bank.containers()
        .iter()
        .filter(|file| file.language == language)
        .find_map(|file| game.language(file))
        .or_else(|| bank.containers().iter().filter(|file| file.is_read()).find_map(|file| game.language(file)))
        .or_else(|| {
            game.languages
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(language_name(language)))
                .map(|(name, _)| *name)
        })
}

#[derive(Clone, Copy)]
pub(super) struct Text<'a> {
    pub container: u32,
    pub doc: &'a FmgDoc,
    language: &'static str,
    table: Table,
}

pub(in super::super) fn unread(p: &Project, resource: &EditorResource) -> Vec<u32> {
    if super::game(p) != Some(resource.game()) {
        return vec![];
    }
    let Some(game) = game(resource.game()) else { return vec![] };
    let Ok(banks) = p.parts.get::<TextBanks>() else { return vec![] };
    banks
        .primary
        .containers()
        .iter()
        .filter(|file| !file.is_read() && file.problem().is_none())
        .filter(|file| game.language(file).is_some_and(|language| matches_name(resource, language)))
        .map(|file| file.id)
        .collect()
}

pub(super) fn loaded<'a>(p: &'a Project, resource: &EditorResource) -> Vec<Text<'a>> {
    let Some(game) = game(resource.game()) else { return vec![] };
    let Ok(banks) = p.parts.get::<TextBanks>() else { return vec![] };
    let mut files = vec![];
    for file in banks.primary.containers() {
        let Some(language) = game.language(file) else { continue };
        if !matches_name(resource, language) {
            continue;
        }
        for doc in file.fmgs() {
            if let Some(table) = game.table(doc) {
                files.push(Text { container: file.id, doc, language, table });
            }
        }
    }
    files
}

impl Text<'_> {
    pub fn file(&self) -> String {
        format!("msg/{}/{}.fmg", self.language, self.table.key)
    }
    pub fn property(&self, key: &str) -> Option<Scalar> {
        Some(Scalar::StringValue(
            match key {
                "Language" => self.language,
                "FMG" => self.table.key,
                "BaseFMG" => self.table.base,
                "Category" => self.table.category,
                _ => return None,
            }
            .to_owned(),
        ))
    }
}

#[test]
fn all_mapped_games_have_language_and_name_lookups() {
    assert_eq!(TABLES.len(), 11);
    for id in 1..=11 {
        let g = game(FromSoftGame::try_from(id).unwrap()).unwrap();
        assert!(!g.files.is_empty() && !g.languages.is_empty());
    }
    let er = game(FromSoftGame::EldenRing).unwrap();
    assert!(er.files.iter().any(|row| row.key == "WeaponName" && row.number == 11));
    assert!(er.languages.contains(&("English", "engus")));
}
