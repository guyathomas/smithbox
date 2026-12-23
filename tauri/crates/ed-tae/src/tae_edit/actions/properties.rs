use sb_contract::{Action, AppError, Changes, Description, Project, Result};
use sb_scripts::tae::{self, AnimMiniHeader, StandardMiniHeader, Tae, TaeFormat};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{changed, described, revealing};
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

    fn swap(&mut self, time_act: &mut Tae) {
        match self {
            Self::Id(id) => std::mem::swap(id, &mut time_act.id),
            Self::Flags(flags) => std::mem::swap(flags, &mut time_act.flags),
            Self::EventBank(bank) => std::mem::swap(bank, &mut time_act.event_bank),
            Self::SkeletonName(name) => std::mem::swap(name, &mut time_act.skeleton_name),
            Self::SibName(name) => std::mem::swap(name, &mut time_act.sib_name),
        }
    }
}

/// Changes a property of a time act (`TimeActSetPropertyAction`).
pub struct EditTimeAct {
    view: u32,
    entry: u32,
    /// What it is about to get.
    value: TimeActValue,
    description: Description,
}

impl EditTimeAct {
    /// `None` when it has that value.
    pub fn new(project: &Project, view: u32, entry: u32, field: TimeActField, text: &str) -> Result<Option<Self>> {
        let (_, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
        let label = words(project, field.label_key(), &[]);
        let time_act = found.time_act.as_ref().filter(|time_act| field.is_stored(time_act.data.format));
        let time_act = time_act.ok_or_else(|| AppError::invalid(format!("The time act has no {label}")))?;
        let value = field.parse(text).ok_or_else(|| not_valid(project, text, &label))?;
        if field.get(&time_act.data) == value {
            return Ok(None);
        }
        let name = words(project, "TAE_History_Set_Property", &[&label, &value.text()]);
        Ok(Some(Self { view, entry, value, description: described(project, name, [entry]) }))
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.edit_time_act(self.entry, |edit| {
            self.value.swap(&mut edit.time_act.data);
            Ok(())
        })?;
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.entry]))
    }
}

fn not_valid(project: &Project, text: &str, label: &str) -> AppError {
    AppError::invalid(words(project, "TAE_PropertiesWindow_TimeAct_Invalid_Value", &[&text, &label]))
}

impl Action for EditTimeAct {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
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

    /// Puts a value in, and takes what was there before. Does nothing when the value isn't of this property.
    fn swap(self, animation: &mut tae::Animation, value: &mut AnimationValue) {
        use AnimMiniHeader::{ImportOtherAnim, Standard};
        match (self, &mut animation.mini_header, value) {
            (Self::Id, _, AnimationValue::Id(id)) => std::mem::swap(id, &mut animation.id),
            (Self::FileName, _, AnimationValue::Text(name)) => std::mem::swap(name, &mut animation.anim_file_name),
            (Self::MiniHeaderType, header, AnimationValue::MiniHeader(value)) => std::mem::swap(value, header),
            (Self::LoopByDefault, Standard(header), AnimationValue::Bool(value)) => {
                std::mem::swap(value, &mut header.is_loop_by_default);
            }
            (Self::ImportsHkx, Standard(header), AnimationValue::Bool(value)) => {
                std::mem::swap(value, &mut header.imports_hkx);
            }
            (Self::ImportHkxSource, Standard(header), AnimationValue::Int(value)) => {
                std::mem::swap(value, &mut header.import_hkx_source_anim_id);
            }
            (Self::AllowDelayLoad, Standard(header), AnimationValue::Bool(value)) => {
                std::mem::swap(value, &mut header.allow_delay_load);
            }
            (Self::ImportFrom, ImportOtherAnim { import_from_anim_id, .. }, AnimationValue::Int(value)) => {
                std::mem::swap(value, import_from_anim_id);
            }
            (Self::ImportUnknown, ImportOtherAnim { unknown, .. }, AnimationValue::Int(value)) => {
                std::mem::swap(value, unknown);
            }
            _ => {}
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
                "ImportOtherAnim" => AnimMiniHeader::ImportOtherAnim { import_from_anim_id: 0, unknown: 0 },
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
    /// With the place an animation had before its ID changed.
    changes: Vec<(AnimationChange, Option<usize>)>,
    description: Description,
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
        Some(Self { view, changes: changes.into_iter().map(|change| (change, None)).collect(), description })
    }

    fn done(&self, project: &Project) -> Result<Changes> {
        let mut ids: Vec<_> = self.changes.iter().map(|(change, _)| change.animation).collect();
        ids.dedup();
        let changes = changed(project, ids.clone(), ids.clone())?;
        Ok(if ids.len() == 1 { revealing(changes, self.view, ids) } else { changes })
    }
}

impl Action for EditAnimations {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (AnimationChange { animation, field, value }, place) in &mut self.changes {
            banks.edit_animation(*animation, |edit| {
                field.swap(&mut edit.animation.data, value);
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
        let changes = self.done(project)?;
        let is_shown = |animation| super::is_source_shown(project, self.view, animation);
        Ok(match changes.reveal.as_ref().map(|reveal| reveal.objects[0]) {
            Some(animation) if !redo && !is_shown(animation) => Changes { reveal: None, ..changes },
            _ => changes,
        })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (AnimationChange { animation, field, value }, place) in self.changes.iter_mut().rev() {
            banks.edit_animation(*animation, |edit| {
                field.swap(&mut edit.animation.data, value);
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
        self.done(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
