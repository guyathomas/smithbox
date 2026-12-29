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

#[cfg(test)]
mod tests {
    use super::*;
    use sb_contract::{ErrorCode, ProjectId};

    #[test]
    fn tool_state_is_private_to_each_view_and_does_not_survive_reuse() {
        let mut project = Project::new(ProjectId(1), Default::default());
        project.parts.insert(MapViews::default());
        let second = MapViews::open(&mut project).unwrap();
        *ViewData::get_or_default::<u32>(&mut project, 0).unwrap() = 5;
        *ViewData::get_or_default::<u32>(&mut project, second).unwrap() = 10;
        *ViewData::get_or_default::<bool>(&mut project, second).unwrap() = true;
        assert_eq!(ViewData::get::<u32>(&project, second).unwrap(), Some(&10));
        MapViews::close(&mut project, second).unwrap();
        assert_eq!(ViewData::get::<u32>(&project, second).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(MapViews::open(&mut project).unwrap(), second);
        assert_eq!(ViewData::get::<u32>(&project, second).unwrap(), None);
        assert_eq!(ViewData::get::<bool>(&project, second).unwrap(), None);
        assert_eq!(ViewData::get::<u32>(&project, 0).unwrap(), Some(&5));
    }
}
