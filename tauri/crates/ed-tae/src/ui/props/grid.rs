use sb_contract::list::VanillaStatus;
use sb_contract::{Project, PropertyRow, Target, Widget};
use sb_core::filter::{Candidate, Filter};
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use crate::tae_data::TimeActSource;
use crate::tae_edit::{PropertyFilter, TimeActViews};

/// Collects the rows that the filter of the view leaves.
pub(super) struct Grid<'a> {
    pub project: &'a Project,
    words: &'a Localization,
    filter: Filter,
    pub rows: Vec<PropertyRow>,
}

/// The widget `tae/vanilla`: how something compares with what the game has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VanillaMark {
    pub status: VanillaStatus,
    pub can_revert: bool,
}

impl<'a> Grid<'a> {
    pub fn new(project: &'a Project, words: &'a Localization, target: &Target) -> Self {
        // The view can have been closed
        let views = project.parts.get::<TimeActViews>().ok();
        let view = target.view.and_then(|view| views?.get(view).ok());
        let filter = view.map(|view| view.property_filter().clone()).unwrap_or_default();
        let PropertyFilter { text, exact } = filter;
        Self { project, words, filter: Filter::parse(&text, exact), rows: Vec::new() }
    }

    pub fn text(&self, key: &str) -> String {
        self.words.get(key).to_owned()
    }

    pub fn format(&self, key: &str, arguments: &[&dyn Argument]) -> String {
        self.words.format(key, arguments)
    }

    pub fn is_shown(&self, name: &str, other_name: &str) -> bool {
        self.filter.matches(&Candidate::new(name).alias(other_name))
    }

    /// `label` is also a key of the texts, with `_TT` for its help.
    pub fn row(&self, path: &str, label: &str, widget: Widget, text: impl Into<String>) -> PropertyRow {
        PropertyRow {
            label: self.text(label),
            help: self.text(&format!("{label}_TT")),
            ..PropertyRow::new(path, widget, text)
        }
    }

    /// If the filter leaves it.
    pub fn add(&mut self, row: PropertyRow) {
        if self.is_shown(&row.label, "") {
            self.rows.push(row);
        }
    }

    pub fn read_only(&mut self, path: &str, label: &str, text: impl Into<String>) {
        let row = self.row(path, label, Widget::Text { multiline: false }, text);
        self.add(PropertyRow { read_only: true, ..row });
    }

    /// `None` as the status: there is nothing to compare with, or not yet. The details are lines.
    pub fn vanilla(&mut self, source: &TimeActSource, status: Option<VanillaStatus>, details: &[String]) {
        let status = status.unwrap_or(VanillaStatus::NoVanilla);
        let key = match status {
            VanillaStatus::Unchanged => "TAE_Vanilla_Status_Same",
            VanillaStatus::Modified => "TAE_Vanilla_Status_Modified",
            VanillaStatus::Added => "TAE_Vanilla_Status_Added",
            _ if source.open().is_none_or(|open| open.vanilla().is_none()) => "TAE_Vanilla_Status_Reading",
            _ => "TAE_Vanilla_Status_Unknown",
        };
        let mark = VanillaMark { status, can_revert: status == VanillaStatus::Modified };
        let data = serde_json::to_value(mark).expect("it has only names and flags");
        let widget = Widget::Custom { name: "tae/vanilla".to_owned(), data };
        let mut row = self.row("Vanilla", "TAE_PropertiesWindow_Vanilla", widget, self.text(key));
        if !details.is_empty() {
            row.help += "\n\n";
            row.help += &details.join("\n");
        }
        self.add(PropertyRow { read_only: true, ..row });
    }
}
