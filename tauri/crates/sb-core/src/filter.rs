//! The filter syntax of `EditorFilters.cs`, which the search box above every list has. `|` between terms matches any of
//! them, `+` inside one asks for all of them, and `!` in front of a term excludes what it matches.

use std::cell::OnceCell;

use sb_contract::list::VanillaStatus;
use sb_io::encoding::to_lower_invariant;

/// A search, parsed once for all entries of a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Any of these matches. None at all: everything does.
    any: Vec<Vec<Term>>,
    exact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Term {
    text: String,
    negated: bool,
    alternate: Option<String>,
}

/// What a filter looks at in one entry: `Candidate::new("c1000").alias("Asylum Demon").status(&|| ..)`.
#[derive(Clone, Copy, Default)]
pub struct Candidate<'a> {
    pub text: &'a str,
    /// The name people gave it.
    pub alias: &'a str,
    /// Anything else to search.
    pub secondary: &'a str,
    /// Exact terms may also be one part of the text between `_`.
    pub split_text: bool,
    /// Exact terms may also be one word of the alias.
    pub split_alias: bool,
    /// For lists that colour their entries by it: the terms `modified` and `added` then match this and never the text.
    /// Asked only when such a term is there, and once.
    pub status: Option<&'a dyn Fn() -> VanillaStatus>,
}

impl<'a> Candidate<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, ..Self::default() }
    }

    #[must_use]
    pub fn alias(self, alias: &'a str) -> Self {
        Self { alias, ..self }
    }

    #[must_use]
    pub fn secondary(self, secondary: &'a str) -> Self {
        Self { secondary, ..self }
    }

    #[must_use]
    pub fn split_text(self) -> Self {
        Self { split_text: true, ..self }
    }

    #[must_use]
    pub fn split_alias(self) -> Self {
        Self { split_alias: true, ..self }
    }

    #[must_use]
    pub fn status(self, status: &'a dyn Fn() -> VanillaStatus) -> Self {
        Self { status: Some(status), ..self }
    }
}

impl Filter {
    /// `exact` is the box beside the search: a term then has to be the whole text.
    pub fn parse(text: &str, exact: bool) -> Self {
        // Only no text at all lets everything through; blanks are a term like any other, as in C#
        if text.is_empty() {
            return Self::default();
        }
        let lower = to_lower_invariant(text.trim());
        let all = |terms: &str| terms.trim().split('+').map(|term| Term::parse(term.trim())).collect();
        Self { any: lower.split('|').map(all).collect(), exact }
    }

    /// Gives terms a second form that also counts as a match, such as `52_55` for `5255`. It gets each term in lower
    /// case and without its `!`.
    #[must_use]
    pub fn with_alternates(mut self, alternate: impl Fn(&str) -> Option<String>) -> Self {
        for term in self.any.iter_mut().flatten() {
            term.alternate = alternate(&term.text);
        }
        self
    }

    /// Whether everything matches, so that a list can skip the work.
    pub fn is_empty(&self) -> bool {
        self.any.is_empty()
    }

    /// Whether a term asks for the vanilla state.
    pub fn has_status_term(&self) -> bool {
        self.any.iter().flatten().any(Term::is_status)
    }

    pub fn matches(&self, candidate: &Candidate) -> bool {
        if self.any.is_empty() {
            return true;
        }
        let lower = |text: &str| to_lower_invariant(text.trim());
        let entry = Entry {
            text: lower(candidate.text),
            alias: lower(candidate.alias),
            secondary: lower(candidate.secondary),
            exact: self.exact,
            candidate,
        };
        let known = OnceCell::new();
        let status = |ask: &dyn Fn() -> VanillaStatus| *known.get_or_init(ask);
        let holds = |term: &Term| {
            let found = match candidate.status {
                Some(ask) if term.is_status() => {
                    let wanted = if term.text == ADDED { VanillaStatus::Added } else { VanillaStatus::Modified };
                    status(ask) == wanted
                }
                _ => entry.has(&term.text) || term.alternate.as_ref().is_some_and(|text| entry.has(text)),
            };
            found != term.negated
        };
        self.any.iter().any(|all| all.iter().all(holds))
    }
}

const MODIFIED: &str = "modified";
const ADDED: &str = "added";

impl Term {
    fn parse(text: &str) -> Self {
        // A lone ! is text
        match text.strip_prefix('!') {
            Some(rest) if !rest.is_empty() => Self { text: rest.trim().to_owned(), negated: true, alternate: None },
            _ => Self { text: text.to_owned(), negated: false, alternate: None },
        }
    }

    fn is_status(&self) -> bool {
        self.text == MODIFIED || self.text == ADDED
    }
}

/// A candidate in lower case.
struct Entry<'a> {
    text: String,
    alias: String,
    secondary: String,
    exact: bool,
    candidate: &'a Candidate<'a>,
}

impl Entry<'_> {
    fn has(&self, term: &str) -> bool {
        let is = |text: &str| if self.exact { text == term } else { text.contains(term) };
        is(&self.text)
            || (!self.alias.is_empty() && is(&self.alias))
            || (!self.secondary.is_empty() && is(&self.secondary))
            || (self.candidate.split_text && self.text.split('_').any(is))
            || (self.candidate.split_alias && self.alias.split(' ').any(is))
    }
}
