//! What editing ESDs needs beyond their formats. Package `script-esd-dlse-edd`.
//!
//! Demon's Souls has ESDs of its own ([`EsdDlse`](crate::EsdDlse)). [`to_esd`] and [`from_esd`] are there so that an editor
//! can work on [`sb_scripts::Esd`] for every game. [`binder`] is about the ESDs in a binder, of any game.

pub mod binder;
mod convert;

pub use convert::{
    can_hold_subconditions, estimate_header_a, from_esd, problems, to_esd, CommandList, CommandPlace, DlseProblem,
    DlseProblemKind, DlseSource,
};
