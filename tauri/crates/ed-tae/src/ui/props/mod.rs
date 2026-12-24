//! The properties of what a view has selected, for the grid of `core-props` (`TimeActPropertiesWindow.cs`).
//!
//! There are three sources: [`TIME_ACT`], [`ANIMATION`] and [`EVENT`]. The first two have one object; the last has the events
//! that are edited together, which are all of one type, and shows the values of the first. The view of a target has the
//! filter, and gets what an undo shows.
//!
//! The row `Vanilla` has the widget `tae/vanilla`, which the page draws: [`VanillaMark`].

mod animation;
mod behavior;
mod event;
mod grid;
mod info;
mod parameters;
mod raw;
mod time_act;

use std::sync::Arc;

use sb_contract::{AppError, Project, PropertyEdit, Registry, Result, Target};

use crate::tae_edit::{PropertyFilter, TimeActViews};

pub use grid::VanillaMark;
pub use info::{PropertyLinks, TimeActProperties};

pub const TIME_ACT: &str = "tae/time-act";
pub const ANIMATION: &str = "tae/animation";
pub const EVENT: &str = "tae/event";

pub(super) fn register(r: &mut Registry) {
    r.provider(TIME_ACT, Arc::new(time_act::TimeActProvider));
    r.provider(ANIMATION, Arc::new(animation::AnimationProvider));
    r.provider(EVENT, Arc::new(event::EventProvider));
    r.query("tae/properties", info::properties);
    r.query("tae/properties/imported-by", info::imported_by);
    r.query("tae/properties/identical-events", info::identical);
    r.edit("tae/properties/filter", |project, args: info::FilterProperties| {
        let filter = PropertyFilter { text: args.text, exact: args.exact };
        TimeActViews::filter_properties(project, args.view, filter)
    });
}

/// The one object of a target.
fn only(target: &Target) -> Result<u32> {
    match target.objects[..] {
        [object] => Ok(object),
        _ => Err(AppError::invalid("One is shown at a time")),
    }
}

/// The view whose history an edit goes to.
fn view_of(project: &Project, target: &Target) -> Result<u32> {
    match target.view {
        Some(view) => Ok(view),
        None => Ok(project.parts.get::<TimeActViews>()?.active()),
    }
}

/// These fields are only typed.
fn typed(edit: &PropertyEdit) -> Result<(&str, &str)> {
    match edit {
        PropertyEdit::Set { path, text } => match &text[..] {
            [Some(text)] => Ok((path, text)),
            _ => Err(AppError::invalid("The value has one part")),
        },
        _ => Err(AppError::unsupported("This can only be set")),
    }
}
