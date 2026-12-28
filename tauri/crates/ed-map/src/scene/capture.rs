//! A map view gives its picking button to at most one tool. The outgoing tool stops its
//! active gesture before the new one is installed. Hiding an older panel cannot cancel
//! the mode of a newer panel.

use sb_contract::{Part, Project};
use std::collections::HashMap;

struct Owner {
    name: &'static str,
    stop: fn(&mut Project, u32),
}

#[derive(Default)]
struct Owners(HashMap<u32, Owner>);
impl Part for Owners {}

pub fn take(project: &mut Project, view: u32, name: &'static str, stop: fn(&mut Project, u32)) {
    let owners = &mut project.parts.get_or_default::<Owners>().0;
    if let Some(old) = owners.insert(view, Owner { name, stop }) {
        if old.name != name {
            (old.stop)(project, view);
        }
    }
}

pub fn release(project: &mut Project, view: u32, name: &str) {
    let owners = &mut project.parts.get_or_default::<Owners>().0;
    if owners.get(&view).is_some_and(|v| v.name == name) {
        owners.remove(&view);
    }
}

pub fn current(project: &Project, view: u32) -> Option<&'static str> {
    Some(project.parts.get::<Owners>().ok()?.0.get(&view)?.name)
}

pub(super) fn close(project: &mut Project, view: u32) {
    let old = project.parts.get_mut::<Owners>().ok().and_then(|v| v.0.remove(&view));
    if let Some(owner) = old {
        (owner.stop)(project, view);
    }
}
