use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use sb_settings::Localization;

use super::bindings::{same, PathProblem};
use super::symbols::{int, is_state_machine, Behavior};
use crate::bank::stem;
use crate::doc_model::{class_of, HavokMeta, IndexRole, Place};

/// Fields that the games bind, although no file has them. Seen on `hkbStateMachine` in Elden Ring, Nightreign and Dark Souls 3.
const RUNTIME_FIELDS: [&str; 2] = ["isActive", "currentStateId"];

/// Something that makes the game crash, or that does nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The object or record that has it.
    pub object: Place,
    pub kind: ProblemKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// The number in a field stands for nothing.
    NoName { field: String, role: IndexRole, index: i32 },
    /// A list has another length than the names that it goes with.
    Length { list: &'static str, len: usize, names: &'static str, wanted: usize },
    /// Transitions find a state by its id, so only the first of these is ever found.
    SameId { id: i32, states: Vec<String> },
    /// The number of a clip's animation is behind the end of the list of animations.
    NoAnimation { id: i32, count: usize },
    /// The number of a clip's animation is that of another one than its name.
    OtherAnimation { id: i32, listed: String, name: String },
    /// A binding leads to no field.
    Path { path: String, problem: PathProblem },
}

impl Problem {
    pub fn text(&self, words: &Localization) -> String {
        match &self.kind {
            ProblemKind::NoName { field, role, index } => {
                words.format("HAVOK_Validator_Index_Missing", &[field, &words.get(role.key()), index])
            }
            ProblemKind::Length { list, len, names, wanted } => {
                words.format("HAVOK_Validator_Length_Mismatch", &[list, len, names, wanted])
            }
            ProblemKind::SameId { id, states } => {
                words.format("HAVOK_Validator_Duplicate_State_ID", &[id, &states.join(", ")])
            }
            ProblemKind::NoAnimation { id, count } => words.format("HAVOK_Validator_Internal_ID_Missing", &[id, count]),
            ProblemKind::OtherAnimation { id, listed, name } => {
                words.format("HAVOK_Validator_Internal_ID_Mismatch", &[id, listed, name])
            }
            ProblemKind::Path { path, problem } => {
                words.format("HAVOK_Validator_Binding_Path", &[path, &problem.text(words)])
            }
        }
    }
}

impl IndexRole {
    /// The localization key of what it is an index of.
    pub fn key(self) -> &'static str {
        match self {
            Self::Event => "HAVOK_BehaviorIndex_Role_Event",
            Self::Variable => "HAVOK_BehaviorIndex_Role_Variable",
            Self::State => "HAVOK_BehaviorIndex_Role_State",
            Self::CharacterProperty => "HAVOK_BehaviorIndex_Role_Character_Property",
            Self::Animation => "HAVOK_BehaviorIndex_Role_Animation",
        }
    }
}

impl Behavior<'_> {
    /// What is wrong with the file (`HavokBehaviorValidator.cs`). The files of the games have nothing of it. Animations that the
    /// character doesn't have are no problem, since behaviors that several characters use name them too.
    pub fn problems(&self, meta: &HavokMeta) -> Vec<Problem> {
        let mut problems = Vec::new();
        self.check_indices(meta, &mut problems);
        self.check_lengths(&mut problems);
        self.check_state_ids(&mut problems);
        self.check_animations(&mut problems);
        self.check_bindings(&mut problems);
        problems
    }

    fn check_indices(&self, meta: &HavokMeta, problems: &mut Vec<Problem>) {
        // Of each machine that was asked for. Going through its states for every transition takes long when it has many
        let mut states: HashMap<Place, HashSet<i32>> = HashMap::new();
        for object in self.symbols.objects() {
            let Some(record) = self.record(object) else { continue };
            for (field, role) in &*meta.index_fields(self.document.profile.sdk, record.ty()) {
                let Some(index) = int(record, &record.ty().fields()[*field].name) else { continue };
                let role = self.role_in(object, *role);
                let is_known = match role {
                    IndexRole::State => self.owning_state_machine(object).is_some_and(|machine| {
                        let ids = |machine: &Place| self.state_names(machine).map(|(id, _)| id).collect();
                        states.entry(machine).or_insert_with_key(ids).contains(&index)
                    }),
                    _ => index == -1 || self.names(role).is_some_and(|names| names.get(index).is_some()),
                };
                if !is_known {
                    let field = class_of(record.ty()).field_name(*field);
                    let kind = ProblemKind::NoName { field, role, index };
                    problems.push(Problem { object: object.clone(), kind });
                }
            }
        }
    }

    /// What a field of an object is an index of. A binding has one field for variables and character properties.
    pub(super) fn role_in(&self, object: &Place, role: IndexRole) -> IndexRole {
        match role {
            IndexRole::Variable if self.is_character_property(object) => IndexRole::CharacterProperty,
            role => role,
        }
    }

    fn check_lengths(&self, problems: &mut Vec<Problem>) {
        let Some(data) = &self.symbols.graph_data else { return };
        let mut check =
            |object: &Place, list: &'static str, role: IndexRole, names: &'static str, can_be_empty: bool| {
                let Some(wanted) = self.names(role).map(|names| names.len()) else { return };
                let items = object.field(self.document, list).and_then(|list| list.items(self.document));
                let Some(len) = items.map(|items| items.len()) else { return };
                if len != wanted && !(can_be_empty && len == 0) {
                    let kind = ProblemKind::Length { list, len, names, wanted };
                    problems.push(Problem { object: object.clone(), kind });
                }
            };
        check(data, "m_eventInfos", IndexRole::Event, "m_eventNames", false);
        check(data, "m_variableInfos", IndexRole::Variable, "m_variableNames", false);
        // 113 files of Elden Ring have none
        check(data, "m_variableBounds", IndexRole::Variable, "m_variableNames", true);
        let properties = "m_characterPropertyNames";
        check(data, "m_characterPropertyInfos", IndexRole::CharacterProperty, properties, false);
        if let Some(values) = data.target_in(self.document, "variableInitialValues") {
            check(&values, "m_wordVariableValues", IndexRole::Variable, "m_variableNames", false);
        }
    }

    fn check_state_ids(&self, problems: &mut Vec<Problem>) {
        for machine in self.symbols.objects().iter().filter(|object| self.record(object).is_some_and(is_state_machine))
        {
            let mut ids: IndexMap<i32, Vec<String>> = IndexMap::new();
            for (id, name) in self.state_names(machine) {
                ids.entry(id).or_default().push(name.to_owned());
            }
            for (id, states) in ids.into_iter().filter(|(_, states)| states.len() > 1) {
                problems.push(Problem { object: machine.clone(), kind: ProblemKind::SameId { id, states } });
            }
        }
    }

    /// The files of Dark Souls 3 have no list of the animations.
    fn check_animations(&self, problems: &mut Vec<Problem>) {
        let Some(animations) = self.names(IndexRole::Animation).filter(|names| !names.is_empty()) else { return };
        for clip in &self.symbols.clips {
            let id = self.int(clip, "animationInternalId");
            let name = self.text(clip, "animationName");
            let kind = match animations.get(id).map(stem) {
                None => ProblemKind::NoAnimation { id, count: animations.len() },
                Some(listed) if same(listed, name) => continue,
                Some(listed) => ProblemKind::OtherAnimation { id, listed: listed.to_owned(), name: name.to_owned() },
            };
            problems.push(Problem { object: clip.clone(), kind });
        }
    }

    fn check_bindings(&self, problems: &mut Vec<Problem>) {
        for set in &self.symbols.binding_sets {
            for bindable in self.symbols.parents(set) {
                for binding in self.bindings(set) {
                    let path = self.text(&binding, "memberPath");
                    if RUNTIME_FIELDS.iter().any(|field| same(field, path)) {
                        continue;
                    }
                    if let Err(problem) = self.check_path(bindable, path) {
                        let kind = ProblemKind::Path { path: path.to_owned(), problem };
                        problems.push(Problem { object: bindable.clone(), kind });
                    }
                }
            }
        }
    }
}
