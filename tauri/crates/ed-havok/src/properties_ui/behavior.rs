//! What the numbers and names in a behavior file refer to.

use std::sync::Arc;

use sb_contract::props::Choice;
use sb_contract::{AppError, Decoration, HistoryId, Project, PropertyRow, Result};
use sb_fields::Value as Plain;
use sb_settings::Localization;
use serde_json::json;

use super::find;
use super::rows::number;
use crate::bank::{file_name, stem, BEHAVIOR};
use crate::behavior_core::{
    format_animation_name, parse_animation_name, Animations, Behavior, CharacterAnimations, Symbols,
};
use crate::doc_model::{gone, FieldMeta, HavokDoc, IndexRole, Place};
use crate::editor_ui::HavokViews;
use crate::scripts::{find_function, FoundFunction};

/// So many of the categories of a selector are named in its row, and in the tip.
const IN_ROW: usize = 6;
const IN_TIP: usize = 60;

pub(super) struct Links<'a> {
    project: &'a Project,
    words: Arc<Localization>,
    doc: &'a HavokDoc,
    symbols: Arc<Symbols>,
    file: Option<u32>,
    /// The name of the binder, which is that of the character.
    character: Option<&'a str>,
    animations: Option<Arc<CharacterAnimations>>,
}

fn role_key(role: IndexRole) -> &'static str {
    match role {
        IndexRole::Event => "HAVOK_BehaviorIndex_Role_Event",
        IndexRole::Variable => "HAVOK_BehaviorIndex_Role_Variable",
        IndexRole::CharacterProperty => "HAVOK_BehaviorIndex_Role_Character_Property",
        IndexRole::State => "HAVOK_BehaviorIndex_Role_State",
        IndexRole::Animation => "HAVOK_BehaviorIndex_Role_Animation",
    }
}

const ROLES: [IndexRole; 4] = [IndexRole::Event, IndexRole::Variable, IndexRole::CharacterProperty, IndexRole::State];

impl<'a> Links<'a> {
    /// `None` for a file that is no behavior.
    pub fn of(project: &'a Project, doc: &'a HavokDoc, file: Option<u32>, character: Option<&'a str>) -> Option<Self> {
        let symbols = Symbols::of(doc)?;
        let animations = character.and_then(|character| Animations::get(project, character));
        Some(Self { project, words: project.shared.get::<Localization>(), doc, symbols, file, character, animations })
    }

    fn behavior(&self) -> Behavior<'_> {
        Behavior::new(self.doc.document(), &self.symbols)
    }

    /// Shows an event or a variable in its list, when the Behavior Editor has the file.
    fn link(&self, role: IndexRole, index: i32) -> Option<String> {
        let kind = match role {
            IndexRole::Event => "event",
            IndexRole::Variable => "variable",
            _ => return None,
        };
        let view = self.project.parts.get::<HavokViews>().ok()?.active(BEHAVIOR).ok()?;
        (HavokViews::doc(self.project, view) == Some(self.doc.id)).then(|| format!("{BEHAVIOR}/{kind}/{index}"))
    }

    /// Adds what belongs to a value of a field of an object: `index` is that of an element.
    pub fn add(
        &self,
        owner: &Place,
        field: &str,
        meta: Option<&FieldMeta>,
        index: Option<usize>,
        value: &Plain,
        row: &mut PropertyRow,
    ) {
        if let Some(meta) = meta {
            if meta.animation_internal_id {
                self.internal_id(value, row);
            }
            if let Some(role) = meta.index_role() {
                self.index(owner, role, value, row);
            }
        }
        self.binding(owner, field, index, row);
        self.callback(owner, field, value, row);
        match meta {
            Some(FieldMeta { animation_name: true, .. }) => self.clip(value, row),
            Some(FieldMeta { animation_id: true, .. }) => self.selector(value, row),
            _ => {}
        }
    }

    /// `BehaviorScriptRow`: where a script defines the function that a script generator calls. The games name some that none has, so
    /// it isn't an error.
    fn callback(&self, owner: &Place, field: &str, value: &Plain, row: &mut PropertyRow) {
        let Some(function) = value.as_str().filter(|value| !value.is_empty()) else { return };
        let is_callback = field.starts_with("on") && field.ends_with("Script");
        if !is_callback || self.behavior().class_name(owner) != "hkbScriptGenerator" {
            return;
        }
        let Some(file) = self.file else { return };
        let label = self.words.get("HAVOK_ScriptRow_Label");
        // It is stored with its brackets: Update()
        let function = function.replace("()", "");
        let function = function.trim();
        row.decorations.push(match find_function(self.project, file, function) {
            FoundFunction::NoScripts => return,
            FoundFunction::Unread(names) => {
                Decoration::hint(self.words.format("HAVOK_EventView_Scripts_Loading", &[&names]))
            }
            FoundFunction::Found { script, line } => {
                let place = self.words.format("HAVOK_ScriptRow_Found", &[&script, &line]);
                Decoration::Reference {
                    text: format!("{label} {place}"),
                    tip: Some(self.words.format("HAVOK_ScriptRow_Found_TT", &[&function])),
                    command: Some(format!("{BEHAVIOR}/script/{script}/{line}")),
                    new_view: None,
                }
            }
            FoundFunction::Missing(names) => Decoration::Warning {
                text: self.words.format("HAVOK_ScriptRow_Not_Found", &[&names]),
                tip: Some(self.words.format("HAVOK_ScriptRow_Not_Found_TT", &[&function])),
            },
        });
    }

    /// `BehaviorIndexRow`: the name of an event, a variable or a state, and a list to pick another from.
    fn index(&self, owner: &Place, role: IndexRole, value: &Plain, row: &mut PropertyRow) {
        let (Some(index), Ok(views)) = (number(value), self.project.parts.get::<HavokViews>()) else { return };
        let behavior = self.behavior();
        let is_property = role == IndexRole::Variable && behavior.is_character_property(owner);
        let role = if is_property { IndexRole::CharacterProperty } else { role };
        let id = |place: &Place| views.parts.id(self.project, self.doc, place);
        let (name, source) = match role {
            IndexRole::State => {
                let machine = behavior.owning_state_machine(owner);
                let name = machine.as_ref().and_then(|machine| behavior.state_name(machine, index));
                (name, machine.as_ref().map(id))
            }
            _ => (behavior.names(role).and_then(|names| names.get(index)), Some(id(&self.symbols.string_data))),
        };
        let role_name = self.words.get(role_key(role));
        let is_none = role != IndexRole::State && index == -1;
        let (text, tip) = match name {
            _ if is_none => (self.words.get("HAVOK_BehaviorIndex_None").to_owned(), "HAVOK_BehaviorIndex_TT"),
            None => (
                self.words.format("HAVOK_BehaviorIndex_Missing", &[&role_name, &index]),
                "HAVOK_BehaviorIndex_Missing_TT",
            ),
            Some("") => (self.words.format("HAVOK_BehaviorIndex_Unnamed", &[&index]), "HAVOK_BehaviorIndex_TT"),
            Some(name) => (name.to_owned(), "HAVOK_BehaviorIndex_TT"),
        };
        let data = json!({
            "role": role_name,
            "value": index.to_string(),
            "text": text,
            "tip": self.words.format(tip, &[&role_name, &index]),
            "tone": if is_none { "none" } else if name.is_none() { "missing" } else { "name" },
            // Shows the event or variable in its list
            "link": name.and_then(|_| self.link(role, index)),
            // For `props/options`. Null when there is nothing to pick from
            "options": source.map(|source| format!("{role:?}/{source}")),
        });
        row.decorations.push(Decoration::Custom { name: "havok/index".to_owned(), data });
    }

    /// `BehaviorBindingRow`: the variable or character property that gives the field its value.
    fn binding(&self, owner: &Place, field: &str, index: Option<usize>, row: &mut PropertyRow) {
        let behavior = self.behavior();
        let Some(binding) = behavior.find_binding(owner, field, index) else { return };
        let role = match behavior.is_character_property(&binding) {
            true => IndexRole::CharacterProperty,
            false => IndexRole::Variable,
        };
        let variable = behavior.int(&binding, "variableIndex");
        let role_name = self.words.get(role_key(role));
        let name = behavior.names(role).and_then(|names| names.get(variable));
        let label = self.words.get("HAVOK_BehaviorBinding_Label");
        let path = behavior.text(&binding, "memberPath");
        let bit = behavior.int(&binding, "bitIndex");
        let tip = Some(self.words.format("HAVOK_Properties_Binding_TT", &[&path, &variable, &bit]));
        let link = self.link(role, variable);
        row.decorations.push(match name {
            Some(name) if link.is_some() => Decoration::Reference {
                text: format!("{label} {role_name}: {name}"),
                tip,
                command: link,
                new_view: None,
            },
            Some(name) => Decoration::Hint { text: format!("{label} {role_name}: {name}"), tip },
            None => {
                let missing = self.words.format("HAVOK_BehaviorIndex_Missing", &[&role_name, &variable]);
                Decoration::Warning { text: format!("{label} {missing}"), tip }
            }
        });
    }

    /// `ClipGenInternalID`: a button for an id that no clip has, and the animation with the one that is there.
    fn internal_id(&self, value: &Plain, row: &mut PropertyRow) {
        let behavior = self.behavior();
        let mut used: Vec<_> = self
            .symbols
            .clips
            .iter()
            .map(|clip| behavior.int(clip, "animationInternalId"))
            .filter(|id| *id >= 0)
            .collect();
        used.sort_unstable();
        used.dedup();
        let free = (0..).zip(&used).find(|(free, used)| *free != **used).map_or(used.len() as i32, |(free, _)| free);
        // The highest one is none, as in C#
        let free = (free < i32::from(i16::MAX)).then_some(free);
        row.decorations.push(Decoration::Custom { name: "havok/free-id".to_owned(), data: json!({ "free": free }) });
        let names = behavior.names(IndexRole::Animation).filter(|names| !names.is_empty());
        let (Some(names), Some(id)) = (names, number(value)) else { return };
        row.decorations.push(match names.get(id) {
            Some(name) => Decoration::Hint { text: stem(file_name(name)).to_owned(), tip: Some(name.to_owned()) },
            None => {
                let role = self.words.get(role_key(IndexRole::Animation));
                let text = self.words.format("HAVOK_BehaviorIndex_Missing", &[&role, &id]);
                Decoration::Warning { text, tip: None }
            }
        });
    }

    /// Those of the character, or a decoration that says why there are none.
    fn animations(&self, row: &mut PropertyRow) -> Option<&CharacterAnimations> {
        let character = self.character?;
        let failed =
            |key: &str, tip: Option<String>| Decoration::Warning { text: self.words.format(key, &[&character]), tip };
        match self.animations.as_deref() {
            None => {
                row.decorations.push(Decoration::hint(self.words.format("HAVOK_AnimationRow_Loading", &[&character])))
            }
            Some(CharacterAnimations { error: Some(error), .. }) => {
                row.decorations.push(failed("HAVOK_AnimationRow_Load_Failed", Some(error.to_string())));
            }
            Some(animations) => return Some(animations),
        }
        None
    }

    /// `DisplayClipAnimation`: whether the character has a time act entry and a file for the animation of a clip.
    fn clip(&self, value: &Plain, row: &mut PropertyRow) {
        let Some(animations) = self.animations(row) else { return };
        let name = value.as_str().unwrap_or_default();
        let Some(id) = parse_animation_name(name, animations.category_size) else {
            let text = self.words.get("HAVOK_AnimationRow_Not_An_Animation_Name").to_owned();
            return row.decorations.push(Decoration::Warning { text, tip: None });
        };
        let tip = Some(self.words.format("HAVOK_AnimationRow_Clip_TT", &[&animations.character, &name]));
        // Missing isn't an error: shared graphs name animations that most characters don't have
        row.decorations.push(match animations.time_act(id) {
            Some(time_act) => {
                let open = self.words.format("HAVOK_AnimationRow_Open_Time_Act_TT", &[&name]);
                Decoration::Reference {
                    text: self.words.format("HAVOK_AnimationRow_Time_Act", &[&time_act]),
                    tip: Some(open),
                    command: Some(format!("tae/select/{}/{id}", animations.character)),
                    new_view: None,
                }
            }
            None => {
                let text = self.words.get("HAVOK_AnimationRow_No_Time_Act").to_owned();
                Decoration::Warning { text, tip: tip.clone() }
            }
        });
        row.decorations.push(match animations.has_file(name) {
            true => Decoration::Hint { text: self.words.get("HAVOK_AnimationRow_File").to_owned(), tip },
            false => Decoration::Warning { text: self.words.get("HAVOK_AnimationRow_No_File").to_owned(), tip },
        });
    }

    /// `DisplaySelectorAnimation`: the categories that have a time act entry for an id.
    fn selector(&self, value: &Plain, row: &mut PropertyRow) {
        let Some(animations) = self.animations(row) else { return };
        let Some(id) = value.as_integer().and_then(|id| i64::try_from(id).ok()) else { return };
        let tip = self.words.format("HAVOK_AnimationRow_Selector_TT", &[&animations.character]);
        let name = |category| format_animation_name(category, id, animations.category_size);
        let names: Vec<_> = animations.categories(id).map(name).collect();
        if names.is_empty() {
            let text = self.words.get("HAVOK_AnimationRow_Selector_None").to_owned();
            return row.decorations.push(Decoration::Warning { text, tip: Some(tip) });
        }
        let mut text = names[..names.len().min(IN_ROW)].join(", ");
        if names.len() > IN_ROW {
            text += &format!(", +{}", names.len() - IN_ROW);
        }
        let more = if names.len() > IN_TIP { "\n..." } else { "" };
        row.decorations.push(Decoration::Hint {
            text: self.words.format("HAVOK_AnimationRow_Selector", &[&names.len(), &text]),
            tip: Some(format!("{tip}\n\n{}{more}", names[..names.len().min(IN_TIP)].join("\n"))),
        });
    }
}

/// What an index can be: `Event/12`, where 12 is the object with the names, or the state machine with the states.
pub(crate) fn options(project: &Project, name: &str) -> Result<Vec<Choice>> {
    let wrong = || AppError::not_found(format!("There are no options \"{name}\""));
    let (role, id) = name.split_once('/').ok_or_else(wrong)?;
    let role = ROLES.into_iter().find(|known| format!("{known:?}") == role).ok_or_else(wrong)?;
    let (doc, place) = find(project, id.parse().map_err(|_| wrong())?)?;
    let symbols = Symbols::of(doc).ok_or_else(gone)?;
    let behavior = Behavior::new(doc.document(), &symbols);
    let choice = |(index, name): (i32, &str)| Choice { value: index.to_string(), label: format!("{index}: {name}") };
    if role == IndexRole::State {
        return Ok(behavior.state_names(&place).map(choice).collect());
    }
    let words = project.shared.get::<Localization>();
    let none = Choice { value: "-1".to_owned(), label: words.get("HAVOK_BehaviorIndex_None").to_owned() };
    let names = behavior.names(role).unwrap_or_default();
    Ok(std::iter::once(none).chain((0..).zip(names.iter()).map(choice)).collect())
}

/// The character whose animations the clips of the file of a view name, as long as they aren't read.
pub(super) fn unread_animations(project: &Project, view: HistoryId) -> Option<String> {
    let doc = HavokViews::doc(project, view)?;
    let (binder, _) = project.parts.get::<crate::bank::HavokBank>().ok()?.file_of(doc)?;
    let doc = project.parts.get::<crate::doc_model::HavokDocs>().ok()?.get(doc).ok()?;
    Symbols::of(doc)?;
    Animations::get(project, &binder.name).is_none().then(|| binder.name.clone())
}
