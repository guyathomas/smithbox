use super::*;
use ed_param::assets::{FieldMeta, ParamAssets, ParamEnum, ParamRef};
use sb_params::{Column, DefType, Field, Value as Cell};
use sb_settings::Settings;

pub(super) struct Columns<'a> {
    pub doc: &'a ParamDoc,
    assets: &'a ParamAssets,
    language: String,
}

impl<'a> Columns<'a> {
    pub fn new(p: &'a Project, doc: &'a ParamDoc) -> ToolResult<Self> {
        Ok(Self {
            doc,
            assets: p.parts.get::<ParamAssets>()?,
            language: p.shared.get::<Settings>().param_editor.ParamEditor_Annotation_Language.clone(),
        })
    }
    pub fn field(&self, c: Column) -> ToolResult<&Field> {
        self.doc.param().field(&c).ok_or_else(|| ToolError::new("The param definition is missing."))
    }
    pub(super) fn meta(&self, c: Column) -> Option<&FieldMeta> {
        self.assets.meta(kind(self.doc))?.fields.get(c.field_index())
    }
    fn enumeration(&self, c: Column) -> Option<&ParamEnum> {
        self.assets.enums.get(self.meta(c)?.enum_name.as_ref()?)
    }
    pub fn required(&self, name: &str) -> ToolResult<Column> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ToolError::new("A field name is required."));
        }
        let param = self.doc.param();
        let found =
            |test: &dyn Fn(&Field) -> bool| param.columns().iter().copied().find(|c| param.field(c).is_some_and(test));
        let folded = name.to_lowercase();
        found(&|d| d.internal_name == name)
            .or_else(|| found(&|d| d.internal_name.to_lowercase() == folded))
            .or_else(|| {
                found(&|d| {
                    d.display_name.to_lowercase() == folded
                        || self
                            .assets
                            .annotation(kind(self.doc), &d.internal_name, &self.language)
                            .is_some_and(|a| a.name.to_lowercase() == folded)
                })
            })
            .ok_or_else(|| {
                ToolError::new(format!(
                    "{} has no field '{name}'. Use describe_param to see the fields.",
                    kind(self.doc)
                ))
            })
    }
    pub fn parse(&self, c: Column, text: &str) -> ToolResult<Cell> {
        let d = self.field(c)?;
        let invalid = || {
            ToolError::new(format!("'{text}' is not a valid {} value for {}.", d.display_type.name(), d.internal_name))
        };
        if matches!(d.display_type, DefType::FixStr | DefType::FixStrW) {
            return Ok(Cell::Text(text.into()));
        }
        let mut s = text.trim();
        if let Some(e) = self.enumeration(c) {
            let folded = s.to_lowercase();
            if let Some(o) = e.options.iter().find(|o| o.name(&self.language).to_lowercase() == folded) {
                s = &o.key;
            }
        }
        if self.meta(c).is_some_and(|m| m.is_bool) || d.bit_size == 1 {
            if s.eq_ignore_ascii_case("true") {
                s = "1"
            } else if s.eq_ignore_ascii_case("false") {
                s = "0"
            }
        }
        if c.is_byte_array() {
            let hex = s.replace(' ', "");
            if !hex.is_ascii() || hex.len() != d.array_length as usize * 2 {
                return Err(invalid());
            }
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| invalid()))
                .collect::<ToolResult<Vec<_>>>()?;
            return Ok(Cell::Bytes(bytes));
        }
        c.parse_value(s).map_err(|_| invalid())
    }

    fn describe(&self, filter: Option<&str>, include_values: bool) -> ToolResult<Value> {
        let ty = kind(self.doc);
        let filter = filter.map(str::to_lowercase);
        let mut fields = vec![];
        for &col in self.doc.param().columns() {
            let d = self.field(col)?;
            let a = self.assets.annotation(ty, &d.internal_name, &self.language);
            // The MCP contract exposes PARAMDEF labels. Editor translations
            // also work in lookups, and fill missing names and descriptions.
            let display = if d.display_name.trim().is_empty() {
                a.map_or(d.internal_name.as_str(), |a| a.name.as_str())
            } else {
                &d.display_name
            };
            if filter
                .as_ref()
                .is_some_and(|f| !d.internal_name.to_lowercase().contains(f) && !display.to_lowercase().contains(f))
            {
                continue;
            }
            let meta = self.meta(col);
            let description = d
                .description
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| a.map(|a| a.description.trim()).filter(|s| !s.is_empty()));
            let enumeration = self.enumeration(col);
            let enum_values = enumeration.filter(|_| include_values).map(|e| {
                e.options
                    .iter()
                    .map(|o| (o.key.clone(), Value::from(o.name(&self.language))))
                    .collect::<serde_json::Map<_, _>>()
            });
            let refs = meta.filter(|m| !m.refs.is_empty()).map(|m| m.refs.iter().map(reference).collect::<Vec<_>>());
            let texts =
                meta.filter(|m| !m.fmg_refs.is_empty()).map(|m| m.fmg_refs.iter().map(|r| &r.fmg).collect::<Vec<_>>());
            fields.push(json!({
                "name":d.internal_name,"displayName":(display!=d.internal_name).then_some(display),
                "type":d.display_type.name(),"bits":(d.bit_size>0).then_some(d.bit_size),
                "arrayLength":(d.array_length>1).then_some(d.array_length),"description":description,
                "default":d.default.as_ref().map(cell_text),"min":d.minimum.as_ref().map(cell_text),"max":d.maximum.as_ref().map(cell_text),
                "isBool":meta.filter(|m|m.is_bool).map(|_|true),"enum":enumeration.map(|e|e.name(&self.language)),
                "enumValues":enum_values,"paramRefs":refs,"textRefs":texts
            }));
        }
        Ok(
            json!({"param":ty,"paramName":self.doc.name,"rows":self.doc.param().rows().len(),"fieldCount":fields.len(),"fields":fields}),
        )
    }
}
fn reference(r: &ParamRef) -> String {
    let mut name = r.param.clone();
    if let Some(c) = &r.condition {
        name.push_str(&format!(" (when {} = {})", c.field, c.value));
    }
    if r.offset != 0 {
        name.push_str(&format!(" (ID offset {})", r.offset));
    }
    name
}

pub(super) fn describe_param(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p| {
        Columns::new(p, required(p, c)?)?.describe(c.trimmed("fieldFilter"), c.flag("includeEnumValues") == Some(true))
    })
}
pub(super) fn param_fields(c: &ToolCall) -> ToolResult<String> {
    c.read(|p| Columns::new(p, required(p, c)?)?.describe(None, true)).map(super::super::super::source::compact)
}
pub(super) fn get_row(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p| {
        let doc = required(p, c)?;
        let index = row(doc, c.integer("id"), c.integer("occurrence"))?;
        let cols = Columns::new(p, doc)?;
        let mut selected = vec![];
        for name in c.value("fields").as_array().into_iter().flatten() {
            selected.push(cols.required(name.as_str().unwrap_or_default())?);
        }
        let show = if selected.is_empty() { doc.param().columns() } else { &selected };
        let mut fields = vec![];
        for &col in show {
            let cell = ParamField::Column(col).value(doc.param(), index)?;
            if c.flag("includeDefaults") == Some(false) && is_default(&cell) {
                continue;
            }
            let value = cell_text(&cell);
            let label = cols.enumeration(col).and_then(|e| e.option(&value)).map(|o| o.name(&cols.language));
            fields.push(json!({"name":cols.field(col)?.internal_name,"value":value,"enumName":label}));
        }
        Ok(json!({"param":kind(doc),"id":doc.param().rows()[index].id,"name":name_of(doc,index),"fields":fields}))
    })
}
fn is_default(cell: &Cell) -> bool {
    match cell {
        Cell::Text(s) => s.is_empty(),
        Cell::Bytes(b) => b.iter().all(|&v| v == 0),
        v => v.to_f64().is_ok_and(|f| f == 0.0),
    }
}
