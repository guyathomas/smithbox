use sb_contract::{Decoration, Project, PropertyRow};
use sb_fields::Value;
use sb_project::project_model::{AliasEntry, AliasType};
use sb_settings::settings::{Localization, Settings};

use super::lists::{alias_type, aliases, find_alias, find_enum, has_character_files};
use super::{convert_to_i64, parse_i32, resolve, Found, Link, ParamLink, Resolved};
use crate::props::format;

/// Shown for what isn't there.
const MISSING: &str = "---";

/// So many events of one sound are in the menu.
const SOUNDS: usize = 8;

/// The name of the file of an effect, where nothing tells another one.
fn effect_file(id: i64) -> String {
    format!("f{id:09}")
}

/// Adds what the value of a row leads to, unless the settings of the Param Editor hide it, which also count for other editors:
/// `ParamEditor_Field_List_Display_References` for param rows, and `ParamEditor_Field_List_Display_Enums` for project enums. The
/// rest is up to the editor. The C# Map Editor shows enums, and the Cutscene Editor param rows, whatever the settings are:
/// that is [`decorations`].
pub fn add(project: &Project, row: &mut PropertyRow, link: &Link, value: &Value) {
    let settings = project.shared.get::<Settings>();
    let shown = match link {
        Link::Param { .. } => settings.param_editor.ParamEditor_Field_List_Display_References,
        Link::Enum { .. } => settings.param_editor.ParamEditor_Field_List_Display_Enums,
        _ => true,
    };
    if shown {
        row.decorations.extend(decorations(project, link, value));
    }
}

/// All that [`add`] adds, whatever the settings are.
pub fn decorations(project: &Project, link: &Link, value: &Value) -> Vec<Decoration> {
    let words = project.shared.get::<Localization>();
    let mut all = Decorations { project, words: &words, link, list: Vec::new() };
    match link {
        Link::Param { params } => all.param(params, value),
        Link::Effect | Link::Sound { .. } | Link::Alias { .. } | Link::Animation { .. } => all.named(value),
        Link::TalkScript { .. } | Link::MapGimmick => all.script(value),
        Link::Enum { name } => all.project_enum(name, value),
    }
    all.list
}

struct Decorations<'a> {
    project: &'a Project,
    words: &'a Localization,
    link: &'a Link,
    list: Vec<Decoration>,
}

impl Decorations<'_> {
    fn text(&self, key: &str) -> String {
        self.words.get(key).to_owned()
    }

    fn menu(&mut self, label: String, tip: &str, command: String) {
        self.list.push(Decoration::Menu { label, tip: Some(self.text(tip)), command: Some(command) });
    }

    /// A grey entry of the menu.
    fn note(&mut self, label: String) {
        self.list.push(Decoration::Menu { label, tip: None, command: None });
    }

    fn missing(&mut self, tip: Option<String>) {
        self.list.push(Decoration::Reference { text: MISSING.to_owned(), tip, command: None, new_view: None });
    }

    fn pick(&mut self, label: &str) {
        let link = serde_json::to_value(self.link).expect("a link has only text and numbers");
        self.list.push(Decoration::Pick { label: self.text(label), link });
    }

    fn label(&mut self, text: String) {
        self.list.push(Decoration::Label { text, active: true });
    }

    /// `ParamReferenceHelper`
    fn param(&mut self, params: &[ParamLink], value: &Value) {
        // Asked also without an id: the answer says whether there are such params
        let id = parse_i32(value);
        let Some(resolved) = resolve(self.project, self.link, id.unwrap_or(-1).into()) else { return };
        // `<NpcParam` and below it `NpcThinkParam !Bullet>`: those that don't hold now come last
        let (active, inactive): (Vec<_>, Vec<_>) = params.iter().partition(|link| link.active);
        let names = active.iter().map(|link| (link.param.clone(), true));
        let mut names: Vec<_> = names.chain(inactive.iter().map(|link| (format!("!{}", link.param), false))).collect();
        if let Some((first, _)) = names.first_mut() {
            first.insert(0, '<');
        }
        if let Some((last, _)) = names.last_mut() {
            last.push('>');
        }
        self.list.extend(names.into_iter().map(|(text, active)| Decoration::Label { text, active }));

        let found = match resolved {
            Resolved::Found(found) if id.is_some() => found,
            Resolved::Reading | Resolved::Unread => return,
            Resolved::Broken(reason) => {
                self.missing(Some(reason.clone()));
                return self.note(reason);
            }
            Resolved::Found(_) | Resolved::Failed => Vec::new(),
        };
        if found.is_empty() {
            self.missing(None);
        }
        for Found { text, command, new_view, .. } in &found {
            self.list.push(Decoration::Reference {
                text: text.clone(),
                tip: None,
                command: Some(command.clone()),
                new_view: new_view.clone(),
            });
        }
        for Found { text, command, new_view, .. } in found {
            let label = |key| self.words.format(key, &[&text]);
            let go = Decoration::menu(label("PARAM_FieldDecorator_ParamRef_Go_To_Action"), command);
            let open = new_view
                .map(|command| Decoration::menu(label("PARAM_FieldDecorator_ParamRef_Go_To_New_View_Action"), command));
            self.list.push(go);
            self.list.extend(open);
        }
        self.pick("PARAM_FieldDecorator_ParamRef_EntrySearch_Hint");
    }

    /// `AliasEnumHelper`, with `FxReferenceHelper` and `SoundReferenceHelper` for what is more than a name.
    ///
    /// The label is the name of the list. In C# each editor has another one ("Name", "Particles" or none), and another text for
    /// a value without an alias; those of the Param Editor are used here.
    fn named(&mut self, value: &Value) {
        let id = match self.link {
            Link::Alias { aliases: AliasType::EventFlags } => convert_to_i64(value).filter(|flag| *flag > 0),
            Link::Alias { .. } | Link::Animation { .. } => None,
            Link::Effect => convert_to_i64(value).filter(|id| (1..=i32::MAX.into()).contains(id)),
            _ => convert_to_i64(value).filter(|id| *id > 0),
        };
        let mut resolved = id.and_then(|id| Some((id, resolve(self.project, self.link, id)?)));
        if let (Link::Effect, Some((id, state @ (Resolved::Reading | Resolved::Failed | Resolved::Unread)))) =
            (self.link, &mut resolved)
        {
            // The FX Editor looks for it
            let (text, command) = (effect_file(*id), format!("fx/select/{id}"));
            *state = Resolved::Found(vec![Found { text, command, ..Found::default() }]);
        }
        // An editor that has these goes there with a click on the name
        let place = resolved.as_ref().and_then(|(id, resolved)| match (self.link, resolved) {
            (_, Resolved::Found(found)) if found.len() == 1 => Some((found[0].text.clone(), found[0].command.clone())),
            (Link::Sound { .. }, Resolved::Found(found)) if !found.is_empty() => {
                Some((id.to_string(), format!("sound/find/{id}")))
            }
            (Link::Sound { .. }, Resolved::Reading) => Some((id.to_string(), format!("sound/find/{id}"))),
            _ => None,
        });

        let list = alias_type(self.link).expect("these links have aliases");
        let known = aliases(self.project).filter(|aliases| !aliases.list(list).is_empty());
        let value = format(value);
        let alias = known.and_then(|aliases| find_alias(aliases, self.link, &value)).cloned();
        let has_files = || has_character_files(self.project);
        let is_listed = known.is_some() || (list == AliasType::Characters && has_files());
        if is_listed || place.is_some() {
            self.label(self.text(list.name_key()));
        }
        self.name(alias.as_ref(), place, is_listed, &value);
        if let Some((id, resolved)) = resolved {
            match self.link {
                Link::Effect => self.effect_menu(id, resolved),
                Link::Alias { .. } => self.warning(resolved),
                _ => self.sound_menu(id, resolved),
            }
        }
        if is_listed {
            self.pick("REFERENCES_Pick");
        }
    }

    fn name(&mut self, alias: Option<&AliasEntry>, place: Option<(String, String)>, is_listed: bool, value: &str) {
        let name = alias.map(|alias| alias.name.clone()).filter(|name| !name.is_empty());
        match (name, place) {
            (name, Some((text, command))) => {
                self.list.push(Decoration::reference(name.unwrap_or(text), command));
            }
            (Some(name), None) => self.list.push(Decoration::hint(name)),
            (None, None) if is_listed => {
                let is_none = alias.is_none() && matches!(value, "0" | "-1");
                let key = if is_none { "None" } else { "Not_Enumerated" };
                self.list.push(Decoration::hint(self.text(&format!("PARAM_FieldDecorator_EnumHelper_{key}"))));
            }
            (None, None) => {}
        }
        if let Some(alias) = alias.filter(|alias| !alias.description.is_empty()) {
            self.list.push(Decoration::hint(&alias.description));
        }
    }

    /// For an event flag that the game ignores. The first line of the reason says it in short.
    fn warning(&mut self, resolved: Resolved) {
        if let Resolved::Broken(reason) = resolved {
            let (text, tip) = match reason.split_once('\n') {
                Some((text, tip)) => (text.to_owned(), Some(tip.to_owned())),
                None => (reason, None),
            };
            self.list.push(Decoration::Warning { text, tip });
        }
    }

    fn effect_menu(&mut self, id: i64, resolved: Resolved) {
        match resolved {
            Resolved::Found(found) if found.is_empty() => {
                self.note(self.words.format("FX_Reference_Missing", &[&effect_file(id)]));
            }
            Resolved::Found(found) => {
                for Found { text, command, .. } in found {
                    let label = self.words.format("FX_Reference_Go_To", &[&text]);
                    self.menu(label, "FX_Reference_Go_To_TT", command);
                }
            }
            Resolved::Broken(reason) => self.note(reason),
            Resolved::Reading | Resolved::Failed | Resolved::Unread => {}
        }
    }

    fn sound_menu(&mut self, id: i64, resolved: Resolved) {
        let found = match resolved {
            Resolved::Found(found) => found,
            Resolved::Reading | Resolved::Unread => return self.note(self.text("SOUND_Reference_Indexing")),
            Resolved::Failed => return self.note(self.text("SOUND_Reference_Index_Failed")),
            Resolved::Broken(reason) => return self.note(reason),
        };
        if found.is_empty() {
            return self.note(self.words.format("SOUND_Reference_Missing", &[&id]));
        }
        let more = found.len().saturating_sub(SOUNDS);
        for Found { text, command, play, .. } in found.into_iter().take(SOUNDS) {
            if let Some(play) = play {
                self.menu(self.words.format("SOUND_Reference_Play", &[&text]), "SOUND_Reference_Play_TT", play);
            }
            self.menu(self.words.format("SOUND_Reference_Go_To", &[&text]), "SOUND_Reference_Go_To_TT", command);
        }
        if more > 0 {
            let label = self.words.format("SOUND_Reference_More", &[&more]);
            self.list.push(Decoration::menu(label, format!("sound/find/{id}")));
        }
    }

    /// `EsdReferenceHelper`
    fn script(&mut self, value: &Value) {
        let first = if *self.link == Link::MapGimmick { 0 } else { 1 };
        let Some(id) = convert_to_i64(value).and_then(|id| i32::try_from(id).ok()).filter(|id| *id >= first) else {
            return;
        };
        let Some(resolved) = resolve(self.project, self.link, id.into()) else { return };
        self.label(format!("<{}>", self.words.get("ESD_Reference_Label")));
        let is_script = matches!(self.link, Link::TalkScript { .. });
        let script = format!("t{id}");
        let is_unread = matches!(resolved, Resolved::Unread | Resolved::Reading);
        let reason = match resolved {
            Resolved::Found(found) if !found.is_empty() => {
                for Found { text, command, .. } in found {
                    self.list.push(Decoration::reference(&text, &command));
                    let label = self.words.format("ESD_Reference_Go_To", &[&text]);
                    self.menu(label, "ESD_Reference_Go_To_TT", command);
                }
                return;
            }
            Resolved::Broken(reason) => reason,
            // The id is that of a row, so there is no name to give
            _ if !is_script => return self.missing(None),
            Resolved::Reading | Resolved::Unread => self.words.format("ESD_Reference_Missing", &[&script]),
            Resolved::Found(_) | Resolved::Failed => self.words.format("ESD_Reference_Missing_All", &[&script]),
        };
        self.missing(Some(reason.clone()));
        self.note(reason);
        if is_unread {
            self.list.push(Decoration::Search {
                label: self.text("ESD_Reference_Search_All"),
                tip: Some(self.text("ESD_Reference_Search_All_TT")),
                link: serde_json::to_value(self.link).expect("a link has only text and numbers"),
                id,
            });
        }
    }

    /// `ProjectEnumHelper`. An enum that the project doesn't have shows nothing.
    fn project_enum(&mut self, name: &str, value: &Value) {
        let Some(found) = find_enum(self.project, name) else { return };
        self.label(found.name);
        let value = format(value);
        if let Some(option) = found.options.into_iter().find(|option| option.key == value) {
            let tip = Some(option.description).filter(|text| !text.is_empty());
            self.list.push(Decoration::Hint { text: option.name, tip });
        }
        self.pick("REFERENCES_Pick");
    }
}
