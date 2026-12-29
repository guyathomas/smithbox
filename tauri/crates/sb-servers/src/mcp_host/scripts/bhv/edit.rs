use super::*;
use std::collections::HashSet;

const NOTE: &str = "Undo with undo('behaviors'); save with save('behaviors').";

fn parse(name: &str, text: &str) -> ToolResult<f64> {
    let s = text.trim();
    let n = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok().map(|i| i.cast_signed() as f64)
    } else {
        s.parse::<f64>().ok()
    };
    n.filter(|v| (*v as f32).is_finite())
        .ok_or_else(|| ToolError::new(format!("{name}: '{text}' is not a finite number.")))
}

fn field(b: &Bhv, part: &Location, record: Record, given: &str, words: &Localization) -> ToolResult<BhvField> {
    if let Some(raw) = given.strip_prefix('@') {
        let invalid = || {
            ToolError::new(format!("'{given}' is not raw data: write '@<offset>:<u8|s16|s32|f32>', e.g. '@0x1C:s32'."))
        };
        let (offset, ty) = raw.split_once(':').ok_or_else(invalid)?;
        let offset = offset.trim();
        let offset = if let Some(hex) = offset.strip_prefix("0x").or_else(|| offset.strip_prefix("0X")) {
            usize::from_str_radix(hex, 16)
        } else {
            offset.parse::<usize>()
        }
        .map_err(|_| invalid())?;
        let r#type = match ty.trim().to_ascii_lowercase().as_str() {
            "u8" => BhvFieldType::U8,
            "s16" => BhvFieldType::S16,
            "s32" => BhvFieldType::S32,
            "f32" => BhvFieldType::F32,
            _ => return Err(invalid()),
        };
        return Ok(BhvField { offset, r#type, label_key: "", r#enum: None, refers: None });
    }
    backend::fields(b, record, part.place)
        .iter()
        .find(|f| {
            paths::name(f).eq_ignore_ascii_case(given)
                || f.label_key.eq_ignore_ascii_case(given)
                || words.get(f.label_key).eq_ignore_ascii_case(given)
        })
        .copied()
        .ok_or_else(|| {
            ToolError::new(format!("{} has no '{given}'. See get_bhv_part for available values.", part.path))
        })
}

fn set_values(c: &ToolCall, p: &Project, b: &Bhv, part: &Location) -> ToolResult<(Vec<String>, Vec<BhvChange>)> {
    let values =
        c.value("values").as_object().filter(|m| !m.is_empty()).ok_or_else(|| ToolError::new("No values given."))?;
    let words = p.shared.get::<Localization>();
    let mut records = HashSet::new();
    let mut data = HashSet::new();
    let mut names = Vec::new();
    let mut edits = Vec::new();
    let object = part.object;
    for (key, text) in values {
        let given = key.trim();
        let n = parse(given, text.as_str().unwrap_or_default())?;
        let repeated = || ToolError::new(format!("'{given}' overlaps another value in this request."));
        let edit = if let Some(&(name, value)) = part.values().iter().find(|(s, _)| s.eq_ignore_ascii_case(given)) {
            if !records.insert(value) {
                return Err(repeated());
            }
            let (min, max) = value.range(b);
            if !(f64::from(min)..=f64::from(max)).contains(&n) {
                return Err(ToolError::new(format!("{name} must be {min} to {max}.")));
            }
            names.push(name.to_owned());
            BhvEdit::Value { object, value, to: n as i32 }
        } else {
            let record = part.record.ok_or_else(|| ToolError::new(format!("{} has no '{given}'.", part.path)))?;
            let f = field(b, part, record, given, &words)?;
            let len = backend::data(b, record, part.place).map_or(0, Vec::len);
            if f.offset.checked_add(f.size()).is_none_or(|end| end > len) {
                return Err(ToolError::new(format!(
                    "{given} (offset {}) is past the end of the data ({len} bytes).",
                    f.offset
                )));
            }
            if let Some((min, max)) = f.range(b) {
                if !(f64::from(min)..=f64::from(max)).contains(&n) {
                    return Err(ToolError::new(format!("{given} must be {min} to {max}.")));
                }
            }
            if (f.offset..f.offset + f.size()).any(|i| !data.insert(i)) {
                return Err(repeated());
            }
            names.push(if f.label_key.is_empty() { given } else { paths::name(&f) }.to_owned());
            BhvEdit::Bytes { object, record, offset: f.offset, bytes: f.encode(n) }
        };
        if let Some(action) = BhvChange::new(p, edit).map_err(|e| ToolError::new(e.message))? {
            edits.push(action.without_selecting());
        }
    }
    Ok((names, edits))
}

pub(super) fn set_bhv_values(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let (binder, file) = find(p, c)?;
        let part = Location::new(file, c.text("path"))?;
        let (names, edits) = set_values(c, p, file.bhv(), &part)?;
        let reply = json!({"binder":binder.name,"file":file.name(),"path":part.path,"set":names,"note":NOTE});
        // Like the editor, each changed value is its own undo step.
        // Every action has been checked first, within this same turn.
        for action in edits {
            p.execute(backend::HISTORY, Box::new(action)).map_err(refused)?;
        }
        Ok(reply)
    })
}

fn added(c: &ToolCall, file: &BhvFile) -> ToolResult<(BhvEdit, String)> {
    let b = file.bhv();
    let index = |key: &str, len: usize| {
        c.given_integer(key)
            .map(|n| n as usize)
            .filter(|&n| n < len)
            .ok_or_else(|| ToolError::new(format!("'{key}' must be an existing index. There are {len}.")))
    };
    let object = |place| file.object(place).ok_or_else(|| ToolError::new("No such record."));
    let source = |count| c.given_integer("copyOf").map(|_| index("copyOf", count)).transpose();
    let duplicate = |place| Ok::<_, ToolError>(BhvEdit::Duplicate { object: object(place)? });
    match c.text("kind").trim().to_ascii_lowercase().as_str() {
        "state" => {
            let op = if let Some(state) = source(b.states.len())? {
                duplicate(Place::State { state })?
            } else {
                BhvEdit::AddState { file: file.id }
            };
            Ok((op, format!("state/{}", b.states.len())))
        }
        "animation" => {
            let op = if let Some(animation) = source(b.animations.len())? {
                duplicate(Place::Animation { animation })?
            } else {
                BhvEdit::AddAnimation { file: file.id }
            };
            Ok((op, format!("animation/{}", b.animations.len())))
        }
        "transition" => {
            let state = index("state", b.states.len())?;
            let count = b.states[state].transitions.len();
            let copy = source(count)?;
            let target = if c.given_integer("target").is_some() {
                Some(object(Place::State { state: index("target", b.states.len())? })?)
            } else {
                None
            };
            let op = if let Some(transition) = copy {
                duplicate(Place::Transition { state, transition })?
            } else {
                BhvEdit::AddTransition { state: object(Place::State { state })?, target }
            };
            Ok((op, format!("state/{state}/transition/{}", copy.map_or(count, |n| n + 1))))
        }
        "condition" => {
            let state = index("state", b.states.len())?;
            let transition = index("transition", b.states[state].transitions.len())?;
            let count = b.states[state].transitions[transition].conditions.len();
            let copy = source(count)?;
            let op = if let Some(condition) = copy {
                duplicate(Place::Condition { state, transition, condition })?
            } else {
                BhvEdit::AddCondition { transition: object(Place::Transition { state, transition })? }
            };
            Ok((op, format!("state/{state}/transition/{transition}/condition/{}", copy.map_or(count, |n| n + 1))))
        }
        _ => Err(ToolError::new("kind must be state, animation, transition or condition.")),
    }
}

fn apply(p: &mut Project, edit: BhvEdit, reply: Value) -> ToolResult<Value> {
    let action = BhvChange::new(p, edit)
        .map_err(|e| ToolError::new(e.message))?
        .ok_or_else(|| ToolError::new("The edit could not be made."))?;
    p.execute(backend::HISTORY, Box::new(action.without_selecting())).map_err(refused)?;
    Ok(reply)
}

pub(super) fn add_bhv_entry(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let (binder, file) = find(p, c)?;
        let (op, path) = added(c, file)?;
        let reply = json!({"binder":binder.name,"file":file.name(),"added":path,"note":NOTE});
        apply(p, op, reply)
    })
}

pub(super) fn delete_bhv_entry(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let (binder, file) = find(p, c)?;
        let part = Location::new(file, c.text("path"))?;
        let effect = match part.place {
            Place::State { state } => {
                let (n, slots) = backend::count_state_refs(file.bhv(), state);
                json!({"droppedTransitions":n,"clearedPreambleSlots":slots})
            }
            Place::Animation { animation } => {
                json!({"statesReferencingIt":backend::count_animation_refs(file.bhv(),animation)})
            }
            Place::Condition { .. } | Place::Transition { .. } => Value::Null,
            _ => return Err(ToolError::new("Only a state, animation, transition or condition can be deleted.")),
        };
        let reply = json!({"binder":binder.name,"file":file.name(),"deleted":part.path,"effect":effect,"note":"Undo with undo('behaviors')."});
        apply(p, BhvEdit::Delete { object: part.object }, reply)
    })
}
