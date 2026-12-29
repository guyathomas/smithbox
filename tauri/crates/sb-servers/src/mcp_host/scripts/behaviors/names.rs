use super::*;
use ops::{Event, VariableType};

impl Graph<'_> {
    /// A bare number is an index. A trailing #n selects the nth occurrence
    /// of a name in files with duplicate entries.
    pub(super) fn index(&self, text: &str, role: IndexRole) -> ToolResult<i32> {
        let what = if role == IndexRole::Event { "event" } else { "variable" };
        let name = text.trim();
        if name.is_empty() {
            return Err(ToolError::new(format!("An {what} is required.")));
        }
        let b = self.behavior();
        let list = b.names(role).ok_or_else(|| ToolError::new(format!("This graph has no {what} table.")))?;
        if let Ok(index) = name.parse::<i32>() {
            return list
                .get(index)
                .map(|_| index)
                .ok_or_else(|| ToolError::new(format!("There is no {what} {index} (the table has {}).", list.len())));
        }
        let (key, occurrence) = name
            .rsplit_once('#')
            .filter(|(s, _)| !s.is_empty())
            .and_then(|(s, n)| Some((s, n.parse::<usize>().ok()?)))
            .unwrap_or((name, 0));
        list.index_of(key, occurrence).filter(|i| list.occurrence_of(*i) == occurrence).ok_or_else(|| {
            ToolError::new(format!("There is no {what} named '{name}'. Use get_behavior_names to see them."))
        })
    }

    pub(super) fn event<'a>(&self, c: &'a ToolCall, wildcard: bool) -> ToolResult<Event<'a>> {
        match (c.trimmed("event"), c.trimmed("newEvent")) {
            (Some(name), None) => Ok(Event::Known(self.index(name, IndexRole::Event)?)),
            (None, Some(name)) => Ok(Event::New(name)),
            _ => Err(ToolError::new(if wildcard {
                "Give either newEvent (to create one) or event (an existing one), or set addWildcard to false."
            } else {
                "Give either event (an existing one) or newEvent (to create one)."
            })),
        }
    }

    pub(super) fn event_name<'a>(&'a self, event: Event<'a>) -> Option<&'a str> {
        match event {
            Event::New(name) => Some(name),
            Event::Known(i) => self.behavior().event_name(i),
        }
    }
}

pub(super) fn add_behavior_event(c: &ToolCall) -> ToolResult<Value> {
    let name = c.text("name").trim();
    edit(
        c,
        "Add behavior event",
        false,
        |_, _, op| op.run(|o| o.add_event(name)).map_err(refused),
        |_, index| json!({"event":name,"index":index}),
    )
}

pub(super) fn add_behavior_variable(c: &ToolCall) -> ToolResult<Value> {
    let name = c.text("name").trim();
    let initial = c.number("initialValue").unwrap_or(0.);
    let input = c.text("type").trim();
    let kind=match input.to_ascii_lowercase().as_str(){
       "int"=>VariableType::Int32,"float"=>VariableType::Real,
       _=>VariableType::ALL.into_iter().find(|kind|{
           let key=kind.to_string();
           key.eq_ignore_ascii_case(input)||key.trim_start_matches("VARIABLE_TYPE_").eq_ignore_ascii_case(input)
       }).ok_or_else(||ToolError::new("type must be one of: bool, int8, int16, int32, int, real, float, pointer, vector3, vector4, quaternion."))?
    };
    if kind == VariableType::Real && !(initial as f32).is_finite() {
        return Err(ToolError::new("The initial value is outside the range of a real variable."));
    }
    edit(
        c,
        "Add behavior variable",
        false,
        |_, _, op| op.run(|o| o.add_variable(name, kind, initial)).map_err(refused),
        |_, index| json!({"variable":name,"type":kind.to_string(),"index":index}),
    )
}

pub(super) fn delete_behavior_name(c: &ToolCall) -> ToolResult<Value> {
    let (what, role) = match c.text("table").trim().to_ascii_lowercase().as_str() {
        "event" | "events" => ("event", IndexRole::Event),
        "variable" | "variables" => ("variable", IndexRole::Variable),
        _ => return Err(ToolError::new("table must be 'event' or 'variable'.")),
    };
    let name = c.text("name").trim();
    edit(
        c,
        "Delete behavior name",
        false,
        |_, g, op| {
            let index = g.index(name, role)?;
            op.run(|o| if role == IndexRole::Event { o.delete_events(&[index]) } else { o.delete_variable(index) })
                .map_err(refused)?;
            Ok(index)
        },
        |_, index| json!({"deleted":format!("{what} {name}"),"index":index}),
    )
}
