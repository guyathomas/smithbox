//! What a line of a TalkParam says and how it sounds (`CutsceneTalk.cs`).

use ed_param::assets::ParamAssets;
use ed_param::bank::ParamBanks;
use ed_param::edit_core::ParamField;
use ed_param::references::as_id;
use ed_param::search_engine::RowRef;
use ed_text::text_core::{find_text, language_name, FoundText};
use sb_contract::Project;

/// The games have different ones.
const VOICES: [&str; 10] = [
    "voiceId",
    "soundId_pc",
    "soundId0",
    "soundId1",
    "soundId2",
    "soundId3",
    "soundId4",
    "soundId5",
    "soundId6",
    "soundId7",
];

/// The type that the names of voices begin with.
pub(super) const VOICE_LETTER: &str = "v";

/// A row of TalkParam.
pub(super) struct Talk<'a> {
    project: &'a Project,
    row: RowRef<'a>,
}

impl<'a> Talk<'a> {
    pub fn find(project: &'a Project, id: i32) -> Option<Self> {
        let param = project.parts.get::<ParamBanks>().ok()?.primary.get("TalkParam").filter(|_| id > 0)?;
        let index = param.rows_with_id(id).next()?;
        Some(Self { project, row: RowRef::new(param, index)? })
    }

    fn number(&self, field: &str) -> Option<i32> {
        as_id(&self.row.value(&ParamField::of(self.row.doc.param(), field)?).ok()?)
    }

    /// By the first field that is known to have a text, or the one that Dark Souls III has.
    pub fn text(&self) -> Option<FoundText<'a>> {
        let def = self.row.doc.param().applied_paramdef();
        let meta = def.and_then(|def| self.project.parts.get::<ParamAssets>().ok()?.meta(&def.param_type));
        let with_text = def.zip(meta).and_then(|(def, meta)| {
            def.fields.iter().find_map(|field| {
                let name = field.internal_name.as_str();
                Some((name, meta.field(name)?.fmg_refs.first()?.fmg.as_str()))
            })
        });
        let (field, fmg) = with_text.unwrap_or(("msgId", "Talk_Messages"));
        find_text(self.project, fmg, self.number(field).filter(|id| *id >= 0)?, 0)
    }

    /// The first field that has a sound, and which one.
    pub fn voice(&self) -> Option<(&'static str, i32)> {
        VOICES.iter().find_map(|field| Some((*field, self.number(field).filter(|id| *id > 0)?)))
    }
}

/// The link that goes to a text.
pub(super) fn command(found: &FoundText) -> String {
    let language = language_name(found.container.language);
    format!("text/select/{language}/{}/{}/{}", found.container.file.name, found.fmg.name, found.id())
}
