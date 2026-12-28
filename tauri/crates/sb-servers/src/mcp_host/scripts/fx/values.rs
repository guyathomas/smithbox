use super::*;
use sb_params::{format_f32, format_f64};

fn joined<T>(values: &[T], display: impl Fn(&T) -> String) -> String {
    values.iter().map(display).collect::<Vec<_>>().join(", ")
}

fn numbers(kind: FxValueKind, values: &[f64]) -> String {
    if let (FxValueKind::Bool, [v]) = (kind, values) {
        (*v != 0.).to_string()
    } else {
        joined(values, |v| format_f64(*v))
    }
}

fn formatted(v: &FxValue) -> Option<String> {
    match &v.content {
        FxContent::Numbers(values) => Some(numbers(v.kind, values)),
        FxContent::List(list) => Some(joined(list.as_deref().unwrap_or_default(), i32::to_string)),
        FxContent::Curve(value) => {
            let c = &value.curve;
            if let Some(values) = &c.constant {
                return Some(format!("constant {}", joined(values, |v| format_f32(*v))));
            }
            let keys = c.component_keyframes.as_ref().map_or(c.keyframes.len(), |keys| keys.iter().map(Vec::len).sum());
            Some(format!(
                "{:?} curve, {keys} key(s), {} s{}",
                c.function,
                format_f32(c.duration),
                if c.r#loop { ", looping" } else { "" }
            ))
        }
        FxContent::Unreadable(error) => Some(format!("(unreadable: {error})")),
        _ if v.kind == FxValueKind::Curve => Some("(curve)".into()),
        _ => None,
    }
}

pub(super) fn describe(v: &FxValue) -> Value {
    let choice = match &v.content {
        FxContent::Numbers(values) if values.len() == 1 => {
            v.enum_members.iter().find(|e| e.value == values[0] as i32).map(|e| &e.name)
        }
        _ => None,
    };
    let choices = (1..=24)
        .contains(&v.enum_members.len())
        .then(|| v.enum_members.iter().map(|e| format!("{} {}", e.value, e.name)).collect::<Vec<_>>());
    let nonempty = |s: &&String| !s.is_empty();
    json!({"name":v.name,"kind":v.kind,"value":formatted(v),"choice":choice,"choices":choices,
        "colour":v.is_color.then_some(true),"stored":(!v.is_stored).then_some(false),"unknown":v.is_unknown.then_some(true),
        "resource":v.resource.as_ref().filter(nonempty),"argument":v.argument.as_ref().filter(nonempty),"description":v.description.as_ref().filter(nonempty)})
}

fn parse(v: &FxValue, text: &str) -> ToolResult<f64> {
    if v.kind == FxValueKind::Bool {
        if text.eq_ignore_ascii_case("true") {
            return Ok(1.);
        }
        if text.eq_ignore_ascii_case("false") {
            return Ok(0.);
        }
    }
    let value = text
        .parse::<f64>()
        .ok()
        .or_else(|| v.enum_members.iter().find(|e| e.name.eq_ignore_ascii_case(text)).map(|e| f64::from(e.value)))
        .filter(|n| (*n as f32).is_finite())
        .ok_or_else(|| ToolError::new(format!("'{text}' is not a value for {}.", v.name)))?;
    if v.kind == FxValueKind::Int && !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) {
        return Err(ToolError::new(format!("{} takes a signed 32-bit number.", v.name)));
    }
    if v.kind == FxValueKind::Int && value.fract() != 0. {
        return Err(ToolError::new(format!("{} takes whole numbers.", v.name)));
    }
    Ok(value)
}

enum Change {
    Numbers(Vec<f64>),
    List(Vec<i32>),
}

impl Change {
    fn make(v: &FxValue, text: &str) -> ToolResult<Option<Self>> {
        let parts = text.split([',', ' ', ';']).filter(|s| !s.is_empty());
        match v.kind {
            FxValueKind::IntList => {
                let items = parts
                    .map(|s| {
                        s.parse().map_err(|_| ToolError::new(format!("'{s}' in {} is not a whole number.", v.name)))
                    })
                    .collect::<ToolResult<Vec<_>>>()?;
                if let FxContent::List(old) = &v.content {
                    if old.as_deref().unwrap_or_default() == items {
                        return Ok(None);
                    }
                }
                Ok(Some(Self::List(items)))
            }
            FxValueKind::Bool | FxValueKind::Int | FxValueKind::Float | FxValueKind::Vector => {
                let n = v.components.max(1);
                if parts.clone().count() != n {
                    return Err(ToolError::new(format!("{} takes {n} number(s); got '{text}'.", v.name)));
                }
                let values = parts.map(|s| parse(v, s)).collect::<ToolResult<Vec<_>>>()?;
                if matches!(&v.content,FxContent::Numbers(old) if *old==values) {
                    return Ok(None);
                }
                Ok(Some(Self::Numbers(values)))
            }
            _ => Err(ToolError::new(format!(
                "{} is a {:?} value, which this tool can't set. Use the FX Editor.",
                v.name, v.kind
            ))),
        }
    }

    fn text(&self, v: &FxValue) -> String {
        match self {
            Self::Numbers(values) => numbers(v.kind, values),
            Self::List(items) => joined(items, i32::to_string),
        }
    }
}

pub(super) fn set_effect_values(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let values = c
        .value("values")
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or_else(|| ToolError::new("Nothing to change: pass values."))?;
    let target = Target::open(c)?;
    let address = c.text("action").trim();
    change_at(c, target.project, |p| {
        let (_, effect) = target.get(p)?;
        let action = tree::action(effect, address)?.id;
        let all = effect.values(action).ok_or_else(|| ToolError::new("This action has no values."))?;
        let mut changes = Vec::new();
        let mut updates = Vec::new();
        let mut seen = HashSet::new();
        for (name, value) in values {
            let (index, v) =
                all.iter().enumerate().find(|(_, v)| v.name.eq_ignore_ascii_case(name.trim())).ok_or_else(|| {
                    let options = all.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(", ");
                    ToolError::new(format!("Action {address} has no value '{name}'. It has: {options}."))
                })?;
            if !seen.insert(index) {
                return Err(ToolError::new(format!("More than one value was given for '{}'.", v.name)));
            }
            if let Some(change) = Change::make(v, value.as_str().unwrap_or_default())? {
                changes.push(json!({"value":v.name,"from":formatted(v),"to":change.text(v)}));
                updates.push((index, change));
            }
        }
        if updates.is_empty() {
            return Ok(json!({"changed":false,"message":"The action already has these values."}));
        }
        // FxChange snapshots the complete action and restores it if one
        // of the format-specific setters rejects its new value.
        let edit = FxChange::values(target.doc, action, move |effect| {
            for (index, change) in updates {
                match change {
                    Change::Numbers(values) => effect.set_numbers(action, index, &values)?,
                    Change::List(values) => effect.set_list(action, index, &values)?,
                }
            }
            Ok(())
        });
        FxStep::new("Edit effect values", vec![edit]).run(p, view(p)?).map_err(refused)?;
        Ok(json!({"id":target.id,"action":address,"changed":changes.len(),"changes":changes}))
    })
}
