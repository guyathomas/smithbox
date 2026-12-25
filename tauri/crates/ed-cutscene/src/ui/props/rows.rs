use sb_contract::{Decoration, Project, PropertyRow, Result, Widget};
use sb_core::filter::{Candidate, Filter};
use sb_core::props::format;
use sb_fields::Value;
use sb_scripts::mqb::{Parameter, ParameterValue};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};

use super::values::{parts_of, parts_of_key, type_of, widget_of};
use super::{Found, KeyButton, Owner};
use crate::core::bank::CutsceneBank;
use crate::core::meta::Meta;
use crate::core::resource_types::can_template;
use crate::ui::links;
use crate::ui::scene::{is_character, Actor, Scene};
use crate::ui::timeline::type_name;
use crate::ui::views::CutsceneViews;

pub(super) const START: &str = "Start";
pub(super) const LENGTH: &str = "Length";
pub(super) const UNK18: &str = "Unk18 / Unk1C";
pub(super) const NAME: &str = "Name";

/// An event has dozens of them at times.
const MOST_TRANSFORMS: usize = 16;

struct Rows<'a> {
    project: &'a Project,
    words: &'a Localization,
    meta: &'a Meta,
    found: &'a Found<'a>,
    filter: Filter,
    /// Whether parameters have the names that people gave them.
    community: bool,
    open: &'a [String],
    rows: Vec<PropertyRow>,
}

pub(super) fn rows(project: &Project, found: &Found, view: Option<u32>, open: &[String]) -> Result<Vec<PropertyRow>> {
    let views = project.parts.get::<CutsceneViews>()?;
    let bank = project.parts.get::<CutsceneBank>()?;
    // The view can have been closed
    let view = view.and_then(|view| views.get(view).ok());
    let settings = project.shared.get::<Settings>();
    let words = project.shared.get::<Localization>();
    let mut rows = Rows {
        project,
        words: &words,
        meta: &bank.meta,
        found,
        filter: view.map_or_else(|| Filter::parse("", false), |view| view.property_search.filter()),
        community: settings.cutscene_editor.CutsceneEditor_Properties_Display_Community_Names,
        open,
        rows: Vec::new(),
    };
    rows.event();
    let shown = view.and_then(|view| view.shown(bank)).filter(|shown| shown.cut.id == found.cut.id);
    let scene = shown.map(|shown| Scene::new(project, &shown)).transpose()?;
    rows.resource(scene.as_ref());
    rows.parameters(Owner::Event, &found.event.data.parameters, true);
    rows.transforms();
    rows.timeline();
    Ok(rows.rows)
}

fn vector(vector: sb_io::Vector3) -> String {
    let number = |number: f32| format(&Value::F32((number * 1000.0).round() / 1000.0 + 0.0));
    format!("({}, {}, {})", number(vector.x), number(vector.y), number(vector.z))
}

impl Rows<'_> {
    fn text(&self, key: &str) -> String {
        self.words.get(key).to_owned()
    }

    fn heading(&mut self, path: &str, label: String) {
        self.rows.push(PropertyRow { label, read_only: true, ..PropertyRow::new(path, Widget::Group, "") });
    }

    /// Whether a group is open. All are closed at first.
    fn group(&mut self, path: &str, label: String, children: usize, depth: u8) -> bool {
        let row = PropertyRow::new(path, Widget::Group, "");
        self.rows.push(PropertyRow { label, depth, read_only: true, children: children as u32, ..row });
        self.open.iter().any(|open| open == path)
    }

    fn fact(&mut self, path: &str, label: &str, text: impl Into<String>) {
        let row = PropertyRow::new(path, Widget::Text { multiline: false }, text);
        self.rows.push(PropertyRow { label: self.text(label), read_only: true, ..row });
    }

    fn event(&mut self) {
        let event = &self.found.event.data;
        self.heading("Event", self.text("CUTSCENE_Properties_Event"));
        self.fact("ID", "CUTSCENE_Properties_Event_Id", event.id.to_string());
        let number = |path: &str, label: String, number: i32| {
            let row = PropertyRow::new(path, Widget::Number { step: Some(1.0) }, number.to_string());
            PropertyRow { label, ..row }
        };
        let start = number(START, self.text("CUTSCENE_Properties_Start"), event.start_frame);
        let mut length = number(LENGTH, self.text("CUTSCENE_Properties_Duration"), event.duration);
        let end = event.start_frame.saturating_add(event.duration);
        length.decorations.push(Decoration::hint(self.words.format("CUTSCENE_Properties_Frames_End", &[&end])));
        self.rows.extend([start, length]);
        if self.group("Advanced", self.text("CUTSCENE_Properties_Advanced"), 1, 0) {
            let row = number(UNK18, UNK18.to_owned(), event.unk18);
            self.rows.push(PropertyRow { depth: 1, help: self.text("CUTSCENE_Properties_Unk18_TT"), ..row });
        }
    }

    fn resource(&mut self, scene: Option<&Scene>) {
        let content = self.found.content;
        let Some(resource) = content.resource_of(self.found.event) else { return };
        let place_of = |id: u32| content.resources.iter().position(|other| other.id == id).unwrap_or_default();
        self.heading("Resource", self.text("CUTSCENE_Properties_Resource"));
        let name = PropertyRow::new(NAME, Widget::Text { multiline: false }, &resource.data.name);
        // Models, cameras and animations are found in the Havok file by their name
        let read_only = !can_template(resource.kind());
        self.rows.push(PropertyRow { label: self.text("CUTSCENE_Properties_Name"), read_only, ..name });
        let kind = format!("{} ({})", type_name(self.project, resource.kind()), resource.kind());
        self.fact("Type", "CUTSCENE_Properties_Type", kind);
        self.fact("Index", "CUTSCENE_Properties_Index", place_of(resource.id).to_string());
        if let Some(parent) = resource.parent.id().and_then(|parent| content.resource(parent)) {
            let parent = format!("{} ({})", parent.data.name, place_of(parent.id));
            self.fact("Parent", "CUTSCENE_Properties_Parent", parent);
        }
        if let Some(path) = resource.data.path.as_deref().filter(|path| !path.is_empty()) {
            self.fact("Path", "CUTSCENE_Properties_Path", path);
        }
        self.parameters(Owner::Resource, &resource.data.parameters, true);
        let actors = scene.map(|scene| scene.actors.as_slice()).unwrap_or_default();
        if let Some(actor) = actors.iter().find(|actor| actor.resource.id == resource.id) {
            self.actor(actor);
        }
    }

    /// Who it is: the part of a map that its looks come from, or the player.
    fn actor(&mut self, actor: &Actor) {
        let none = self.text("CUTSCENE_Properties_None");
        let model = actor.model.clone().unwrap_or_else(|| none.clone());
        self.fact("Model", "CUTSCENE_Properties_Model", model);
        let bones = actor.track.map_or_else(|| none.clone(), |track| track.skeleton.bones.len().to_string());
        self.fact("Bones", "CUTSCENE_Properties_Bones", bones);
        let part = "CUTSCENE_Properties_Map_Part";
        if let Some(cast) = actor.cast {
            self.fact("MapPart", part, format!("{}: {}", cast.map, cast.part));
            let npc = if cast.npc_param > 0 { cast.npc_param.to_string() } else { none.clone() };
            self.fact("NpcParam", "CUTSCENE_Properties_Npc_Param", npc);
            if actor.is_human() {
                let init = if cast.chara_init >= 0 { cast.chara_init.to_string() } else { none };
                self.fact("CharaInitParam", "CUTSCENE_Properties_Chara_Init", init);
            }
        } else if actor.is_player() {
            self.fact("MapPart", part, self.text("CUTSCENE_Properties_Player"));
        } else if actor.model.as_deref().is_some_and(is_character) {
            self.fact("MapPart", part, self.text("CUTSCENE_Properties_No_Map_Part"));
        }
    }

    fn parameters(&mut self, owner: Owner, all: &[Parameter], has_heading: bool) {
        if all.is_empty() {
            return;
        }
        let names: Vec<_> = all.iter().map(|parameter| self.meta.find(&parameter.name).unwrap_or_default()).collect();
        let is_shown =
            |place: &usize| self.filter.matches(&Candidate::new(&all[*place].name).alias(&names[*place].name));
        let shown: Vec<usize> = (0..all.len()).filter(is_shown).collect();
        if has_heading {
            let counts: [&dyn Argument; 2] = [&shown.len(), &all.len()];
            let label = match self.filter.is_empty() {
                true => self.words.format("CUTSCENE_Properties_Parameters", &counts[1..]),
                false => self.words.format("CUTSCENE_Properties_Parameters_Filtered", &counts),
            };
            self.heading(&format!("{}.", owner.name()), label);
        }
        for place in shown {
            let (parameter, about) = (&all[place], &names[place]);
            let path = format!("{}.{place}", owner.name());
            let parts = parts_of(&parameter.value);
            let mut row = PropertyRow::new(&path, widget_of(&parameter.value), "");
            row.cells[0].text = match &parameter.value {
                ParameterValue::Custom(data) => vec![format(&Value::Bytes(data.clone()))],
                _ => parts.iter().map(|(_, value)| format(value)).collect(),
            };
            row.read_only = parts.is_empty();
            row.name.clone_from(&parameter.name);
            let (label, other) = match self.community && !about.name.is_empty() {
                true => (&about.name, &parameter.name),
                false => (&parameter.name, &about.name),
            };
            row.label.clone_from(label);
            let kind = type_of(parameter);
            let help = [other.as_str(), &kind, &about.description];
            row.help = help.into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n\n");
            row.decorations = links::decorations(self.project, self.found.cutscene, all, place);
            self.rows.push(row);
            self.keys(&path, parameter);
        }
    }

    /// The keys that move a value over time.
    fn keys(&mut self, path: &str, parameter: &Parameter) {
        let count: usize = parameter.sequences.iter().map(|sequence| sequence.points.len()).sum();
        if parameter.sequences.is_empty() {
            return;
        }
        let is_only = parameter.sequences.len() == 1;
        let label = self.words.format("CUTSCENE_Properties_Animated", &[&count]);
        // The group is for all sequences, and the path of the first would be the same as its own
        let group = if is_only { format!("{path}/0") } else { format!("{path}/") };
        let is_open = self.group(&group, label, count, 1);
        let button = |button: KeyButton| Decoration::Custom {
            name: "cutscene/key".to_owned(),
            data: serde_json::to_value(button).expect("it is a name"),
        };
        for (place, sequence) in parameter.sequences.iter().enumerate().filter(|_| is_open) {
            if !is_only {
                let about: [&dyn Argument; 2] = [&place, &sequence.value_index];
                let label = self.words.format("CUTSCENE_Properties_Sequence", &about);
                let row = PropertyRow::new(format!("{path}/{place}"), Widget::Group, "");
                self.rows.push(PropertyRow { label, depth: 2, read_only: true, ..row });
            }
            if let Some(row) = self.rows.last_mut().filter(|_| !sequence.points.is_empty()) {
                row.decorations.push(button(KeyButton::Add));
            }
            for (number, key) in sequence.points.iter().enumerate() {
                let labels = ["CUTSCENE_Keys_Frame", "CUTSCENE_Properties_Value"].map(|key| self.text(key));
                let widget = Widget::Vector { labels: labels.into(), step: Some(0.01) };
                let mut row = PropertyRow::new(format!("{path}/{place}/{number}"), widget, "");
                row.cells[0].text = parts_of_key(key).iter().map(|(_, value)| format(value)).collect();
                row.label = number.to_string();
                row.depth = if is_only { 2 } else { 3 };
                if sequence.points.len() > 1 {
                    row.decorations.push(button(KeyButton::Delete));
                }
                self.rows.push(row);
            }
        }
    }

    fn transforms(&mut self) {
        let transforms = &self.found.event.data.transforms;
        if transforms.is_empty() {
            return;
        }
        let label = self.words.format("CUTSCENE_Properties_Transforms", &[&transforms.len()]);
        self.heading("Transforms", label);
        for (place, key) in transforms.iter().enumerate().take(MOST_TRANSFORMS) {
            let [at, turn, size] = [key.translation, key.rotation, key.scale].map(vector);
            let row = PropertyRow::new(
                format!("Transforms.{place}"),
                Widget::Text { multiline: false },
                format!("{at}  rot {turn}  scale {size}"),
            );
            self.rows.push(PropertyRow { label: format!("f{:.0}", key.frame), read_only: true, ..row });
        }
    }

    fn timeline(&mut self) {
        let cut = self.found.cut;
        let Some(timeline) = cut.timeline_of(self.found.event.id) else { return };
        let place_of = |id: u32| cut.timelines.iter().position(|other| other.id == id);
        let parent = timeline.parent.id().and_then(place_of).map_or(-1, |place| place as i32);
        let place = place_of(timeline.id).unwrap_or_default();
        let label = self.words.format("CUTSCENE_Properties_Timeline", &[&place, &parent]);
        self.heading("Timeline", label);
        self.parameters(Owner::Timeline, &timeline.parameters, false);
        if let Some(map) = links::timeline_map(self.project, &timeline.parameters) {
            let row = PropertyRow::new("Map", Widget::Text { multiline: false }, "");
            let label = self.text("CUTSCENE_List_Map");
            self.rows.push(PropertyRow { label, read_only: true, decorations: map, ..row });
        }
    }
}
