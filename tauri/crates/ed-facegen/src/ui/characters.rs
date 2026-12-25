//! The characters that a face can be given to (`FaceAssignDialog.cs`).

use std::sync::Arc;

use ed_param::bank::ParamDoc;
use sb_contract::list::ListContent;
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::matching::contains_ignore_case;
use serde::Deserialize;
use serde_json::Value as Json;
use ts_rs::TS;

use super::parsed;
use crate::facegen_core::{FaceParams, FACE_FIELD};

pub fn register(r: &mut Registry) {
    r.list("facegen/characters", Arc::new(CharacterList));
    r.query("facegen/characters/shown", |project, args: CharactersShown| {
        Ok(found(source(project, args.param)?, &args))
    });
}

/// What the list `facegen/characters` shows. Its cells are the ID, the name and the ID of the face, which is empty for none.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CharactersShown {
    pub param: DocId,
    /// A part of the ID or the name.
    pub text: String,
    pub only_with_face: bool,
}

struct CharacterList;

fn source(project: &Project, param: DocId) -> Result<&ParamDoc> {
    let sources = FaceParams::of(project)?.sources();
    let doc = sources.into_iter().find(|doc| doc.id == param);
    doc.ok_or_else(|| AppError::not_found("The param has no characters, or isn't there any more"))
}

fn face_of(doc: &ParamDoc, index: usize) -> Option<i32> {
    let column = doc.param().column(FACE_FIELD)?;
    doc.param().value(index, column).ok()?.to_i32().ok().filter(|face| *face >= 0)
}

fn found(doc: &ParamDoc, args: &CharactersShown) -> Vec<u32> {
    let text = args.text.trim();
    let has = |(index, row): &(usize, &sb_params::Row)| {
        (!args.only_with_face || face_of(doc, *index).is_some())
            && (contains_ignore_case(&row.id.to_string(), text)
                || contains_ignore_case(row.name.as_deref().unwrap_or_default(), text))
    };
    doc.param().rows().iter().enumerate().filter(has).map(|(index, _)| doc.row_uid(index)).collect()
}

impl ListSource for CharacterList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: CharactersShown = parsed(args)?;
        let doc = source(project, args.param)?;
        Ok(ListContent { rows: found(doc, &args), docs: vec![doc.id] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: CharactersShown = parsed(args)?;
        let doc = source(project, args.param)?;
        let row = |id: &u32| {
            let Some(index) = doc.index(*id) else { return ListRow::gone(*id) };
            let row = &doc.param().rows()[index];
            let face = face_of(doc, index).map_or_else(String::new, |face| face.to_string());
            ListRow::new(*id, vec![row.id.to_string(), row.name.clone().unwrap_or_default(), face])
        };
        Ok(ids.iter().map(row).collect())
    }
}
