//! A choice belongs to a particular input, occurrence and pair of conflicting
//! values. In a merge of three or more mods, changing an earlier decision can
//! introduce or remove downstream conflicts.
use ed_param::merge::{Resolution, Strategy};
use sb_contract::{AppError, Result};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, TS)]
#[ts(rename = "FullModKind")]
pub(super) enum Kind {
    File,
    BinderEntry,
    Material,
    Gparam,
    Emevd,
    Esd,
    TimeAct,
    Effect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, TS)]
#[ts(rename = "FullModManual")]
pub(super) enum Manual {
    Text,
    Bool,
    Int,
    UInt,
    Float,
}

impl Manual {
    fn valid(self, value: &str) -> bool {
        match self {
            Self::Text => !value.contains('\0'),
            Self::Bool => value.trim().to_ascii_lowercase().parse::<bool>().is_ok(),
            Self::Int => value.trim().parse::<i32>().is_ok(),
            Self::UInt => value.trim().parse::<u32>().is_ok(),
            Self::Float => value.trim().parse::<f32>().is_ok_and(f32::is_finite),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, TS)]
#[ts(rename = "FullModProblem")]
pub(super) struct Problem {
    /// Semantic descriptions can be lossy, e.g. an effect ID and byte length.
    /// This value participates in matching saved choices, but is not display text.
    #[serde(skip)]
    pub inputs: Option<[u8; 32]>,
    pub kind: Kind,
    pub path: String,
    pub source: String,
    pub reason: String,
    pub existing: String,
    pub incoming: String,
    pub manual: Option<Manual>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FullModChoice")]
pub(super) struct Choice {
    pub problem: Problem,
    pub resolution: Resolution,
}

impl Choice {
    pub fn choose(&mut self, resolution: Resolution) -> Result<()> {
        match &resolution {
            Resolution::Manual { value } if !self.problem.manual.is_some_and(|kind| kind.valid(value)) => {
                return Err(AppError::invalid("Invalid manual value for this material field"));
            }
            Resolution::UseSource { .. } => return Err(AppError::invalid("Choose the earlier or later file")),
            _ => {}
        }
        self.resolution = resolution;
        Ok(())
    }
}

pub(super) struct Recorder {
    pub choices: Vec<Choice>,
    pub notes: Vec<String>,
    default: Resolution,
    saved: HashMap<Problem, VecDeque<Resolution>>,
}

impl Recorder {
    pub fn new(strategy: Strategy, saved: &[Choice]) -> Self {
        let mut map = HashMap::<_, VecDeque<_>>::new();
        for c in saved {
            map.entry(c.problem.clone()).or_default().push_back(c.resolution.clone());
        }
        Self { saved: map, default: strategy.resolution(), choices: Vec::new(), notes: Vec::new() }
    }

    pub fn decide(&mut self, problem: Problem) -> Resolution {
        let resolution =
            self.saved.get_mut(&problem).and_then(VecDeque::pop_front).unwrap_or_else(|| self.default.clone());
        self.choices.push(Choice { problem, resolution: resolution.clone() });
        resolution
    }

    pub fn later(&mut self, problem: Problem) -> bool {
        self.decide(problem) == Resolution::UseLater
    }

    /// If a reader rejects either side, discard its partial results and
    /// surface one whole-entry conflict instead.
    pub fn attempt<T>(&mut self, path: &str, run: impl FnOnce(&mut Self) -> Result<T>) -> Option<T> {
        let old = self.choices.len();
        let notes = self.notes.len();
        match run(self) {
            Ok(data) => Some(data),
            Err(error) => {
                for item in self.choices.drain(old..).rev() {
                    self.saved.entry(item.problem).or_default().push_front(item.resolution);
                }
                self.notes.truncate(notes);
                self.notes.push(format!("{path}: {error}"));
                None
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FullModBinder")]
pub(super) struct BinderSummary {
    pub added: usize,
    pub identical: usize,
    pub nested: usize,
    pub materials: usize,
    pub gparams: usize,
    pub events: usize,
    pub effects: usize,
    pub renumbered: usize,
    pub scripts: usize,
}
