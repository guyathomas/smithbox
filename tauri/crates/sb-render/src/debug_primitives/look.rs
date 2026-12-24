use std::sync::Arc;

use sb_io::Matrix4x4;
use sb_settings::RenderFilter;
use sb_viewport::DrawGroups;

use crate::basic_shaders::DebugMaterial;
use crate::scene_core::{DrawOrder, SelectableId};

/// Where a marker is and how it is drawn
#[derive(Debug, Clone)]
pub struct PrimitiveLook {
    /// Of the object that the marker is for
    pub world: Matrix4x4,
    /// Sizes and turns the marker within `world`, such as the cone of a light to its range, without changing the light
    pub shape: Matrix4x4,
    /// Its colour, with the opacity last, and for a grid what the grid is like
    pub material: DebugMaterial,
    /// Its colour while it is selected
    pub highlight: [u8; 4],
    pub visible: bool,
    pub filter: RenderFilter,
    pub groups: Option<Arc<DrawGroups>>,
    /// What a click on it selects
    pub selects: Option<SelectableId>,
    /// If not, a click reaches what is behind it. A grid never can be.
    pub can_be_clicked: bool,
    pub selected: bool,
    /// Of a map that is out of focus: a faint grey. What is selected looks selected.
    pub out_of_focus: bool,
    /// One that is `Transparent` or `BeforeTransparent` doesn't hide what is behind it. `BeforeTransparent` is for something as large
    /// as a grid, whose distance says nothing. One that is `OnTop` is drawn last, but still hidden by what is before it.
    pub order: DrawOrder,
    /// Draws only what is hidden behind other things. With another copy as usual, it shows through them, fainter.
    pub only_hidden: bool,
}

const FOCUS_COLOR: [u8; 4] = [128, 128, 128, 90];

impl PrimitiveLook {
    pub fn new(color: [u8; 4]) -> Self {
        Self { material: DebugMaterial::new(color), highlight: color, ..Self::default() }
    }

    pub(super) fn color(&self) -> [u8; 4] {
        if self.selected {
            self.highlight
        } else if self.out_of_focus {
            FOCUS_COLOR
        } else {
            self.material.color
        }
    }
}

impl Default for PrimitiveLook {
    fn default() -> Self {
        const GRAY: [u8; 4] = [128, 128, 128, 255];
        Self {
            world: Matrix4x4::IDENTITY,
            shape: Matrix4x4::IDENTITY,
            material: DebugMaterial::new(GRAY),
            highlight: GRAY,
            visible: true,
            filter: RenderFilter::All,
            groups: None,
            selects: None,
            can_be_clicked: true,
            selected: false,
            out_of_focus: false,
            order: DrawOrder::Opaque,
            only_hidden: false,
        }
    }
}
