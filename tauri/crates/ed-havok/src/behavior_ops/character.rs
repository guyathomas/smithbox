use sb_contract::{AppError, DocId, ErrorCode, Result, TaskContext};

use crate::bank::{open_file, HavokBank};
use crate::behavior_core::Names;
use crate::doc_model::{find_all, HavokDoc, HavokDocs, Place};

/// The file `Characters/cXXXX.hkx` in the binder of a behavior file. In Dark Souls 3 it lists all animations that the behavior
/// plays, because its clips have no numbers for them (`HavokCharacterAnimationList`).
pub(super) struct CharacterFile<'a> {
    pub doc: &'a HavokDoc,
    /// The list.
    pub animations: Place,
}

impl<'a> CharacterFile<'a> {
    /// `None` when the file has no list of animations.
    pub fn new(doc: &'a HavokDoc) -> Option<Self> {
        let document = doc.document();
        let data = find_all(document, document.root, "hkbCharacterStringData").into_iter().next()?;
        let bundle = data.field(document, "animationBundleNameData")?.item(0);
        let animations = bundle.field(document, "assetNames")?;
        animations.items(document)?;
        Some(Self { doc, animations })
    }

    pub fn names(&self) -> Names<'_> {
        let record = self.animations.split_last().and_then(|(bundle, _)| bundle.record(self.doc.document()));
        Names::new(record.and_then(|bundle| bundle.list("assetNames").ok()).unwrap_or_default())
    }
}

/// Opens the character file for a behavior file, for [`BehaviorEdit::new`](super::BehaviorEdit::new). `None` when the binder has
/// none or it can't be read, or for a game that needs none: then an edit that adds an animation is refused. Call it before every
/// edit that can add animations. It is quick when the file is open.
pub fn open_character_file(cx: &TaskContext, behavior: DocId) -> Result<Option<DocId>> {
    let file = cx.read(|project| {
        let document = project.parts.get::<HavokDocs>()?.get(behavior)?.document();
        let clip = document.objects.new_record("hkbClipGenerator");
        if clip.is_ok_and(|clip| clip.get("animationInternalId").is_some()) {
            return Ok(None);
        }
        let bank = project.parts.get::<HavokBank>()?;
        let (binder, _) = bank.file_of(behavior).ok_or_else(|| AppError::not_found("The file isn't open any more"))?;
        let is_it = |name: &str| {
            let name = name.replace('\\', "/").to_ascii_lowercase();
            name.contains("/characters/") && name.contains(".hkx")
        };
        Ok(binder.all_files().find(|entry| is_it(&entry.name)).map(|entry| entry.uid))
    })?;
    match file.map(|file| open_file(cx, None, file)).transpose() {
        Err(error) if error.code != ErrorCode::Cancelled => {
            tracing::error!("{error}");
            Ok(None)
        }
        opened => opened,
    }
}
