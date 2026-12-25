//! Asks the Behavior Editor to add the clips that animations need, so that the game can play them
//! (`TimeActBehaviorRegistration.cs`). That editor has the behavior file, so it only gets the character and the full
//! animation IDs. They aren't read from the disk there, so unsaved changes count.

use sb_contract::{Project, Result};
use sb_project::project_model::{behavior_registration_refusal, ProjectModel};

use super::model::{Animation, TimeActEntry};
use super::sources::TimeActSource;
use super::Text;

/// Why the animations of a source can't be registered, for the user. `None` when they can.
pub fn why_not_register(project: &Project, source: &TimeActSource, text: &Text) -> Result<Option<String>> {
    let model = project.parts.get::<ProjectModel>()?;
    if !source.rules.is_character() {
        return Ok(Some(text("TAE_Register_Not_Character", &[])));
    }
    let refusal = behavior_registration_refusal(model, &source.name);
    Ok(refusal.map(|key| text(key, &[&source.name])))
}

/// The address that the Behavior Editor's dialog opens with: `behavior/register/c3000/3000,3001`. `None` without
/// animations.
pub fn registration<'a>(
    source: &TimeActSource,
    entry: &TimeActEntry,
    animations: impl IntoIterator<Item = &'a Animation>,
) -> Option<String> {
    let mut ids = indexmap::IndexSet::new();
    ids.extend(animations.into_iter().map(|animation| entry.full_id(source.rules, animation)));
    let ids: Vec<_> = ids.iter().map(i64::to_string).collect();
    (!ids.is_empty()).then(|| format!("behavior/register/{}/{}", source.name, ids.join(",")))
}
