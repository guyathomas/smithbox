//! Navigation overlays stay in the viewport process. Only their legend, current controls and
//! selection are sent to the page. Picking uses a triangle BVH with a source face per triangle.

use super::data::{Body, Game, Source};
use ed_map::scene;
use sb_collision::world::{TriangleTree, Triangles};
use sb_contract::{AppError, Project, Result};
use sb_io::Vector3;
use sb_navmesh::{
    nav_model::{
        overlay::{self, Overlay, OverlayLayer as Layer, OverlayLayers},
        NavMeshExt, NavmeshSet,
    },
    nav_ngp::{self, flags::ColorBy},
    nav_nvm,
};
use sb_settings::Settings;
use sb_viewport::Ray;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
pub enum Mode {
    Off,
    Pick,
    Entity,
    NgpGate,
    Node,
    Connect,
    Paint,
    Links,
    Gates,
    Brush,
    FaceAdd,
    FaceRemove,
}
impl Mode {
    pub fn is_edit(self) -> bool {
        matches!(self, Self::Brush | Self::FaceAdd | Self::FaceRemove)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
pub enum PaintOp {
    Set,
    AddBits,
    RemoveBits,
    Level,
    Type,
    AddAttributes,
    RemoveAttributes,
}

impl PaintOp {
    pub fn apply(self, current: u32, value: u32) -> u32 {
        use sb_navmesh::nav_ngp::flags;
        match self {
            Self::Set => value,
            Self::AddBits => current | value,
            Self::RemoveBits => current & !value,
            Self::Level => flags::with_level(current, value),
            Self::Type => flags::with_type(current, value),
            Self::AddAttributes => current | (value & flags::ATTRIBUTES),
            Self::RemoveAttributes => current & !(value & flags::ATTRIBUTES),
        }
    }

    pub fn check(self, game: Game, value: u32) -> Result<()> {
        let valid = match self {
            Self::Set => true,
            Self::AddBits | Self::RemoveBits => game != Game::Ngp,
            _ => game == Game::Ngp,
        };
        if !valid || (game == Game::Nvm && value > u16::MAX as u32) {
            return Err(AppError::invalid("Invalid paint setting"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
pub enum ColourBy {
    Flags,
    Type,
    Level,
    Attributes,
}

impl From<ColourBy> for ColorBy {
    fn from(value: ColourBy) -> Self {
        match value {
            ColourBy::Flags => Self::Flags,
            ColourBy::Type => Self::Type,
            ColourBy::Level => Self::Level,
            ColourBy::Attributes => Self::Attributes,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub shown: bool,
    pub mode: Mode,
    pub o_set: bool,
    pub opacity: u8,
    pub layers: Vec<String>,
    pub only: Option<usize>,
    pub paint_op: PaintOp,
    pub paint_value: u32,
    pub colour_by: ColourBy,
    pub link: super::links::LinkOptions,
    pub brush: super::brush::BrushOptions,
}

impl Display {
    pub fn new(game: Game) -> Self {
        use Layer::*;
        let mut layers = vec![Faces, OpenEdges];
        match game {
            Game::Havok => layers.extend([
                ConnectedInMap,
                ConnectedCrossMap,
                UserEdges,
                BlockedUserEdges,
                GateNodes,
                GateNodesUnpaired,
                GateNodesBroken,
                GateCosts,
            ]),
            Game::Nvm => layers.extend([NvmGates, NvmEntities, McgNodes, McgEdges]),
            Game::Ngp => layers.extend([ConnectedInMap, GateNodes]),
            Game::Unsupported => {}
        }
        Self {
            shown: false,
            mode: Mode::Off,
            o_set: false,
            opacity: 45,
            layers: layers.into_iter().map(|l| format!("{l:?}")).collect(),
            only: None,
            paint_op: match game {
                Game::Nvm => PaintOp::AddBits,
                Game::Ngp => PaintOp::Type,
                _ => PaintOp::Set,
            },
            paint_value: if game == Game::Nvm { sb_nav::nvm::triangle_flags::GATE.into() } else { 0 },
            colour_by: ColourBy::Type,
            link: Default::default(),
            brush: Default::default(),
        }
    }

    pub fn set(&self) -> NavmeshSet {
        if self.o_set {
            NavmeshSet::O
        } else {
            NavmeshSet::N
        }
    }

    pub fn includes(&self, source: &Source, entry: usize) -> bool {
        if !source.in_set(entry, self.set()) {
            return false;
        }
        let Some(only) = self.only else { return true };
        if let Body::Havok(s) = &source.body {
            let entries = s.data().navmeshes();
            entries.get(entry).zip(entries.get(only)).is_some_and(|(a, b)| a.model_id == b.model_id)
        } else {
            entry == only
        }
    }

    pub fn check(&self, source: &Source) -> Result<()> {
        self.paint_op.check(source.body.game(), self.paint_value)?;
        let allowed = options(source);
        if self.only.is_some_and(|i| i >= source.entries.len())
            || !(5..=100).contains(&self.opacity)
            || self.link.clearance > sb_navmesh::nav_rules::user_edges::DEFAULT_CLEARANCE
            || !self.brush.valid()
            || matches!(self.mode, Mode::FaceAdd | Mode::FaceRemove) && source.body.game() == Game::Ngp
            || matches!(self.mode, Mode::Links | Mode::Gates) && source.body.game() != Game::Havok
            || matches!(self.mode, Mode::Entity | Mode::Node | Mode::Connect) && source.body.game() != Game::Nvm
            || self.mode == Mode::NgpGate && source.body.game() != Game::Ngp
            || (self.o_set && !source.modern()?.profile.has_o_set)
            || self.layers.iter().any(|key| !allowed.iter().any(|l| l.key == *key))
        {
            return Err(AppError::invalid("Invalid navigation display setting"));
        }
        Ok(())
    }

    pub fn layers(&self) -> OverlayLayers {
        Layer::ALL.into_iter().filter(|l| self.layers.contains(&format!("{l:?}"))).collect()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq, Hash)]
pub struct Face {
    pub entry: usize,
    pub face: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
pub struct Hit {
    pub face: Face,
    pub point: [f32; 3],
}

pub fn xyz(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

pub fn point([x, y, z]: [f32; 3]) -> Result<Vector3> {
    let point = Vector3::new(x, y, z);
    if !point.length_squared().is_finite() {
        return Err(AppError::invalid("Non-finite coordinates"));
    }
    Ok(point)
}

#[derive(Default)]
pub struct Picking {
    tree: TriangleTree,
    faces: Vec<Face>,
}

impl Picking {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    pub fn build(source: &Source, display: &Display, work: Option<&super::brush::Work>) -> Result<Self> {
        let mut triangles = Triangles::default();
        let mut faces = Vec::new();
        for entry in 0..source.entries.len() {
            if !display.includes(source, entry) {
                continue;
            }
            let world = source.entry_world(entry);
            let mut add = |face: usize, points: &[Vector3]| {
                if points.len() < 3 {
                    return;
                }
                let id = faces.len() as u32;
                faces.push(Face { entry, face });
                for pair in points[1..].windows(2) {
                    let tri = [points[0], pair[0], pair[1]];
                    triangles.add(tri.map(|p| p.transform(&world)), id);
                }
            };
            if let Some(edit) = work.and_then(|work| work.changed(entry)) {
                for face in 0..source.face_count(entry) {
                    let corners = edit
                        .face_corners(face)
                        .iter()
                        .map(|&i| edit.vertices().get(i).copied())
                        .collect::<Option<Vec<_>>>();
                    if let Some(corners) = corners {
                        add(face, &corners);
                    }
                }
                continue;
            }
            match &source.body {
                Body::Havok(s) => {
                    let map = s.data();
                    let Some(mesh) = map.mesh_of(&map.navmeshes()[entry]) else { continue };
                    for f in 0..mesh.faces.len() {
                        add(f, &mesh.face_corners(f)?)
                    }
                }
                Body::Nvm(_, v) => {
                    let Some(file) = v.nvm(entry) else { continue };
                    for f in 0..file.triangles.len() {
                        if let Ok(points) = nav_nvm::corners(file, f) {
                            add(f, &points)
                        }
                    }
                }
                Body::Ngp(_, v) => {
                    let mesh = &v.ngp.meshes[entry];
                    for f in 0..mesh.faces.len() {
                        if let Some(points) = nav_ngp::corners(mesh, f) {
                            add(f, &points)
                        }
                    }
                }
            }
        }
        Ok(Self { tree: TriangleTree::new(&triangles), faces })
    }

    pub fn hit(&self, ray: Ray) -> Option<Hit> {
        let (t, tri) = self.tree.ray_cast(ray.origin, ray.direction, f32::MAX)?;
        let face = *self.faces.get(self.tree.material(tri) as usize)?;
        Some(Hit { face, point: xyz(ray.origin + ray.direction * t) })
    }
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct Legend {
    pub value: u32,
    pub faces: usize,
    pub colour: [u8; 3],
}

#[derive(Default)]
pub struct Drawing {
    pub overlay: scene::Overlay,
    pub legend: Vec<Legend>,
    pub unplaced_links: usize,
}

pub fn build(session: &super::Session, settings: &Settings) -> Result<Drawing> {
    let source = session.source.as_ref();
    let display = &session.display;
    let work = session.work.as_deref();
    if !display.shown {
        return Ok(Default::default());
    }
    let layers = display.layers();
    let show = |i| display.includes(source, i);
    let vertices = |i| work.and_then(|work| work.changed(i)).map(|e| e.vertices());
    let batches = match &source.body {
        Body::Havok(s) => overlay::build_with_previews(
            s.data(),
            display.set(),
            &|i, _| source.entry_world(i),
            &source.world,
            layers,
            &|i, _| show(i),
            |i, mesh| work.and_then(|w| w.changed(i)).map(|e| e.preview(mesh)).transpose(),
        )?,
        Body::Nvm(..) => {
            nav_nvm::overlay::build(source.nvm()?, layers, Some(&vertices), Some(&show), session.nvm.selection)
        }
        Body::Ngp(..) => nav_ngp::overlay::build(
            source.ngp()?,
            layers,
            display.colour_by.into(),
            Some(&show),
            session.ngp_gate,
            Some(&vertices),
        ),
    };
    Ok(colour(batches, display.opacity, settings))
}

pub fn highlight(source: &Source, hit: Option<Hit>, settings: &Settings) -> Result<scene::Overlay> {
    let Some(Hit { face: Face { entry, face }, point: position }) = hit else { return Ok(Default::default()) };
    if face >= source.face_count(entry) {
        return Ok(Default::default());
    }
    let pick = overlay::FaceHit { entry, face, point: point(position)?, distance: 0. };
    let batches = match &source.body {
        Body::Havok(s) => {
            let map = s.data();
            let Some(mesh) = map.mesh_of(&map.navmeshes()[entry]) else { return Ok(Default::default()) };
            overlay::highlight_face(mesh, face, &source.entry_world(entry))?
        }
        Body::Nvm(_, v) => nav_nvm::overlay::highlight(v, pick, None),
        Body::Ngp(_, v) => nav_ngp::overlay::highlight(v, pick, None),
    };
    Ok(colour(batches, 100, settings).overlay)
}

pub(super) fn colour(batches: Overlay, opacity: u8, settings: &Settings) -> Drawing {
    let v = &settings.viewport;
    let palette = [
        v.Viewport_Navmesh_Face_Color_1,
        v.Viewport_Navmesh_Face_Color_2,
        v.Viewport_Navmesh_Face_Color_3,
        v.Viewport_Navmesh_Face_Color_4,
        v.Viewport_Navmesh_Face_Color_5,
        v.Viewport_Navmesh_Face_Color_6,
        v.Viewport_Navmesh_Face_Color_7,
        v.Viewport_Navmesh_Face_Color_8,
        v.Viewport_Navmesh_Face_Color_9,
        v.Viewport_Navmesh_Face_Color_10,
        v.Viewport_Navmesh_Face_Color_11,
        v.Viewport_Navmesh_Face_Color_12,
    ];
    let mut drawing = Drawing { unplaced_links: batches.user_edges_without_target, ..Default::default() };
    let mut sorted: Vec<_> = batches.batches().iter().collect();
    sorted.sort_by_key(|b| b.key);
    let alpha = |percent: u8| (u16::from(percent) * 255 / 100) as u8;
    for batch in sorted {
        let ([r, g, b], fill) = if batch.layer == Layer::Faces {
            let v = palette[drawing.legend.len() % palette.len()];
            let colour = [v.x as u8, v.y as u8, v.z as u8];
            drawing.legend.push(Legend { value: batch.key, faces: batch.face_count, colour });
            (colour, alpha(opacity))
        } else {
            let strength =
                if matches!(batch.layer, Layer::Blockers | Layer::RuntimeCuts) { opacity.max(40) } else { 35 };
            (line_colour(batch.layer), alpha(strength))
        };
        drawing.overlay.lines.extend(batch.lines.iter().map(|[a, z]| (*a, *z, [r, g, b, 255])));
        if fill > 0 {
            drawing.overlay.triangles.extend(batch.triangles.iter().map(|t| (*t, [r, g, b, fill])));
        }
    }
    drawing
}

pub fn line_colour(layer: Layer) -> [u8; 3] {
    use Layer::*;
    match layer {
        InnerEdges => [51, 51, 51],
        OpenEdges => [255, 63, 63],
        ConnectedInMap | McgEdges => [63, 229, 255],
        ConnectedCrossMap => [255, 76, 255],
        UserEdges | McgNodes => [255, 229, 51],
        BlockedUserEdges | NvmEntities => [255, 140, 25],
        GateNodesUnpaired => [140, 255, 140],
        GateNodesBroken | McgSelected => [255, 0, 114],
        GateCosts => [255, 204, 153],
        Blockers => [255, 38, 38],
        RuntimeCuts => [255, 165, 0],
        FlyingVolume => [102, 255, 191],
        McpRooms => [153, 153, 255],
        _ => [255, 255, 255],
    }
}

pub fn set(project: &Project, view: u32, layer: &str, overlay: scene::Overlay) -> Result<()> {
    if scene::stage(project, view).is_ok() {
        scene::set_overlay(project, view, layer, overlay)?;
    }
    Ok(())
}

#[derive(Clone, Serialize, TS)]
pub struct LayerOption {
    pub key: String,
    pub colour: [u8; 3],
}

/// The selected gate, previews and highlight belong to their modes rather than to the layer list.
pub fn options(source: &Source) -> Vec<LayerOption> {
    use Layer::*;
    let game = source.body.game();
    Layer::ALL
        .into_iter()
        .filter(|layer| match layer {
            Faces | InnerEdges | OpenEdges => true,
            ConnectedInMap | GateNodes | GateCosts => matches!(game, Game::Havok | Game::Ngp),
            ConnectedCrossMap | UserEdges | BlockedUserEdges | GateNodesUnpaired | GateNodesBroken | RuntimeCuts => {
                game == Game::Havok
            }
            FlyingVolume => source.roster.as_ref().is_some_and(|roster| roster.game == "AC6"),
            NvmGates | NvmEntities | McpRooms | McgNodes | McgEdges => game == Game::Nvm,
            _ => false,
        })
        .map(|layer| LayerOption { key: format!("{layer:?}"), colour: line_colour(layer) })
        .collect()
}
