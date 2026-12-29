use super::*;
use sb_settings::MapEditorSettings;
use sb_viewport::Ray;

impl State {
    fn selected(&self, pick: Pick) -> bool {
        self.current == Some(pick.id) && self.selected == Some(pick.index)
    }

    fn visible(&self, c: &MapEditorSettings, pick: Pick, e: &Entry) -> bool {
        if self.selected(pick) && (self.editing || c.MapEditor_Display_Forbidden_Regions) {
            return true;
        }
        c.MapEditor_Display_Forbidden_Regions
            && match e.r#type {
                EntryType::SAVE_LIMIT => c.MapEditor_Forbidden_Region_Show_Save_Limit,
                EntryType::MULTIPLAY_LIMIT => c.MapEditor_Forbidden_Region_Show_Multiplay_Limit,
                _ => false,
            }
    }

    pub(super) fn pick(&self, c: &MapEditorSettings, ray: &Ray) -> Option<Pick> {
        let mut nearest = f32::INFINITY;
        let mut picked = None;
        for map in &self.maps {
            let Some(doc) = &map.data else { continue };
            let Some(inverse) = map.root.invert() else { continue };
            let start = ray.origin.transform(&inverse);
            let direction = ray.direction.transform_normal(&inverse).normalize();
            for (index, e) in doc.entries.iter().enumerate() {
                let choice = Pick { id: map.id, index };
                if !self.visible(c, choice, e) {
                    continue;
                }
                if let Some(distance) = boxes::hit(e, start, direction) {
                    // A large box enclosing the camera must not hide the boxes inside it.
                    if distance > 0. && distance < nearest {
                        nearest = distance;
                        picked = Some(choice);
                    }
                }
            }
        }
        picked
    }

    pub(super) fn redraw(&self, p: &Project, view: u32) {
        if scene::stage(p, view).is_err() {
            return;
        }
        let config = p.shared.get::<Settings>();
        let c = &config.map_editor;
        let mut result = scene::Overlay::default();
        for map in &self.maps {
            let Some(data) = &map.data else { continue };
            for (index, e) in data.entries.iter().enumerate() {
                let choice = Pick { id: map.id, index };
                if !self.visible(c, choice, e) {
                    continue;
                }
                let selected = self.selected(choice);
                let hovered = self.hover == Some(choice);
                let color = if selected {
                    c.MapEditor_Forbidden_Region_Selected_Color
                } else if hovered {
                    c.MapEditor_Forbidden_Region_Hovered_Color
                } else if e.r#type == EntryType::SAVE_LIMIT {
                    c.MapEditor_Forbidden_Region_Save_Limit_Color
                } else {
                    c.MapEditor_Forbidden_Region_Multiplay_Limit_Color
                };
                let rgba = [color.x as u8, color.y as u8, color.z as u8, 255];
                let entry = if selected { self.preview.as_ref().unwrap_or(e) } else { e };
                let world = boxes::draw(entry) * map.root;
                let mut corners = [Vector3::ZERO; 8];
                for (i, corner) in corners.iter_mut().enumerate() {
                    let v = Vector3::new((i & 1) as f32 - 0.5, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32 - 0.5);
                    *corner = v.transform(&world);
                }
                let lines = if selected || hovered { &mut result.front_lines } else { &mut result.lines };
                for (i, &point) in corners.iter().enumerate() {
                    for mask in [1, 2, 4] {
                        if i & mask == 0 {
                            lines.push((point, corners[i | mask], rgba));
                        }
                    }
                }
            }
        }
        if let Err(error) = scene::set_overlay(p, view, TOOL, result) {
            tracing::warn!("Drawing forbidden regions failed: {error}");
        }
    }
}
