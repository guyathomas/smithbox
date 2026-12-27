use std::any::{Any, TypeId};
use std::collections::HashMap;

use sb_contract::{Part, Project, Result};

use super::MapViews;

/// What the tools of other crates keep for each view, one value of a type. It goes when the view is closed: the next one
/// can get its number.
#[derive(Default)]
pub struct ViewData(HashMap<(u32, TypeId), Box<dyn Any + Send + Sync>>);

impl Part for ViewData {}

impl ViewData {
    /// `NotFound` when the view is closed.
    pub fn get<T: Any + Send + Sync>(project: &Project, view: u32) -> Result<Option<&T>> {
        project.parts.get::<MapViews>()?.get(view)?;
        let Ok(Self(all)) = project.parts.get::<Self>() else { return Ok(None) };
        Ok(all.get(&(view, TypeId::of::<T>())).and_then(|data| data.downcast_ref()))
    }

    /// `NotFound` when the view is closed.
    pub fn get_or_default<T: Any + Send + Sync + Default>(project: &mut Project, view: u32) -> Result<&mut T> {
        project.parts.get::<MapViews>()?.get(view)?;
        let Self(all) = project.parts.get_or_default::<Self>();
        let data = all.entry((view, TypeId::of::<T>())).or_insert_with(|| Box::new(T::default()));
        Ok(data.downcast_mut().expect("the key is the type of the data"))
    }

    pub(super) fn forget(project: &mut Project, view: u32) {
        project.parts.get_or_default::<Self>().0.retain(|(of, _), _| *of != view);
    }
}
