//! Which objects the display groups show. C# has one class `DrawGroup` for all of it; here the object's side and the
//! scene's side are types of their own. A map is a number that the project gave it.

use std::collections::BTreeMap;

/// The groups of one object. C#: `DrawGroup` as `DrawGroups` of a renderable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawGroups {
    /// `RenderGroups`. An object without them is always drawn (`AlwaysVisible`).
    pub groups: Option<Vec<u32>>,
    /// The map it belongs to, for [`DisplayGroups::overrides`]. C#: `Scope`.
    pub map: Option<u32>,
    /// Groups that are all 0 mean that it is never drawn, not always. C#: `ZeroGroupsHidden`.
    pub zero_groups_hidden: bool,
    /// Goes by [`DisplayMask::character_groups`]. C#: `IsCharacter`.
    pub is_character: bool,
}

/// The groups a map shows. C#: `DrawGroup` as a value of `ScopeOverrides`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplayMask {
    /// `RenderGroups`
    pub groups: Vec<u32>,
    /// Other groups for characters: DS1R draws those by the draw mask, and the rest by the wider back mask.
    /// C#: `CharacterGroups`.
    pub character_groups: Option<Vec<u32>>,
    /// When its draw mask is empty, nothing of the map is drawn, also not what has no groups. C#: `HidesAllWhenEmpty`.
    pub hides_all_when_empty: bool,
}

impl DisplayMask {
    /// C#: `IsSwitchedOff`
    pub fn is_switched_off(&self) -> bool {
        self.hides_all_when_empty && self.mask_for(true).iter().all(|word| *word == 0)
    }

    /// The groups that count for a character, or for anything else. C#: `MaskFor`.
    pub fn mask_for(&self, is_character: bool) -> &[u32] {
        match &self.character_groups {
            Some(mask) if is_character => mask,
            _ => &self.groups,
        }
    }

    fn shows(&self, groups: &[u32], object: &DrawGroups) -> bool {
        if self.is_switched_off() {
            return false;
        }
        // Only the words that both have count, also for whether the object's are all 0
        let mut words = groups.iter().zip(self.mask_for(object.is_character));
        words.clone().any(|(group, mask)| group & mask != 0)
            || (!object.zero_groups_hidden && words.all(|(group, _)| *group == 0))
    }
}

/// The groups a scene shows. C#: `DrawGroup` as `RenderScene.DisplayGroup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplayGroups {
    /// `None` shows everything (`AlwaysVisible`).
    pub mask: Option<DisplayMask>,
    /// Maps that show other groups than the rest. C#: `ScopeOverrides`.
    pub overrides: BTreeMap<u32, DisplayMask>,
}

impl DisplayGroups {
    /// C#: `IsInDisplayGroup`
    pub fn shows(&self, object: &DrawGroups) -> bool {
        let Some(groups) = &object.groups else {
            return true;
        };
        match object.map.and_then(|map| self.overrides.get(&map)).or(self.mask.as_ref()) {
            Some(mask) => mask.shows(groups, object),
            None => true,
        }
    }
}
