use std::borrow::Cow;

use indexmap::IndexMap;
use serde::Serialize;
use ts_rs::TS;

use crate::GameReadProfile;

/// What the game does with a file that breaks a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, TS)]
pub enum GameReadSeverity {
    /// Loads, but not as written: a value is ignored, or replaced
    Notice,
    /// Loads, but the game reads wrong or unrelated data
    Wrong,
    /// The game refuses the file, or reads outside it (usually a crash)
    Fatal,
}

/// One place where the game would read a file differently from what was meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameReadIssue {
    /// As the lists of rules name it, such as `FLVER-Version`
    pub rule: &'static str,
    pub severity: GameReadSeverity,
    /// Position in the decompressed file, or -1
    pub offset: i64,
    pub message: String,
}

/// What was found in one file.
#[derive(Debug, Clone)]
pub struct GameReadReport {
    /// The name of the file, without a folder
    pub file: String,
    /// The game the file is for
    pub game: &'static GameReadProfile,
    /// In the order they were found, until the checker puts the most severe first
    pub issues: Vec<GameReadIssue>,
    /// How often each rule was broken, also beyond those that were kept
    pub counts: IndexMap<&'static str, usize>,
    /// Something fatal was found, even if it is only a notice in this file
    pub broken: bool,
    saved_as: String,
}

impl GameReadReport {
    /// One broken rule can hit every vertex or key, so only this many are kept for each.
    pub const MAX_PER_RULE: usize = 20;

    /// `saved_as` is the name of the file being saved, when this one is inside it, or empty.
    pub fn new(file: &str, game: &'static GameReadProfile, saved_as: &str) -> Self {
        Self {
            file: file.to_owned(),
            game,
            issues: Vec::new(),
            counts: IndexMap::new(),
            broken: false,
            saved_as: saved_as.to_owned(),
        }
    }

    /// Whether the game can't use the file. The game's own files break some rules too, which doesn't count here.
    pub fn is_fatal(&self) -> bool {
        self.issues.iter().any(|issue| issue.severity == GameReadSeverity::Fatal)
    }

    pub fn add<'a>(
        &mut self,
        rule: &'static str,
        mut severity: GameReadSeverity,
        offset: i64,
        message: impl Into<Cow<'a, str>>,
    ) {
        self.broken |= severity == GameReadSeverity::Fatal;
        let saved = if self.saved_as.is_empty() { &self.file } else { &self.saved_as };
        if severity > GameReadSeverity::Notice && self.game.is_own_mistake(rule, saved, &self.file) {
            severity = GameReadSeverity::Notice;
        }
        let count = self.counts.entry(rule).or_default();
        *count += 1;
        if *count <= Self::MAX_PER_RULE {
            self.issues.push(GameReadIssue { rule, severity, offset, message: message.into().into_owned() });
        }
    }

    pub fn fatal<'a>(&mut self, rule: &'static str, offset: i64, message: impl Into<Cow<'a, str>>) {
        self.add(rule, GameReadSeverity::Fatal, offset, message);
    }

    pub fn wrong<'a>(&mut self, rule: &'static str, offset: i64, message: impl Into<Cow<'a, str>>) {
        self.add(rule, GameReadSeverity::Wrong, offset, message);
    }

    pub fn notice<'a>(&mut self, rule: &'static str, offset: i64, message: impl Into<Cow<'a, str>>) {
        self.add(rule, GameReadSeverity::Notice, offset, message);
    }
}
