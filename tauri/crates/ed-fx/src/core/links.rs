//! Fields of other editors that hold the id of an effect, such as those of params.

use super::{FxBank, IndexState};
use sb_contract::Project;
use sb_core::reference_helpers::{Found, Link, Resolved, Resolver};

pub(super) struct EffectResolver;

impl Resolver for EffectResolver {
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved> {
        if *link != Link::Effect {
            return None;
        }
        let bank = project.parts.get::<FxBank>().ok()?;
        Some(match bank.index_state() {
            // Also before anyone started it, which only the editor's page does
            IndexState::Unread => Resolved::Reading,
            IndexState::Failed(_) => Resolved::Failed,
            IndexState::Done => Resolved::Found(bank.link(id).into_iter().collect()),
        })
    }
}

impl FxBank {
    fn link(&self, id: i64) -> Option<Found> {
        let entry = self.get(i32::try_from(id).ok()?)?;
        Some(Found { text: entry.stem().to_owned(), command: format!("fx/select/{id}"), ..Found::default() })
    }
}
