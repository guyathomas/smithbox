use super::*;
use crate::edge::Target;
use ed_preview::edges::{self, EdgeMarker, Kind, Style};
use sb_contract::{AppError, Result};
use sb_mapfiles::edge::EdgeType;
use sb_render::{debug_primitives::PrimitiveProxy, scene_core::RenderSet};
use sb_settings::RenderFilter;

#[derive(Default)]
struct MarkerSet {
    proxies: Vec<(PrimitiveProxy, Matrix4x4)>,
    world: Option<Matrix4x4>,
}

impl MarkerSet {
    fn turn(&mut self, world: Matrix4x4) {
        if self.world != Some(world) {
            self.world = Some(world);
            for (proxy, local) in &self.proxies {
                proxy.change(|look| look.world = *local * world)
            }
        }
    }
    fn push(
        &mut self,
        scene: &Scene,
        settings: &Settings,
        style: Style,
        marker: EdgeMarker,
        hover: bool,
    ) -> Result<()> {
        let (pieces, local) = style.pieces(marker, hover);
        let stage = &scene.stage;
        for piece in pieces {
            let proxy = scene
                .markers
                .add(
                    |set| match set {
                        RenderSet::Scene => &stage.scene,
                        RenderSet::Overlay => &stage.overlay,
                    },
                    piece,
                    &settings.viewport,
                    &settings.graphics,
                    |look| {
                        look.filter = RenderFilter::EdgePoint;
                        look.can_be_clicked = false;
                        look.world = local;
                    },
                )
                .map_err(|e| AppError::internal(e.to_string()))?;
            self.proxies.push((proxy, local));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Drawing {
    base: MarkerSet,
    overlay: MarkerSet,
    style: Option<Style>,
    file: Option<Arc<Edge>>,
    selection: Option<usize>,
    preview: Option<Vector3>,
    overlay_key: Vec<EdgeMarker>,
}

#[derive(Default)]
pub(super) struct Marks<'a> {
    pub hover: Option<usize>,
    pub point: Option<&'a Handle>,
    pub target: Option<Target>,
    pub preview: Option<Vector3>,
}

impl Drawing {
    pub(super) fn show(
        &mut self,
        scene: &Scene,
        settings: &Settings,
        c: &Context,
        handles: &[Handle],
        marks: Marks<'_>,
    ) -> Result<()> {
        let style = Style::from(&settings.viewport);
        let file = c.source.edge.as_ref();
        let selected = c.session().and_then(|s| s.selected);
        let changed = match (&self.file, file) {
            (None, None) => false,
            (Some(old), Some(new)) => !Arc::ptr_eq(old, new),
            _ => true,
        };
        let picked = c.session().and_then(|s| s.picked).and_then(|(kind, point)| edit::find(handles, kind, point));
        if changed || self.selection != selected || self.style != Some(style) || self.preview != marks.preview {
            let mut layer = MarkerSet::default();
            if let Some(edge) = file {
                let moved =
                    marks.preview.zip(picked).map(|(position, handle)| edit::move_handle(edge, handle, position));
                for marker in edges::markers(moved.as_ref().unwrap_or(edge), selected) {
                    layer.push(scene, settings, style, marker, false)?;
                }
            }
            self.base = layer;
            self.selection = selected;
            self.preview = marks.preview;
            self.file = file.cloned();
        }
        self.base.turn(c.world);

        let mut extra = Vec::new();
        if let Some(active) = c.session().filter(|s| s.mode != Mode::Off) {
            let marker = |kind, edge_type, a, b, selected| EdgeMarker { kind, edge_type, entry: 0, a, b, selected };
            if let Some(edge) = file {
                for (handle, selected) in [(picked, true), (marks.point, false)] {
                    let Some(handle) = handle else { continue };
                    if !selected && Some(handle) == picked {
                        continue;
                    }
                    let Some(entry) = handle.entry().and_then(|i| edge.edges.get(i)) else { continue };
                    let at = if selected { marks.preview.unwrap_or(handle.position) } else { handle.position };
                    extra.push(marker(Kind::Point, entry.r#type, at, at, selected));
                }
                if let Some(segment) = marks.hover.and_then(|i| edge.edges.get(i)).filter(|_| marks.point.is_none()) {
                    extra.push(marker(Kind::Segment, segment.r#type, segment.v1, segment.v2, false));
                }
            }
            let kind = match active.mode {
                Mode::AddGrapple => Some(EdgeType::Grapple),
                Mode::DrawHang => Some(EdgeType::Hang),
                Mode::DrawHug => Some(EdgeType::Hug),
                _ => None,
            };
            if let Some(kind) = kind {
                let anchor = active.anchor(handles);
                let at = marks.target.map(|t| t.local);
                if let Some(p) = anchor.or(at) {
                    extra.push(marker(Kind::Point, kind, p, p, false))
                }
                if let Some((a, b)) = anchor.zip(at).filter(|(a, b)| (*a - *b).length() > 1e-3) {
                    extra.push(marker(Kind::Segment, kind, a, b, false));
                }
            }
        }
        if self.style != Some(style) || self.overlay_key != extra {
            let mut overlay = MarkerSet::default();
            for marker in &extra {
                overlay.push(scene, settings, style, *marker, marks.point.is_some() || marks.hover.is_some())?;
            }
            self.overlay_key = extra;
            self.overlay = overlay;
        }
        self.style = Some(style);
        self.overlay.turn(c.world);
        Ok(())
    }
}
