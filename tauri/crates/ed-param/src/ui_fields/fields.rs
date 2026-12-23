//! What is known about the fields of a param beside their values: names, help, order, groups.

use std::collections::{HashMap, HashSet};

use sb_contract::ProjectType;
use sb_params::{Column, Field, ParamDef};
use sb_settings::{
    FieldLayoutMode, FieldLayoutUnsortedPlacement, Localization, ParamEditorSettings, ParamFieldNameMode,
};

use crate::assets::{ChanceLot, FieldAnnotation, FieldMeta, ParamAnnotation, ParamAssets, ParamEnum, ParamMeta};

/// The paths of the two rows that aren't fields.
pub const ID: &str = "ID";
pub const NAME: &str = "Name";

/// A field to C# is its name. Where a name is there twice, the later ones get the index of the field too.
pub fn paths(def: &ParamDef, columns: &[Column]) -> Vec<String> {
    let mut used = HashSet::from([ID, NAME]);
    let path = |column: &Column| {
        let name = column.field(def).map_or("", |field| field.internal_name.as_str());
        if used.insert(name) {
            name.to_owned()
        } else {
            format!("{name}#{}", column.field_index())
        }
    };
    columns.iter().map(path).collect()
}

/// The fields of one param type, as one version of the game has them.
pub struct Fields<'a> {
    pub assets: &'a ParamAssets,
    pub settings: &'a ParamEditorSettings,
    pub words: &'a Localization,
    pub def: &'a ParamDef,
    pub columns: &'a [Column],
    pub meta: Option<&'a ParamMeta>,
    pub annotation: Option<&'a ParamAnnotation>,
    /// One for each column.
    pub paths: Vec<String>,
}

/// A row to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Line,
    /// `count` is that of the fields in it when it can be closed, or 0.
    Heading {
        path: String,
        label: String,
        chance: String,
        count: usize,
    },
    /// The index of a column.
    Field {
        column: usize,
        depth: u8,
    },
}

/// Gives a value of the row as text, by the index of its column.
pub type TextOf<'a> = &'a dyn Fn(usize) -> String;

impl<'a> Fields<'a> {
    pub fn new(
        assets: &'a ParamAssets,
        settings: &'a ParamEditorSettings,
        words: &'a Localization,
        def: &'a ParamDef,
        columns: &'a [Column],
    ) -> Self {
        Self {
            assets,
            settings,
            words,
            def,
            columns,
            meta: assets.meta(&def.param_type),
            annotation: assets.param_annotation(&def.param_type, &settings.ParamEditor_Annotation_Language),
            paths: paths(def, columns),
        }
    }

    pub fn field(&self, column: usize) -> &'a Field {
        // The layout was made from this paramdef
        &self.def.fields[self.columns[column].field_index()]
    }

    pub fn meta(&self, column: usize) -> Option<&'a FieldMeta> {
        self.meta?.fields.get(self.columns[column].field_index())
    }

    pub fn annotation(&self, column: usize) -> Option<&'a FieldAnnotation> {
        self.annotation?.fields.get(&self.field(column).internal_name)
    }

    /// The names for the values of a field, unless they are switched off.
    pub fn options(&self, column: usize) -> Option<&'a ParamEnum> {
        let name = self.meta(column)?.enum_name.as_ref()?;
        self.assets.enums.get(name).filter(|_| self.settings.ParamEditor_Field_List_Display_Enums)
    }

    /// Whether the setting for padding hides it.
    pub fn is_hidden(&self, column: usize) -> bool {
        !self.settings.ParamEditor_Field_List_Display_Padding && self.meta(column).is_some_and(|meta| meta.is_padding)
    }

    /// `PropertyRowName`
    pub fn label(&self, column: usize, with_offset: bool) -> String {
        let name = &self.field(column).internal_name;
        let other = self.annotation(column).map(|annotation| annotation.name.as_str());
        let label = match (other.filter(|other| !other.trim().is_empty()), self.settings.ParamEditor_FieldNameMode) {
            (Some(other), ParamFieldNameMode::Community) => other.to_owned(),
            (Some(other), ParamFieldNameMode::Source_Community) => format!("{name} ({other})"),
            (Some(other), ParamFieldNameMode::Community_Source) => format!("{other} ({name})"),
            _ => name.clone(),
        };
        match with_offset && self.settings.ParamEditor_Field_List_Display_Offsets {
            true => format!("0x{} {label}", offset(&self.columns[column])),
            false => label,
        }
    }

    /// `FieldTooltipHelper`. The name of the enum is here too; C# has it below the field's.
    pub fn help(&self, column: usize) -> String {
        let field = self.field(column);
        let mut parts = Vec::new();
        if let Some(annotation) = self.annotation(column) {
            parts.push(annotation.description.trim().to_owned());
        }
        if let Some(options) = self.options(column) {
            parts.push(options.name(&self.settings.ParamEditor_Annotation_Language).to_owned());
        }
        if self.settings.ParamEditor_Field_List_Display_Field_Attributes {
            let text = |value: &Option<sb_params::Value>| value.as_ref().map(ToString::to_string).unwrap_or_default();
            let (minimum, maximum, increment) = (text(&field.minimum), text(&field.maximum), text(&field.increment));
            let key = "PARAM_FieldDecorator_FieldTooltip_Description";
            parts.push(self.words.format(key, &[&"", &minimum, &maximum, &increment]).trim().to_owned());
        }
        parts.retain(|part| !part.is_empty());
        parts.join("\n\n")
    }

    /// The columns with each name.
    fn by_name(&self) -> HashMap<&'a str, Vec<usize>> {
        let mut by_name: HashMap<_, Vec<_>> = HashMap::new();
        for column in 0..self.columns.len() {
            by_name.entry(self.field(column).internal_name.as_str()).or_default().push(column);
        }
        by_name
    }

    /// The names of the fields in the order they are shown in, with `-` for a line. Has those of other versions too.
    fn order(&self) -> Vec<&'a str> {
        let own = self.meta.and_then(|meta| meta.alternate_order.as_ref());
        let own = own.filter(|_| self.settings.ParamEditor_Field_List_Allow_Rearrangement);
        let mut order: Vec<_> = own.into_iter().flatten().map(String::as_str).collect();
        let mut known: HashSet<_> = order.iter().copied().collect();
        order.extend(
            self.def.fields.iter().map(|field| field.internal_name.as_str()).filter(|name| known.insert(*name)),
        );
        order
    }

    /// The columns of the pinned fields that are shown above the others.
    pub fn pinned(&self, pins: &[String], shown: &[bool]) -> Vec<usize> {
        let by_name = self.by_name();
        let columns = pins.iter().filter_map(|name| by_name.get(name.as_str())).flatten().copied();
        columns.filter(|column| shown[*column]).collect()
    }

    /// Fields with their lines, for these names.
    fn lined(&self, names: &[&str], shown: &[bool]) -> Vec<Entry> {
        let by_name = self.by_name();
        let mut items = Lines::default();
        for name in names {
            if *name == "-" {
                items.line();
            }
            for column in by_name.get(name).into_iter().flatten().copied().filter(|column| shown[*column]) {
                if self.meta(column).is_some_and(|meta| meta.has_separator) {
                    items.line();
                }
                items.push(column);
            }
        }
        items.items
    }

    /// Without groups.
    pub fn flat(&self, shown: &[bool]) -> Vec<Item> {
        self.lined(&self.order(), shown).into_iter().map(|item| item.into_item(0)).collect()
    }

    /// Everything below the pinned fields: `DisplayFields`. `shown` has the columns that pass the search and aren't hidden,
    /// `closed` the paths of the groups that the user closed.
    pub fn arrange(&self, game: ProjectType, shown: &[bool], closed: &[String], text: TextOf) -> Vec<Item> {
        let order = self.order();
        let columns = |names: &[&str]| self.lined(names, shown);

        let settings = self.settings;
        let layout = self.meta.and_then(|meta| self.assets.layouts.get(&meta.field_layout));
        let Some(layout) = layout.filter(|_| settings.ParamEditor_Field_List_Enable_Field_Layouts) else {
            return self.flat(shown);
        };

        let mode = settings.ParamEditor_Field_List_Field_Layout_Display_Type;
        let has_names = settings.ParamEditor_Field_List_Enable_Field_Layout_Category_Names;
        let has_chances = settings.ParamEditor_Field_List_Enable_Field_Layout_Chance_Hints;
        let mut items = Vec::new();
        let mut add = |key: &str, label: Option<&str>, chance: String, rows: Vec<Entry>| {
            let count = rows.iter().filter(|row| **row != Entry::Line).count();
            if count == 0 {
                return;
            }
            let path = format!("group:{key}");
            let closable = mode == FieldLayoutMode::Collapsible;
            if closable || label.is_some() || !chance.is_empty() {
                let (label, chance) = match label {
                    Some(label) => (label.to_owned(), chance),
                    // Without a name the chance is the heading. It can't be empty: that is a line
                    None if chance.is_empty() => ("\u{a0}".to_owned(), chance),
                    None => (chance, String::new()),
                };
                let is_closed = closable && closed.contains(&path);
                items.push(Item::Heading { path, label, chance, count: if closable { count } else { 0 } });
                if is_closed {
                    return;
                }
            }
            items.extend(rows.into_iter().map(|item| item.into_item(u8::from(closable))));
            if !closable && label.is_none() {
                items.push(Item::Line);
            }
        };

        let grouped: HashSet<_> = layout.groups.iter().flat_map(|group| &group.fields).map(String::as_str).collect();
        let unsorted = self.unsorted(&order, &grouped);
        let unsorted_name =
            Some(self.words.get("PARAM_FieldWindow_Header_Unsorted")).filter(|_| mode != FieldLayoutMode::Separator);
        let placement = settings.ParamEditor_Field_List_Unsorted_Field_Placement;
        if placement == FieldLayoutUnsortedPlacement::Top {
            add("-", unsorted_name, String::new(), columns(&unsorted));
        }
        for group in &layout.groups {
            let of_group: HashSet<_> = group.fields.iter().map(String::as_str).collect();
            let names: Vec<_> = order.iter().copied().filter(|name| of_group.contains(name)).collect();
            let label = Some(group.name(&settings.ParamEditor_Annotation_Language))
                .filter(|label| has_names && mode != FieldLayoutMode::Separator && !label.is_empty());
            let chance = group.chance_lot.as_ref().filter(|_| has_chances);
            let chance = chance.map(|lot| self.chance(game, lot, false, text)).unwrap_or_default();
            add(&group.key, label, chance, columns(&names));
        }
        if placement == FieldLayoutUnsortedPlacement::Bottom {
            add("-", unsorted_name, String::new(), columns(&unsorted));
        }
        while items.last() == Some(&Item::Line) {
            items.pop();
        }
        if let Some(lot) = layout.total_chance_lot.as_ref().filter(|_| has_chances) {
            let label = self.chance(game, lot, true, text);
            let total = Item::Heading { path: "total-chance".to_owned(), label, chance: String::new(), count: 0 };
            items.insert(0, total);
        }
        items
    }

    /// The names of the fields that are in no group. Padding is left out, whatever the setting.
    fn unsorted(&self, order: &[&'a str], grouped: &HashSet<&str>) -> Vec<&'a str> {
        let mut names = Vec::new();
        let mut was_unsorted = false;
        for name in order {
            if self.meta.and_then(|meta| meta.field(name)).is_some_and(|meta| meta.is_padding) {
                continue;
            }
            let is_line = *name == "-";
            if if is_line { was_unsorted } else { !grouped.contains(name) } {
                names.push(*name);
            }
            was_unsorted = !is_line && !grouped.contains(name);
        }
        names
    }

    /// How likely a lot is (`DisplayChance`), or all of them together (`DisplayTotalChance`).
    fn chance(&self, game: ProjectType, lot: &ChanceLot, is_total: bool, text: TextOf) -> String {
        let word = |key| self.words.get(key).to_owned();
        let by_name = self.by_name();
        let named = |name: &str| by_name.get(name).into_iter().flatten().copied();
        let is_ds2 = matches!(game, ProjectType::DS2 | ProjectType::DS2S);
        // 3 is a lot that isn't left to chance
        if is_ds2
            && self.def.param_type == "ITEM_LOT_PARAM2"
            && named("lotDropType").next().map(text).as_deref() == Some("3")
        {
            return word("PARAM_FieldWindow_LotChance_Always");
        }
        let number = |column: usize| text(column).parse::<f32>().ok();
        let of_total = (0..self.columns.len())
            .filter(|column| lot.chance_set.iter().any(|name| *name == self.field(*column).internal_name));
        let total: f32 = of_total.filter_map(number).sum();
        let current = if is_total { total } else { named(&lot.target_field).filter_map(number).last().unwrap_or(0.0) };
        if current == 0.0 {
            return word("PARAM_FieldWindow_LotChance_Never");
        }
        let percent = match is_total {
            true => total.min(100.0).to_string(),
            false => {
                let hundredths = f64::from(current / total * 100.0) * 100.0;
                (hundredths.round_ties_even() / 100.0).to_string()
            }
        };
        // Doubled for ImGui
        self.words.format("PARAM_FieldWindow_LotChance_Percent", &[&percent]).replace("%%", "%")
    }
}

/// The columns of a group, with lines between them: never two together, and none at the start or end.
#[derive(Default)]
struct Lines {
    items: Vec<Entry>,
    has_line: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Line,
    Column(usize),
}

impl Entry {
    fn into_item(self, depth: u8) -> Item {
        match self {
            Self::Line => Item::Line,
            Self::Column(column) => Item::Field { column, depth },
        }
    }
}

impl Lines {
    fn line(&mut self) {
        self.has_line = !self.items.is_empty();
    }

    fn push(&mut self, column: usize) {
        if std::mem::take(&mut self.has_line) {
            self.items.push(Entry::Line);
        }
        self.items.push(Entry::Column(column));
    }
}

/// `OffsetTextOfColumn`: `1a`, `1a [3]` for a bit, `1a [3-5]` for several.
fn offset(column: &Column) -> String {
    let (byte, bit) = (column.byte_offset(), column.bit_offset());
    match column.bit_size() {
        None => format!("{byte:x}"),
        Some(1) => format!("{byte:x} [{bit}]"),
        Some(bits) => format!("{byte:x} [{bit}-{}]", (bit + bits).saturating_sub(1)),
    }
}
