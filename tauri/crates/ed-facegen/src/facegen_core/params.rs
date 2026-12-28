//! The params that have faces, and the rows that point at them.

use std::collections::HashMap;

use ed_param::assets::ParamAssets;
use ed_param::bank::{Bank, ParamBanks, ParamDoc};
use ed_preview::composition::{Characters, Faces, FieldRow, Sex};
use sb_contract::{AppError, Project, Result};
use sb_params::Param;
use sb_settings::Localization;

use super::layout::{field_groups, FieldGroup};

/// The one that characters point at comes first: `FaceParam` stores sliders and `FaceGenParam`, of the older games, coefficients.
/// Some games still have the older one too.
pub(super) const FACE_PARAMS: [&str; 2] = ["FaceParam", "FaceGenParam"];

/// The field that points a character at its face.
pub const FACE_FIELD: &str = "npcPlayerFaceGenId";

/// What the FaceGen Editor reads of a project.
pub struct FaceParams<'a> {
    pub faces: Faces<'a>,
    pub(super) bank: &'a Bank,
    vanilla: &'a Bank,
    pub(super) assets: &'a ParamAssets,
}

/// A row that points at a face.
#[derive(Debug, Clone, Copy)]
pub struct FaceUser<'a> {
    pub doc: &'a ParamDoc,
    pub index: usize,
    /// The ID that it points at.
    pub face: i32,
}

/// Who points at which face.
#[derive(Debug, Default)]
pub struct FaceUsers<'a> {
    by_face: HashMap<i32, Vec<FaceUser<'a>>>,
    /// Those whose face isn't there.
    pub missing: Vec<FaceUser<'a>>,
}

impl<'a> FaceUser<'a> {
    pub fn row(&self) -> FieldRow<'a> {
        FieldRow::new(self.doc.param(), self.index).expect("a user is a row of its param")
    }

    /// The id of the row in the project.
    pub fn uid(&self) -> u32 {
        self.doc.row_uid(self.index)
    }
}

impl<'a> FaceUsers<'a> {
    pub fn of(&self, face: i32) -> &[FaceUser<'a>] {
        self.by_face.get(&face).map_or(&[], Vec::as_slice)
    }

    /// How many characters have each face, by the ID of the face.
    pub fn counts(&self) -> Vec<(i32, usize)> {
        let mut counts: Vec<_> = self.by_face.iter().map(|(face, users)| (*face, users.len())).collect();
        counts.sort_unstable();
        counts
    }
}

impl<'a> FaceParams<'a> {
    pub fn new(characters: &Characters<'a>, bank: &'a Bank, vanilla: &'a Bank, assets: &'a ParamAssets) -> Self {
        Self { faces: characters.faces(), bank, vanilla, assets }
    }

    /// Fails while the params aren't loaded.
    pub fn of(project: &'a Project) -> Result<Self> {
        let banks = project.parts.get::<ParamBanks>()?;
        Ok(Self::new(&Characters::of(project)?, &banks.primary, &banks.vanilla, project.parts.get()?))
    }

    /// The face params that the project has, first the one that characters point at.
    pub fn docs(&self) -> impl Iterator<Item = &'a ParamDoc> {
        let bank = self.bank;
        FACE_PARAMS.iter().filter_map(move |name| bank.get(name))
    }

    /// The face param that characters point at.
    pub fn referenced(&self) -> Option<&'a ParamDoc> {
        self.docs().next()
    }

    /// A face param by its name, in any case.
    pub fn named(&self, name: &str) -> Option<&'a ParamDoc> {
        self.docs().find(|doc| doc.name.eq_ignore_ascii_case(name))
    }

    /// The face param that has a row, and the index of the row. Fails when it is no face or isn't there any more.
    pub fn find(&self, row: u32) -> Result<(&'a ParamDoc, usize)> {
        let found = self.docs().find_map(|doc| Some((doc, doc.index(row)?)));
        found.ok_or_else(|| AppError::not_found("The face isn't there any more"))
    }

    /// The groups that the fields of one of the face params are shown in. `language` is that of the annotations.
    pub fn groups(&self, doc: &ParamDoc, language: &str, words: &Localization) -> Vec<FieldGroup> {
        field_groups(doc.param(), self.assets, language, words)
    }

    /// The params whose rows can have a face. The one with the most characters comes first.
    pub fn sources(&self) -> Vec<&'a ParamDoc> {
        let mut sources: Vec<_> = self.bank.docs().filter(|doc| doc.param().column(FACE_FIELD).is_some()).collect();
        sources.sort_by_key(|doc| {
            (doc.name != "CharaInitParam", sb_project::project_model::names::culture_key(&doc.name))
        });
        sources
    }

    /// All rows that point at a face.
    pub fn users(&self) -> FaceUsers<'a> {
        let mut users = FaceUsers::default();
        let Some(faces) = self.referenced() else { return users };
        for doc in self.bank.docs() {
            let param = doc.param();
            let Some(column) = param.column(FACE_FIELD) else { continue };
            for index in 0..param.rows().len() {
                // Less than 0 is no face. 0 is the default one in the old games, and a real row in the new ones
                let face = param.value(index, column).ok().and_then(|value| value.to_i32().ok());
                let Some(face) = face.filter(|face| *face >= 0) else { continue };
                let user = FaceUser { doc, index, face };
                match faces.rows_with_id(face).next() {
                    Some(_) => users.by_face.entry(face).or_default().push(user),
                    None => users.missing.push(user),
                }
            }
        }
        users
    }

    /// The sex of the first character that has a face, or male when none has.
    pub fn sex_of(&self, doc: &ParamDoc, face: i32) -> Sex {
        if self.referenced().is_none_or(|referenced| !std::ptr::eq(referenced, doc)) {
            return Sex::Male;
        }
        let users = self.users();
        let sex = users.of(face).first().and_then(|user| user.row().value("npcPlayerSex")?.to_i32().ok());
        match sex {
            Some(0) => Sex::Female,
            _ => Sex::Male,
        }
    }

    /// The same face in the game's own params. `None` for a new one.
    pub fn vanilla(&self, doc: &ParamDoc, id: i32) -> Option<FieldRow<'a>> {
        FieldRow::with_id(self.vanilla.get(&doc.name)?, id)
    }
}

/// Whether a field has another value than in the game's own row.
pub fn differs(row: FieldRow, vanilla: Option<FieldRow>, field: &str) -> bool {
    vanilla.and_then(|vanilla| vanilla.value(field)).is_some_and(|old| row.value(field).is_some_and(|new| new != old))
}

/// `100 Name`, or only the ID.
pub fn row_label(row: FieldRow) -> String {
    match row.name().unwrap_or_default() {
        "" => row.id().to_string(),
        name => format!("{} {name}", row.id()),
    }
}

/// The names of the fields that a param has.
pub(super) fn field_names(param: &Param) -> impl Iterator<Item = &str> {
    param.columns().iter().filter_map(|column| Some(param.field(column)?.internal_name.as_str()))
}
