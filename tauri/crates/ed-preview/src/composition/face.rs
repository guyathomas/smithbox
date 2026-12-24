use std::collections::BTreeMap;
use std::sync::Arc;

use sb_project::vfs::VfsPath;

use super::appearance::Sex;
use super::character::Characters;
use super::facegen::{FaceGenFiles, SliderTable};
use super::files::{Family, BODY};
use super::row::FieldRow;

/// The head of all faces in Dark Souls, whose rows choose none. What shapes it is in the FaceGen files (`face.egm`, `eye.egm`,
/// `face.flver2tri`) and not beside it.
pub const SHARED_HEAD: &str = "fg_a_0000";

/// The head of all faces in Demon's Souls, which has no parts for them: `face.flver` in the FaceGen files.
pub const BUNDLE_HEAD: &str = "face";

/// A part of a face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacePart {
    /// The field that chose it. Empty for a head that all faces share.
    pub field: String,
    pub value: i32,
    pub model: Option<String>,
    /// There is no model for the value, so this is the first of its kind.
    pub is_fallback: bool,
    /// The body that the value names too, in Dark Souls III.
    pub body: Option<String>,
}

impl FacePart {
    /// The models for a list to pick from: `fc_m_0110 + fg_a_0100`.
    pub fn label(&self) -> Option<String> {
        match (&self.body, &self.model) {
            (Some(body), Some(model)) => Some(format!("{body} + {model}")),
            (body, model) => body.as_ref().or(model.as_ref()).cloned(),
        }
    }
}

/// A value for a field, and the models that it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacePartChoice {
    pub value: i32,
    pub models: String,
}

/// Which models a field chooses from: those whose number is `first` and the value.
#[derive(Clone, Copy)]
struct Rule {
    prefix: &'static str,
    first: i32,
    /// In Elden Ring the hundreds of the value aren't part of the number: 0 to 52 and 100 to 152 are the same heads.
    is_head: bool,
}

/// What the numbers are is known from the materials of the models, and the values from the lists of the character creator
/// (`CharMakeMenuListItemParam`). The model with the number of no value has no meshes: it is "none". Decals (6000 and up) have
/// only textures and aren't shown.
fn rule(field: &str) -> Option<Rule> {
    let first = match field.to_ascii_lowercase().as_str() {
        "face_partsid" | "facepartsid" => return Some(Rule { prefix: "fg", first: 100, is_head: true }),
        "hair_partsid" | "hairpartsid" | "hairstyle" => return Some(Rule { prefix: "hr", first: 0, is_head: false }),
        // Both eyes, or only the left one
        "eye_partsid" | "eyelpartsid" => 1500,
        "eyerpartsid" => 1600,
        "eyebrow_partsid" | "eyebrowpartsid" => 2000,
        "beard_partsid" | "beardpartsid" => 3000,
        "accessories_partsid" | "accessoriespartsid" => 5000,
        "eyelash_partsid" | "eyelashpartsid" => 7000,
        _ => return None,
    };
    Some(Rule { prefix: "fg", first, is_head: false })
}

/// Whether a field of a face param chooses a model.
pub fn is_part_field(field: &str) -> bool {
    rule(field).is_some()
}

/// Whether a model is the head of a face.
pub fn is_head(model: &str) -> bool {
    model.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("fg_a_01"))
        || model.eq_ignore_ascii_case(SHARED_HEAD)
        || model.eq_ignore_ascii_case(BUNDLE_HEAD)
}

/// The faces of a project: which models they have, and what their sliders do.
#[derive(Clone)]
pub struct Faces<'a> {
    pub(super) characters: Characters<'a>,
}

impl<'a> Faces<'a> {
    pub(super) fn new(characters: Characters<'a>) -> Self {
        Self { characters }
    }

    pub fn facegen(&self) -> &'a Arc<FaceGenFiles> {
        let Characters { model, files, options, .. } = &self.characters;
        files.facegen(model, options)
    }

    pub fn sliders(&self) -> Option<&'a SliderTable> {
        self.characters.files.sliders(self.characters.model).map(|table| &**table)
    }

    /// The binder of a model that isn't a part, which is only [`BUNDLE_HEAD`].
    pub fn container(&self, model: &str) -> Option<VfsPath> {
        if !model.eq_ignore_ascii_case(BUNDLE_HEAD) {
            return None;
        }
        self.facegen().path().filter(|_| self.facegen().has_file("face.flver")).cloned()
    }

    /// The parts of a face, in the order of the row's fields. If none of them is for the head, it has the one that all share.
    pub fn parts(&self, row: FieldRow, sex: Sex) -> Vec<FacePart> {
        let fields = row.ints().filter_map(|(field, value)| Some((field, value, rule(field)?)));
        let mut has_head = false;
        let mut parts: Vec<_> = fields
            .map(|(field, value, rule)| {
                has_head |= rule.is_head;
                self.find(field, value, rule, sex)
            })
            .collect();
        if !has_head {
            let models = self.family("fg");
            let head = match models.get(&0) {
                Some(shared) => pick(shared, sex),
                None if models.is_empty() && self.container(BUNDLE_HEAD).is_some() => Some(BUNDLE_HEAD.to_owned()),
                None => None,
            };
            if let Some(model) = head {
                let head =
                    FacePart { field: String::new(), value: 0, model: Some(model), is_fallback: false, body: None };
                parts.insert(0, head);
            }
        }
        parts
    }

    /// The model that a value of a field stands for.
    pub fn part(&self, field: &str, value: i32, sex: Sex) -> FacePart {
        match rule(field) {
            Some(rule) => self.find(field, value, rule, sex),
            None => FacePart { field: field.to_owned(), value, model: None, is_fallback: false, body: None },
        }
    }

    fn find(&self, field: &str, value: i32, rule: Rule, sex: Sex) -> FacePart {
        let models = self.family(rule.prefix);
        let names_body = self.names_body(rule);
        let body =
            self.family(BODY).get(&value).filter(|_| names_body && value >= 0).and_then(|all| pick_body(all, sex));
        let mut part = FacePart { field: field.to_owned(), value, model: None, is_fallback: false, body };
        let mut numbers = vec![Some(value)];
        if rule.is_head && value >= 100 {
            numbers.push(Some(value % 100));
        }
        // In Dark Souls III the head is that of the age
        if names_body && value % 100 >= 10 {
            numbers.push(Some(value % 10));
        }
        if value >= 0 {
            let numbers = numbers.into_iter().filter_map(|number| rule.first.checked_add(number?));
            part.model = numbers.filter_map(|number| models.get(&number)).find_map(|all| pick(all, sex));
        }
        // A face always has a head. Without a model for its beard it has none.
        if part.model.is_none() && rule.is_head {
            if let Some((_, first)) = models.range(rule.first..rule.first + 100).next() {
                part.model = pick(first, sex);
                part.is_fallback = true;
            }
        }
        part
    }

    /// The values of a field that there are models for.
    pub fn choices(&self, field: &str, sex: Sex) -> Vec<FacePartChoice> {
        let Some(rule) = rule(field) else { return Vec::new() };
        if self.names_body(rule) {
            // All bodies, with the head that each gets
            let parts = self.family(BODY).keys().map(|number| self.find(field, *number, rule, sex));
            let with_body = parts.filter(|part| part.body.is_some());
            return with_body.filter_map(|p| Some(FacePartChoice { value: p.value, models: p.label()? })).collect();
        }
        let end = if rule.first == 0 { i32::MAX } else { rule.first + 100 };
        let models = self.family(rule.prefix).range(rule.first..end);
        models
            .filter_map(|(number, all)| Some(FacePartChoice { value: number - rule.first, models: pick(all, sex)? }))
            .collect()
    }

    fn names_body(&self, rule: Rule) -> bool {
        rule.is_head && self.sliders().is_some_and(|table| table.face_parts_name_body)
    }

    fn family(&self, prefix: &str) -> &BTreeMap<i32, Vec<String>> {
        let family: &Family = self.characters.names.family(prefix);
        family
    }
}

fn of_letter(models: &[String], letter: char) -> Option<&String> {
    models.iter().find(|model| model.as_bytes().get(3) == Some(&(letter as u8)))
}

/// The model for everyone, or that of the sex, or that of men.
fn pick(models: &[String], sex: Sex) -> Option<String> {
    let found = ['a', sex.letter(), 'm'].into_iter().find_map(|letter| of_letter(models, letter));
    found.or(models.first()).cloned()
}

/// Bodies are never for everyone.
fn pick_body(models: &[String], sex: Sex) -> Option<String> {
    of_letter(models, sex.letter()).or_else(|| of_letter(models, 'm')).cloned()
}
