use super::ids::Call;
use super::{no_such_item, DlseEffect};
use crate::fx_model::{FxItemKind, ItemId};
use sb_fx::ffxdlse::{Param, Trigger};
use sb_io::{Error, Result};

/// An action or exit as it was.
#[derive(Debug, Clone)]
pub struct DlseSnapshot {
    id: ItemId,
    contents: Contents,
}

#[derive(Debug, Clone)]
enum Contents {
    /// The params, but None for a call, which has its own snapshot.
    Action(Vec<Option<Param>>),
    Exit(Trigger),
}

impl DlseEffect {
    pub(super) fn take_snapshot(&self, id: ItemId) -> Option<DlseSnapshot> {
        let contents = match self.place(id)?.kind {
            FxItemKind::Action => Contents::Action(self.find_action(id)?.view.list.params.iter().map(value).collect()),
            FxItemKind::Exit => Contents::Exit(self.find_exit(id)?.clone()),
            _ => return None,
        };
        Some(DlseSnapshot { id, contents })
    }

    pub(super) fn restore_snapshot(&mut self, snapshot: &DlseSnapshot) -> Result<()> {
        match &snapshot.contents {
            Contents::Action(params) => {
                let (list, _) = self.find_list_mut(snapshot.id).ok_or_else(no_such_item)?;
                if list.params.len() != params.len() || !list.params.iter().zip(params).all(|(a, b)| is_same_type(a, b))
                {
                    return Err(Error::invalid_operation(
                        "The action has other values than when the snapshot was taken",
                    ));
                }
                for (param, old) in list.params.iter_mut().zip(params) {
                    if let Some(old) = old {
                        param.clone_from(old);
                    }
                }
            }
            Contents::Exit(exit) => self.find_exit_mut(snapshot.id).ok_or_else(no_such_item)?.clone_from(exit),
        }
        Ok(())
    }
}

/// The param, if it isn't a call. The factor that a call can be wrapped in is never changed.
fn value(param: &Param) -> Option<Param> {
    Call::in_param(param).is_none().then(|| param.clone())
}

fn is_same_type(param: &Param, old: &Option<Param>) -> bool {
    match old {
        Some(old) => param.body.type_id() == old.body.type_id() && param.file_type == old.file_type,
        None => Call::in_param(param).is_some(),
    }
}
