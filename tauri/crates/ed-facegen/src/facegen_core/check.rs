//! What is wrong with the faces of a project.

use std::collections::HashSet;

use ed_param::bank::ParamDoc;
use ed_preview::composition::{is_part_field, slider_id, stores_modes, FieldRow, Sex};
use indexmap::IndexMap;
use sb_project::project_model::names::culture_key;
use serde::Serialize;
use ts_rs::TS;

use super::params::{field_names, FaceParams};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FaceIssueKind")]
pub enum IssueKind {
    /// A character points at a face that isn't there. The game shows no face, or a default one.
    MissingFace,
    /// There is no model for the number of a part, so the game shows none, or another head.
    UnknownPart,
    /// A slider that the character creator doesn't show has another value than in most faces. That is no mistake: faces of NPCs
    /// aren't made in the creator.
    HiddenSlider,
}

#[derive(Debug, Clone)]
pub struct Issue<'a> {
    pub kind: IssueKind,
    /// The row of the face, or that of the character.
    pub doc: &'a ParamDoc,
    pub index: usize,
    pub detail: String,
    /// The face that is missing.
    pub face: Option<i32>,
}

#[derive(Debug, Clone, Default)]
pub struct FaceCheck<'a> {
    pub issues: Vec<Issue<'a>>,
    /// How many faces characters could point at.
    pub faces: usize,
    /// At how many of them none does.
    pub unused: usize,
}

impl<'a> FaceCheck<'a> {
    pub fn run(params: &FaceParams<'a>) -> Self {
        let Some(faces) = params.referenced() else { return Self::default() };
        let users = params.users();
        let mut missing = users.missing.clone();
        missing.sort_by_cached_key(|user| (culture_key(&user.doc.name), user.row().id()));
        let missing = missing.into_iter().map(|user| Issue {
            kind: IssueKind::MissingFace,
            doc: user.doc,
            index: user.index,
            detail: user.face.to_string(),
            face: Some(user.face),
        });
        let mut issues: Vec<_> = missing.collect();
        for doc in params.docs() {
            check_parts(params, doc, &mut issues);
            check_hidden_sliders(params, doc, &mut issues);
        }
        let ids = faces.param().rows().iter().map(|row| row.id);
        Self { issues, faces: faces.param().rows().len(), unused: ids.filter(|id| users.of(*id).is_empty()).count() }
    }
}

fn check_parts<'a>(params: &FaceParams<'a>, doc: &'a ParamDoc, issues: &mut Vec<Issue<'a>>) {
    let known = |field| {
        let choices = [Sex::Male, Sex::Female].into_iter().flat_map(|sex| params.faces.choices(field, sex));
        (field, choices.map(|choice| choice.value).collect::<HashSet<_>>())
    };
    let fields: Vec<_> = field_names(doc.param()).filter(|name| is_part_field(name)).map(known).collect();
    for (index, row) in FieldRow::all(doc.param()).enumerate() {
        for (field, known) in &fields {
            let Some(value) = row.value(field).and_then(|value| value.to_i32().ok()) else { continue };
            // Without any model the game doesn't have this kind of part
            if known.is_empty() || known.contains(&value) {
                continue;
            }
            let part = params.faces.part(field, value, Sex::Male);
            let detail = match part.model {
                Some(_) if !part.is_fallback => continue,
                Some(model) => format!("{field} = {value} → {model}"),
                None => format!("{field} = {value}"),
            };
            issues.push(Issue { kind: IssueKind::UnknownPart, doc, index, detail, face: None });
        }
    }
}

fn check_hidden_sliders<'a>(params: &FaceParams<'a>, doc: &'a ParamDoc, issues: &mut Vec<Issue<'a>>) {
    let Some(table) = params.faces.sliders().filter(|_| !stores_modes(doc.param())) else { return };
    let has_texture = table.sequence.iter().any(|id| (200..300).contains(id));
    let is_hidden = |name: &&str| {
        slider_id(name).is_some_and(|id| {
            // The sliders of the texture only count where the game applies them
            (id < 200 || has_texture) && (!table.sequence.contains(&id) || table.get(id).is_none())
        })
    };
    for field in field_names(doc.param()).filter(is_hidden) {
        let value = |(index, row): (usize, FieldRow)| Some((index, row.value(field)?.to_i32().ok()?));
        let values: Vec<_> = FieldRow::all(doc.param()).enumerate().filter_map(value).collect();
        let mut counts = IndexMap::<i32, usize>::new();
        for (_, value) in &values {
            *counts.entry(*value).or_default() += 1;
        }
        // The first of several that are as common
        let Some((usual, _)) = counts.iter().rev().max_by_key(|(_, count)| **count) else { continue };
        for (index, value) in values {
            // 127 and 128 are both the middle
            if (value - usual).abs() > 1 {
                let detail = format!("{field} = {value} ({usual})");
                issues.push(Issue { kind: IssueKind::HiddenSlider, doc, index, detail, face: None });
            }
        }
    }
}
