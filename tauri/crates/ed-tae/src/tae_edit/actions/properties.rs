use std::collections::{HashMap, HashSet};

use sb_contract::{Action, AppError, Changes, Description, Project, Result};
use sb_scripts::tae::{self, AnimMiniHeader, StandardMiniHeader, Tae, TaeFormat};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{changed, described, revealing_again};
use crate::tae_data::TimeActBanks;
use crate::tae_edit::words;

/// What can be changed of a time act itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum TimeActField {
    Id,
    Flags,
    EventBank,
    SkeletonName,
    SibName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeActValue {
    Id(i32),
    Flags([u8; 8]),
    EventBank(i64),
    SkeletonName(Option<String>),
    SibName(Option<String>),
}

impl TimeActField {
    /// In the order they are shown.
    pub const ALL: [Self; 5] = [Self::Id, Self::Flags, Self::EventBank, Self::SkeletonName, Self::SibName];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Id => "TAE_PropertiesWindow_TimeAct_ID",
            Self::Flags => "TAE_PropertiesWindow_TimeAct_Flags",
            Self::EventBank => "TAE_PropertiesWindow_TimeAct_Event_Bank",
            Self::SkeletonName => "TAE_PropertiesWindow_TimeAct_Skeleton_Name",
            Self::SibName => "TAE_PropertiesWindow_TimeAct_Sib_Name",
        }
    }

    pub fn is_stored(self, format: TaeFormat) -> bool {
        match self {
            Self::Id | Self::Flags => true,
            Self::EventBank => !matches!(format, TaeFormat::DS1 | TaeFormat::DES),
            Self::SkeletonName | Self::SibName => format != TaeFormat::SOTFS,
        }
    }

    pub fn get(self, time_act: &Tae) -> TimeActValue {
        match self {
            Self::Id => TimeActValue::Id(time_act.id),
            Self::Flags => TimeActValue::Flags(time_act.flags),
            Self::EventBank => TimeActValue::EventBank(time_act.event_bank),
            Self::SkeletonName => TimeActValue::SkeletonName(time_act.skeleton_name.clone()),
            Self::SibName => TimeActValue::SibName(time_act.sib_name.clone()),
        }
    }

    /// A value as it was typed. The flags are 16 hex digits.
    pub fn parse(self, text: &str) -> Option<TimeActValue> {
        let name = || Some(text.to_owned()).filter(|name| !name.is_empty());
        Some(match self {
            Self::Id => TimeActValue::Id(text.trim().parse().ok()?),
            Self::Flags => TimeActValue::Flags(parse_flags(text)?),
            Self::EventBank => TimeActValue::EventBank(text.trim().parse().ok()?),
            Self::SkeletonName => TimeActValue::SkeletonName(name()),
            Self::SibName => TimeActValue::SibName(name()),
        })
    }
}

fn parse_flags(text: &str) -> Option<[u8; 8]> {
    let digits = text.replace(' ', "");
    let is_hex = digits.len() == 16 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_hex.then(|| u64::from_str_radix(&digits, 16).ok())?.map(u64::to_be_bytes)
}

impl TimeActValue {
    /// As it is shown and typed.
    pub fn text(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Flags(flags) => flags.map(|flag| format!("{flag:02X}")).join(" "),
            Self::EventBank(bank) => bank.to_string(),
            Self::SkeletonName(name) | Self::SibName(name) => name.clone().unwrap_or_default(),
        }
    }

    fn put(&self, time_act: &mut Tae) {
        match self {
            Self::Id(id) => time_act.id = *id,
            Self::Flags(flags) => time_act.flags = *flags,
            Self::EventBank(bank) => time_act.event_bank = *bank,
            Self::SkeletonName(name) => time_act.skeleton_name.clone_from(name),
            Self::SibName(name) => time_act.sib_name.clone_from(name),
        }
    }
}

/// Changes a property of a time act (`TimeActSetPropertyAction`).
pub struct EditTimeAct {
    view: u32,
    entry: u32,
    old: TimeActValue,
    new: TimeActValue,
    description: Description,
}

impl EditTimeAct {
    /// `None` when it has that value.
    pub fn new(project: &Project, view: u32, entry: u32, field: TimeActField, text: &str) -> Result<Option<Self>> {
        let (_, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
        let label = words(project, field.label_key(), &[]);
        let time_act = found.time_act.as_ref().filter(|time_act| field.is_stored(time_act.data.format));
        let time_act = time_act.ok_or_else(|| AppError::invalid(format!("The time act has no {label}")))?;
        let new = field.parse(text).ok_or_else(|| not_valid(project, text, &label))?;
        let old = field.get(&time_act.data);
        if old == new {
            return Ok(None);
        }
        let name = words(project, "TAE_History_Set_Property", &[&label, &new.text()]);
        Ok(Some(Self { view, entry, old, new, description: described(project, name, [entry]) }))
    }

    fn put(&self, project: &mut Project, value: &TimeActValue, again: bool) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.edit_time_act(self.entry, |edit| {
            value.put(&mut edit.time_act.data);
            Ok(())
        })?;
        let changes = changed(project, [self.entry], vec![self.entry])?;
        Ok(revealing_again(project, changes, self.view, vec![self.entry], again))
    }
}

fn not_valid(project: &Project, text: &str, label: &str) -> AppError {
    AppError::invalid(words(project, "TAE_PropertiesWindow_TimeAct_Invalid_Value", &[&text, &label]))
}

impl Action for EditTimeAct {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.put(project, &self.new, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.put(project, &self.old, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// What can be changed of an animation. Which of them it has is up to its mini header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum AnimationField {
    Id,
    FileName,
    MiniHeaderType,
    LoopByDefault,
    ImportsHkx,
    ImportHkxSource,
    AllowDelayLoad,
    ImportFrom,
    ImportUnknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimationValue {
    Id(i64),
    Text(String),
    MiniHeader(AnimMiniHeader),
    Bool(bool),
    Int(i32),
}

impl AnimationField {
    /// In the order they are shown.
    pub const ALL: [Self; 9] = [
        Self::Id,
        Self::FileName,
        Self::MiniHeaderType,
        Self::LoopByDefault,
        Self::ImportsHkx,
        Self::ImportHkxSource,
        Self::AllowDelayLoad,
        Self::ImportFrom,
        Self::ImportUnknown,
    ];

    /// The internal name, which searches and mass edits know it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Id => "ID",
            Self::FileName => "AnimFileName",
            Self::MiniHeaderType => "MiniHeaderType",
            Self::LoopByDefault => "IsLoopByDefault",
            Self::ImportsHkx => "ImportsHKX",
            Self::ImportHkxSource => "ImportHKXSourceAnimID",
            Self::AllowDelayLoad => "AllowDelayLoad",
            Self::ImportFrom => "ImportFromAnimID",
            Self::ImportUnknown => "ImportUnknown",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Id => "TAE_PropertiesWindow_Animation_ID",
            Self::FileName => "TAE_PropertiesWindow_Animation_File_Name",
            Self::MiniHeaderType => "TAE_PropertiesWindow_Animation_Mini_Header_Type",
            Self::LoopByDefault => "TAE_PropertiesWindow_Animation_Loop_By_Default",
            Self::ImportsHkx => "TAE_PropertiesWindow_Animation_Imports_HKX",
            Self::ImportHkxSource => "TAE_PropertiesWindow_Animation_Import_HKX_Source",
            Self::AllowDelayLoad => "TAE_PropertiesWindow_Animation_Allow_Delay_Load",
            Self::ImportFrom => "TAE_PropertiesWindow_Animation_Import_From",
            Self::ImportUnknown => "TAE_PropertiesWindow_Animation_Import_Unknown",
        }
    }

    pub fn is_stored(self, format: TaeFormat) -> bool {
        self != Self::AllowDelayLoad || !matches!(format, TaeFormat::DES | TaeFormat::DESR)
    }

    /// `None` when its mini header has no such property.
    pub fn get(self, animation: &tae::Animation) -> Option<AnimationValue> {
        let standard = match &animation.mini_header {
            AnimMiniHeader::Standard(header) => Some(header),
            AnimMiniHeader::ImportOtherAnim { .. } => None,
        };
        let import = match &animation.mini_header {
            AnimMiniHeader::ImportOtherAnim { import_from_anim_id, unknown } => Some((*import_from_anim_id, *unknown)),
            AnimMiniHeader::Standard(_) => None,
        };
        Some(match self {
            Self::Id => AnimationValue::Id(animation.id),
            Self::FileName => AnimationValue::Text(animation.anim_file_name.clone()),
            Self::MiniHeaderType => AnimationValue::MiniHeader(animation.mini_header.clone()),
            Self::LoopByDefault => AnimationValue::Bool(standard?.is_loop_by_default),
            Self::ImportsHkx => AnimationValue::Bool(standard?.imports_hkx),
            Self::ImportHkxSource => AnimationValue::Int(standard?.import_hkx_source_anim_id),
            Self::AllowDelayLoad => AnimationValue::Bool(standard?.allow_delay_load),
            Self::ImportFrom => AnimationValue::Int(import?.0),
            Self::ImportUnknown => AnimationValue::Int(import?.1),
        })
    }

    /// Does nothing when the animation has no such property, or the value isn't of it.
    fn put(self, animation: &mut tae::Animation, value: &AnimationValue) {
        use AnimMiniHeader::{ImportOtherAnim, Standard};
        match (self, &mut animation.mini_header, value) {
            (Self::Id, _, AnimationValue::Id(id)) => animation.id = *id,
            (Self::FileName, _, AnimationValue::Text(name)) => animation.anim_file_name.clone_from(name),
            (Self::MiniHeaderType, header, AnimationValue::MiniHeader(value)) => header.clone_from(value),
            (Self::LoopByDefault, Standard(header), AnimationValue::Bool(value)) => header.is_loop_by_default = *value,
            (Self::ImportsHkx, Standard(header), AnimationValue::Bool(value)) => header.imports_hkx = *value,
            (Self::ImportHkxSource, Standard(header), AnimationValue::Int(value)) => {
                header.import_hkx_source_anim_id = *value;
            }
            (Self::AllowDelayLoad, Standard(header), AnimationValue::Bool(value)) => header.allow_delay_load = *value,
            (Self::ImportFrom, ImportOtherAnim { import_from_anim_id, .. }, AnimationValue::Int(value)) => {
                *import_from_anim_id = *value;
            }
            (Self::ImportUnknown, ImportOtherAnim { unknown, .. }, AnimationValue::Int(value)) => *unknown = *value,
            _ => {}
        }
    }

    /// Whether the mini header has this property.
    fn is_in(self, header: &AnimMiniHeader) -> bool {
        match self {
            Self::Id | Self::FileName | Self::MiniHeaderType => true,
            Self::ImportFrom | Self::ImportUnknown => matches!(header, AnimMiniHeader::ImportOtherAnim { .. }),
            Self::LoopByDefault | Self::ImportsHkx | Self::ImportHkxSource | Self::AllowDelayLoad => {
                matches!(header, AnimMiniHeader::Standard(_))
            }
        }
    }

    /// A value as it was typed. A type of mini header is `Standard` or `ImportOtherAnim`, and starts out empty.
    pub fn parse(self, text: &str) -> Option<AnimationValue> {
        let number = text.trim();
        Some(match self {
            Self::Id => AnimationValue::Id(number.parse().ok()?),
            Self::FileName => AnimationValue::Text(text.to_owned()),
            Self::MiniHeaderType => AnimationValue::MiniHeader(match text {
                "Standard" => AnimMiniHeader::Standard(StandardMiniHeader::default()),
                "ImportOtherAnim" => AnimMiniHeader::ImportOtherAnim { import_from_anim_id: 0, unknown: -1 },
                _ => return None,
            }),
            Self::LoopByDefault | Self::ImportsHkx | Self::AllowDelayLoad => AnimationValue::Bool(parse_bool(text)?),
            Self::ImportHkxSource | Self::ImportFrom | Self::ImportUnknown => AnimationValue::Int(number.parse().ok()?),
        })
    }
}

/// `bool.TryParse`
pub(in crate::tae_edit) fn parse_bool(text: &str) -> Option<bool> {
    match text.trim() {
        text if text.eq_ignore_ascii_case("true") => Some(true),
        text if text.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    }
}

impl AnimationValue {
    /// As it is typed, and as .NET prints it.
    pub fn text(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Text(text) => text.clone(),
            Self::MiniHeader(AnimMiniHeader::Standard(_)) => "Standard".to_owned(),
            Self::MiniHeader(AnimMiniHeader::ImportOtherAnim { .. }) => "ImportOtherAnim".to_owned(),
            Self::Bool(value) => if *value { "True" } else { "False" }.to_owned(),
            Self::Int(value) => value.to_string(),
        }
    }

    /// The type of mini header is all that is chosen of one.
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::MiniHeader(a), Self::MiniHeader(b)) => std::mem::discriminant(a) == std::mem::discriminant(b),
            _ => self == other,
        }
    }
}

/// A change to a property of an animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationChange {
    pub animation: u32,
    pub field: AnimationField,
    pub value: AnimationValue,
}

/// Changes properties of animations (`TimeActSetPropertyAction`). One that gets another ID moves to where that belongs, and
/// back to its old place with an undo.
pub struct EditAnimations {
    view: u32,
    changes: Vec<Edited>,
    description: Description,
}

struct Edited {
    change: AnimationChange,
    /// What the animation had the first time. An undo gives it that, whatever another view did since.
    old: Option<AnimationValue>,
    /// The place it had before its ID changed.
    place: Option<usize>,
}

/// What an animation loses with its mini header comes back with it, along with what was changed of it since.
fn keep_header(held: &mut AnimationValue, now: AnimationValue) {
    if held.is_same(&now) && matches!(held, AnimationValue::MiniHeader(_)) {
        *held = now;
    }
}

impl EditAnimations {
    /// `None` when it has that value.
    pub fn new(
        project: &Project,
        view: u32,
        animation: u32,
        field: AnimationField,
        text: &str,
    ) -> Result<Option<Self>> {
        let (_, entry, found) = project.parts.get::<TimeActBanks>()?.find_animation(animation)?;
        let label = words(project, field.label_key(), &[]);
        let time_act = entry.time_act.as_ref().filter(|time_act| field.is_stored(time_act.data.format));
        let (time_act, old) = time_act
            .and_then(|time_act| Some((time_act, field.get(&found.data)?)))
            .ok_or_else(|| AppError::invalid(words(project, "TAE_MassEditTool_Skip_No_Animation_Field", &[&label])))?;
        let value = field.parse(text).ok_or_else(|| not_valid(project, text, &label))?;
        if value.is_same(&old) {
            return Ok(None);
        }
        if let AnimationValue::Id(id) = value {
            if time_act.animations.iter().any(|other| other.uid != animation && other.data.id == id) {
                return Err(AppError::invalid(words(project, "TAE_PropertiesWindow_Animation_ID_In_Use", &[&id])));
            }
        }
        Ok(Self::checked(project, view, vec![AnimationChange { animation, field, value }]))
    }

    /// Changes that were checked. Many at once have no IDs, which would get in each other's way. `None` without changes.
    pub(in crate::tae_edit) fn checked(project: &Project, view: u32, changes: Vec<AnimationChange>) -> Option<Self> {
        let name = match &changes[..] {
            [] => return None,
            [AnimationChange { field, value, .. }] => {
                let label = words(project, field.label_key(), &[]);
                words(project, "TAE_History_Set_Property", &[&label, &value.text()])
            }
            _ => words(project, "TAE_History_Mass_Edit", &[&changes.len()]),
        };
        let description = described(project, name, changes.iter().map(|change| change.animation));
        let changes = changes.into_iter().map(|change| Edited { change, old: None, place: None }).collect();
        Some(Self { view, changes, description })
    }

    /// Another view can have changed the type of a mini header since. An error then, before anything is changed: once that is
    /// undone, this can be too.
    fn check<'a>(
        project: &Project,
        changes: impl Iterator<Item = (&'a AnimationChange, Option<&'a AnimationValue>)>,
    ) -> Result<()> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let mut headers = HashMap::new();
        for (AnimationChange { animation, field, .. }, value) in changes {
            if let Some(AnimationValue::MiniHeader(header)) = value {
                headers.insert(*animation, header);
                continue;
            }
            let now = || banks.animation(*animation).map(|animation| &animation.data.mini_header);
            let header = headers.get(animation).copied().or_else(now);
            if header.is_some_and(|header| !field.is_in(header)) {
                let label = words(project, field.label_key(), &[]);
                return Err(AppError::refused(words(project, "TAE_MassEditTool_Skip_No_Animation_Field", &[&label])));
            }
        }
        Ok(())
    }

    /// Goes to the animation, or to the time act when there are several of it.
    fn done(&self, project: &Project, again: bool) -> Result<Changes> {
        let mut ids: Vec<_> = self.changes.iter().map(|edited| edited.change.animation).collect();
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(*id));
        let changes = changed(project, ids.clone(), ids.clone())?;
        let banks = project.parts.get::<TimeActBanks>()?;
        let mut entries: Vec<_> = ids.iter().filter_map(|id| banks.entry_of(*id).ok()).collect();
        entries.dedup();
        Ok(match entries.len() {
            1 => revealing_again(project, changes, self.view, if ids.len() == 1 { ids } else { entries }, again),
            _ => changes,
        })
    }
}

impl Action for EditAnimations {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        Self::check(project, self.changes.iter().map(|edited| (&edited.change, Some(&edited.change.value))))?;
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for Edited { change: AnimationChange { animation, field, value }, old, place } in &mut self.changes {
            banks.edit_animation(*animation, |edit| {
                if let Some(now) = field.get(&edit.animation.data) {
                    keep_header(old.get_or_insert_with(|| now.clone()), now);
                }
                field.put(&mut edit.animation.data, value);
                Ok(())
            })?;
            if *field == AnimationField::Id {
                let entry = banks.entry_of(*animation)?;
                *place = banks.edit_time_act(entry, |edit| {
                    let place = edit.take_animation(*animation);
                    if place.is_some() {
                        edit.place_by_id(*animation);
                    }
                    Ok(place)
                })?;
            }
        }
        self.done(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        Self::check(project, self.changes.iter().rev().map(|edited| (&edited.change, edited.old.as_ref())))?;
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for Edited { change: AnimationChange { animation, field, value }, old, place } in self.changes.iter_mut().rev()
        {
            banks.edit_animation(*animation, |edit| {
                if let Some(now) = field.get(&edit.animation.data) {
                    keep_header(value, now);
                }
                old.iter().for_each(|old| field.put(&mut edit.animation.data, old));
                Ok(())
            })?;
            if let Some(place) = place.take() {
                let entry = banks.entry_of(*animation)?;
                banks.edit_time_act(entry, |edit| {
                    if edit.take_animation(*animation).is_some() {
                        edit.place_animation(*animation, place);
                    }
                    Ok(())
                })?;
            }
        }
        self.done(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
