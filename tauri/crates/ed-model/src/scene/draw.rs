mod drag;

use ed_preview::animation::{self, Binding, Controller, Target};
use ed_preview::composition::Appearance;
use ed_preview::wardrobe::Dependencies;
use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_io::{Matrix4x4, Quaternion};
use sb_render::collision::{collision_color, transparent, CollisionResource};
use sb_render::debug_primitives::{Marker, PrimitiveProxy};
use sb_render::mesh_proxies::{HasMeshes, MeshLook, MeshProxy, MeshSource};
use sb_render::resources::{AccessLevel, Container, LoadContext, Source};
use sb_render::scene_core::{RenderSet, SelectableId};
use sb_resources::material_definitions::MaterialPreview;
use sb_settings::{ModelEditorSettings, RenderFilter, Settings};
use sb_viewport::{BoundingBox, Transform};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};

use super::{character::Character, filters::ViewportState, ModelLabel, ModelPicture, Scene};
use crate::model_core::{
    pose::Placed, Collision, ModelBank, ModelContainer, ModelList, ModelView, ModelViews, ObjectKind,
};
use crate::model_edits::gizmo_pose_in;

/// Which resources to build for this file. Hiding an object later only
/// changes visibility, whereas a load preference changes the geometry.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Loading {
    meshes: bool,
    collisions: bool,
}

impl Loading {
    fn of(list: ModelList, settings: &ModelEditorSettings) -> Self {
        let meshes = match list {
            ModelList::MapPieces => settings.ModelEditor_ModelLoad_MapPieces,
            ModelList::Characters => settings.ModelEditor_ModelLoad_Characters,
            ModelList::Assets => settings.ModelEditor_ModelLoad_Objects,
            ModelList::Parts => settings.ModelEditor_ModelLoad_Parts,
            ModelList::Collisions => settings.ModelEditor_ModelLoad_Collisions,
        };
        Self { meshes, collisions: settings.ModelEditor_ModelLoad_Collisions }
    }
}

pub(super) struct Snapshot {
    pub doc: DocId,
    container: ModelContainer,
    loading: Loading,
    name: String,
    flver: Arc<Flver2>,
    unsaved: bool,
    material_revision: u64,
    appearance: Option<Appearance>,
    params: Dependencies,
    display: Quaternion,
    turntable: super::Turntable,
    meshes: Vec<u32>,
    materials: Vec<u32>,
    nodes: Vec<u32>,
    dummies: Vec<u32>,
    collision: Option<(u32, Collision)>,
    editor: Option<Arc<crate::collision::Session>>,
    edge: super::edge::Source,
    hidden: HashSet<u32>,
    selected: Vec<u32>,
    places: Vec<(u32, Transform)>,
}

impl Snapshot {
    pub fn of(project: &Project, view: u32) -> Result<Option<Self>> {
        let editor = crate::collision::current(project, view).cloned();
        let edge_session = crate::edge::current(project, view).cloned();
        let view = project.parts.get::<ModelViews>()?.get(view)?;
        let Some(doc) = view.model() else { return Ok(None) };
        let bank = project.parts.get::<ModelBank>()?;
        let model = bank.open(doc)?;
        let container = bank.container(model.container)?;
        let loading = Loading::of(container.list, &project.shared.get::<Settings>().model_editor);
        let mut places = Vec::new();
        for id in crate::model_edits::movable(model, view.selection()) {
            if let Some(p) = gizmo_pose_in(project, doc, id, view.display_rotation())? {
                places.push((id, Transform::new(p.position, p.rotation, p.scale)));
            }
        }
        let ids = |kind| model.objects(kind).to_vec();
        Ok(Some(Self {
            doc,
            container: container.clone(),
            loading,
            name: model.name.clone(),
            flver: model.flver().clone(),
            unsaved: project.documents().is_unsaved(doc),
            material_revision: MaterialPreview::revision(
                project,
                model.flver().materials.iter().map(|m| m.mtd.as_str()),
            ),
            appearance: view.preview.appearance(project, model)?,
            params: view.preview.dependencies(project, model),
            display: view.display_rotation(),
            turntable: view.turntable,
            meshes: ids(ObjectKind::Mesh),
            materials: ids(ObjectKind::Material),
            nodes: ids(ObjectKind::Node),
            dummies: ids(ObjectKind::Dummy),
            collision: if loading.collisions {
                model.objects(ObjectKind::Collision).first().copied().zip(model.collision().cloned())
            } else {
                None
            },
            editor,
            edge: super::edge::Source {
                session: edge_session,
                edge: model.edge().map(|file| file.data.clone()),
                space: model.edge_space(),
                map_object: model
                    .edge()
                    .filter(|_| loading.collisions && model.is_edge_of_map())
                    .map(|file| file.object),
                hidden: model.edge().is_some_and(|file| view.is_hidden(file.object)),
            },
            hidden: model.all_objects().filter(|id| view.is_hidden(*id)).collect(),
            selected: view.selection().to_vec(),
            places,
        }))
    }

    fn context(&self, scene: &Scene) -> LoadContext {
        let container = Container::Project(self.container.path.clone());
        let source = Source { name: self.name.clone(), entry: self.name.clone(), container, order: 0 };
        LoadContext {
            pool: scene.assets.resources.default_pool().clone(),
            source,
            access: AccessLevel::Drawing,
            connect_collision: false,
            compendium: None,
        }
    }
}

enum Proxy {
    Mesh(Arc<MeshProxy>),
    Marker(PrimitiveProxy),
}

pub(super) struct DrawnObject {
    pub kind: ObjectKind,
    proxy: Proxy,
    local: Matrix4x4,
    material: Option<u32>,
    label: String,
    pub visible: bool,
    pub selected: bool,
}

impl DrawnObject {
    #[cfg(test)]
    pub fn mesh_proxy(&self) -> Arc<MeshProxy> {
        let Proxy::Mesh(proxy) = &self.proxy else { panic!("expected a mesh") };
        proxy.clone()
    }

    #[cfg(test)]
    pub fn marker_look(&self) -> sb_render::debug_primitives::PrimitiveLook {
        let Proxy::Marker(proxy) = &self.proxy else { panic!("expected a marker") };
        proxy.look()
    }

    fn collision(
        scene: &Scene,
        id: u32,
        kind: ObjectKind,
        source: MeshSource,
        local: Matrix4x4,
        display: Matrix4x4,
    ) -> Self {
        let look = MeshLook {
            world: local * display,
            selects: Some(SelectableId(id.into())),
            filter: RenderFilter::Collision,
            ..Default::default()
        };
        let mesh = MeshProxy::new(&scene.stage.scene, [source], look);
        Self {
            kind,
            proxy: Proxy::Mesh(Arc::new(mesh)),
            local,
            material: None,
            label: String::new(),
            visible: true,
            selected: false,
        }
    }

    pub fn bounds(&self) -> Option<BoundingBox> {
        match &self.proxy {
            Proxy::Mesh(proxy) => proxy.bounds(),
            Proxy::Marker(proxy) => Some(proxy.bounds()),
        }
    }
}

#[derive(Default)]
pub(super) struct Drawn {
    pub doc: Option<DocId>,
    colors: Weak<Settings>,
    loading: Loading,
    pub editor: Option<Arc<crate::collision::Session>>,
    pub show_collision: bool,
    pub edge: super::edge::Source,
    pub edge_surface: Option<Arc<super::edge::Surface>>,
    pub animation: Option<Arc<Target>>,
    character: Option<Character>,
    appearance: Option<Appearance>,
    params: Dependencies,
    follow: HashMap<u32, usize>,
    deltas: HashMap<u32, Matrix4x4>,
    pub objects: HashMap<u32, DrawnObject>,
    pub places: Vec<(u32, Transform)>,
    pub selected: Vec<u32>,
    pub display: Option<Quaternion>,
    /// Object ids in FLVER index order, including meshes skipped by the loader.
    mesh_ids: Vec<u32>,
    node_ids: Vec<u32>,
    dummy_ids: Vec<u32>,
    flver: Weak<Flver2>,
    material_revision: u64,
    /// Geometry drawn by a temporary mesh transform until the edited FLVER is uploaded.
    moved: Option<Weak<Flver2>>,
    collision: Option<Weak<sb_havok::HavokDocument>>,
    triangles: u32,
}

fn layer_color(settings: &Settings, collision: &Collision) -> [u8; 4] {
    collision_color(&settings.viewport, &collision.name, collision.binder.as_deref().unwrap_or(""), false)
}

fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::internal(error.to_string())
}

impl Drawn {
    pub fn matches(&self, snapshot: &Snapshot) -> bool {
        self.can_reuse(snapshot, false)
    }

    pub fn can_reuse(&self, snapshot: &Snapshot, paused: bool) -> bool {
        let now = Arc::downgrade(&snapshot.flver);
        // With live preview off, defer only mesh uploads. New and removed objects still
        // need their own proxies and undo must replace any move made on the old geometry.
        let defer = paused
            && self.mesh_ids == snapshot.meshes
            && self.node_ids == snapshot.nodes
            && self.dummy_ids == snapshot.dummies
            && self.moved.as_ref().is_none_or(|last| last.ptr_eq(&now));
        let collision = snapshot.collision.as_ref().and_then(|(_, c)| c.document.as_ref());
        self.doc == Some(snapshot.doc)
            && (snapshot.unsaved || self.material_revision == snapshot.material_revision)
            && self.loading == snapshot.loading
            && self.appearance == snapshot.appearance
            && self.params.costume == snapshot.params.costume
            && (defer || (self.moved.is_none() && self.flver.ptr_eq(&now)))
            && self.edge.map_object == snapshot.edge.map_object
            && (!snapshot.edge.editing() || self.edge_surface.is_some())
            && match (&self.collision, collision) {
                (None, None) => true,
                (Some(held), Some(new)) => held.ptr_eq(&Arc::downgrade(new)),
                _ => false,
            }
    }

    /// Expensive geometry work runs here, off both the project and render threads.
    pub fn build(cx: &TaskContext, scene: &Scene, snapshot: &Snapshot, settings: &Settings) -> Result<Self> {
        let mut drawn = Drawn {
            doc: Some(snapshot.doc),
            loading: snapshot.loading,
            edge: snapshot.edge.clone(),
            display: Some(snapshot.display),
            mesh_ids: snapshot.meshes.clone(),
            node_ids: snapshot.nodes.clone(),
            dummy_ids: snapshot.dummies.clone(),
            flver: Arc::downgrade(&snapshot.flver),
            material_revision: snapshot.material_revision,
            appearance: snapshot.appearance.clone(),
            params: snapshot.params.clone(),
            ..Default::default()
        };
        let display = Matrix4x4::from_quaternion(snapshot.display);
        if snapshot.edge.editing() {
            drawn.edge_surface = Some(Arc::new(super::edge::Surface::build(cx, &snapshot.flver)?));
        }
        let context = snapshot.context(scene);
        scene.assets.settings(&settings.viewport);
        if snapshot.loading.meshes && !snapshot.meshes.is_empty() {
            let model = scene.assets.models.edited(&snapshot.flver, &context).map_err(failed)?;
            drawn.triangles = model.triangle_count;
            for part in model.parts() {
                let Some(&id) = snapshot.meshes.get(part.number) else { continue };
                let material = snapshot
                    .flver
                    .meshes
                    .get(part.number)
                    .and_then(|m| snapshot.materials.get(m.material_index as usize))
                    .copied();
                let look = MeshLook {
                    world: display,
                    selects: Some(SelectableId(id.into())),
                    filter: RenderFilter::Meshes,
                    ..Default::default()
                };
                let mesh = MeshProxy::new(&scene.stage.scene, [MeshSource::parts([part.clone()])], look);
                drawn.objects.insert(
                    id,
                    DrawnObject {
                        kind: ObjectKind::Mesh,
                        proxy: Proxy::Mesh(Arc::new(mesh)),
                        local: Matrix4x4::IDENTITY,
                        material,
                        label: String::new(),
                        visible: true,
                        selected: false,
                    },
                );
            }
            super::textures(&snapshot.container, &snapshot.name, &context, settings);
        }
        if let Some((id, collision)) = &snapshot.collision {
            if let Some(document) = &collision.document {
                let color = layer_color(settings, collision);
                let translucent = transparent(&settings.viewport, scene.stage.options.game);
                let resource = CollisionResource::from_document(
                    &scene.assets.card.resources,
                    document.clone(),
                    AccessLevel::Drawing,
                    color,
                    translucent,
                )
                .map_err(failed)?;
                drawn.collision = Some(Arc::downgrade(document));
                let object = DrawnObject::collision(
                    scene,
                    *id,
                    ObjectKind::Collision,
                    MeshSource::parts(resource.parts),
                    Matrix4x4::IDENTITY,
                    display,
                );
                drawn.objects.insert(*id, object);
            }
        }
        if let (Some(id), Some(map)) = (snapshot.edge.map_object, snapshot.container.map.as_deref()) {
            if let Some(source) = super::edge::map_collision(cx, scene, map, &snapshot.name)? {
                let object = DrawnObject::collision(scene, id, ObjectKind::Edge, source, snapshot.edge.space, display);
                drawn.objects.insert(id, object);
            }
        }
        for (kind, ids) in [(ObjectKind::Node, &snapshot.nodes), (ObjectKind::Dummy, &snapshot.dummies)] {
            for (index, &id) in ids.iter().enumerate() {
                let (placed, marker, label) = match kind {
                    ObjectKind::Node => (Placed::Node(index), Marker::Bone, snapshot.flver.nodes[index].name.clone()),
                    _ => (Placed::Dummy(index), Marker::Dummy, snapshot.flver.dummies[index].reference_id.to_string()),
                };
                let Some(local) = placed.world_matrix(&snapshot.flver, Quaternion::IDENTITY) else { continue };
                // The attach bone of a dummy often moves while its parent is a static helper.
                let follows = if kind == ObjectKind::Node {
                    Some(index)
                } else {
                    let dummy = &snapshot.flver.dummies[index];
                    usize::try_from(dummy.attach_bone_index).or_else(|_| usize::try_from(dummy.parent_bone_index)).ok()
                };
                if let Some(node) = follows {
                    drawn.follow.insert(id, node);
                }
                let world = local * display;
                let proxy = scene
                    .markers
                    .add(
                        |set| match set {
                            RenderSet::Scene => &scene.stage.scene,
                            RenderSet::Overlay => &scene.stage.overlay,
                        },
                        marker,
                        &settings.viewport,
                        &settings.graphics,
                        |look| {
                            look.world = world;
                            look.selects = Some(SelectableId(id.into()));
                        },
                    )
                    .map_err(failed)?;
                drawn.objects.insert(
                    id,
                    DrawnObject {
                        kind,
                        proxy: Proxy::Marker(proxy),
                        local,
                        material: None,
                        label,
                        visible: true,
                        selected: false,
                    },
                );
            }
        }
        if let Some(appearance) = &snapshot.appearance {
            drawn.character = Character::new(cx, scene, settings, appearance, display)?;
        }
        if let Some(kind) = animation::Source::kind_of(&snapshot.container.path) {
            let mut source = animation::Source::new(snapshot.name.clone(), kind, snapshot.container.path.clone());
            source.edited = Some(snapshot.flver.clone());
            let meshes = snapshot
                .meshes
                .iter()
                .filter_map(|id| {
                    let Proxy::Mesh(proxy) = &drawn.objects.get(id)?.proxy else { return None };
                    Some(Binding::new(proxy, 0))
                })
                .collect();
            let target = Target::new(source, meshes);
            drawn.animation = Some(Arc::new(match &drawn.character {
                Some(character) => character.bind(target),
                None => target,
            }));
        }
        scene.assets.card.resources.geometry.flush();
        Ok(drawn)
    }

    /// A context click can change the selection before the next picture updates the highlights.
    pub fn bounds(&self, selection: Option<&ModelView>, visibility: ViewportState) -> Option<BoundingBox> {
        let body =
            self.character.as_ref().filter(|_| selection.is_none() && visibility.meshes).and_then(Character::bounds);
        self.objects
            .iter()
            .filter_map(|(&id, object)| {
                let include = selection.is_none_or(|view| {
                    view.is_selected(id) || object.material.is_some_and(|material| view.is_selected(material))
                });
                (include && object.visible && visibility.includes(object.kind)).then(|| object.bounds()).flatten()
            })
            .chain(body)
            .reduce(BoundingBox::combine)
    }

    pub fn apply(&mut self, snapshot: &Snapshot, settings: &Arc<Settings>, visibility: ViewportState) -> ModelPicture {
        let colors = Arc::downgrade(settings);
        let recolor = !self.colors.ptr_eq(&colors);
        self.colors = colors;
        let markers = recolor.then(|| {
            [Marker::Bone, Marker::Dummy].map(|marker| marker.look(&settings.viewport, &settings.graphics).look)
        });
        self.editor.clone_from(&snapshot.editor);
        self.edge.clone_from(&snapshot.edge);
        self.show_collision = snapshot.loading.collisions
            && snapshot.collision.as_ref().is_none_or(|(id, _)| !snapshot.hidden.contains(id));
        let editing = self
            .editor
            .as_ref()
            .is_some_and(|s| s.work.layer(s.display.layer).is_ok_and(|layer| !layer.bodies.is_empty()));
        self.turn(snapshot.display);
        if !self.flver.ptr_eq(&Arc::downgrade(&snapshot.flver)) {
            self.update_rig(&snapshot.flver);
        }
        // Choosing another instance of the same piece only moves the HKX.
        if let Some(object) = self.edge.map_object.and_then(|id| self.objects.get_mut(&id)) {
            let local = self.edge.space;
            if object.local != local {
                object.local = local;
                if let Proxy::Mesh(proxy) = &object.proxy {
                    proxy.change(|look| look.world = self.edge.world(Matrix4x4::from_quaternion(snapshot.display)));
                }
            }
        }
        self.places.clone_from(&snapshot.places);
        self.selected.clone_from(&snapshot.selected);
        let selected: HashSet<_> = self.selected.iter().copied().collect();
        let display_settings = settings;
        let settings = &settings.model_editor;
        let mut result = ModelPicture {
            doc: self.doc,
            triangles: self.triangles,
            preview_params: snapshot.params.docs().collect(),
            label_scale: settings.ModelEditor_LabelScale,
            angles: snapshot.turntable.angles,
            spinning: snapshot.turntable.running(),
            ..Default::default()
        };
        if let Some(character) = self.character.as_ref().filter(|_| visibility.meshes) {
            result.character_parts = character.count;
        }
        for (&id, object) in &mut self.objects {
            let visible = !snapshot.hidden.contains(&id)
                && match object.kind {
                    ObjectKind::Node => settings.ModelEditor_DisplayNodes,
                    ObjectKind::Dummy => settings.ModelEditor_DisplayDummies,
                    ObjectKind::Collision => {
                        !editing && (settings.ModelEditor_ViewLowCollision || settings.ModelEditor_ViewHighCollision)
                    }
                    _ => true,
                };
            let chosen = selected.contains(&id) || object.material.is_some_and(|id| selected.contains(&id));
            let changed = chosen != object.selected || visible != object.visible;
            object.visible = visible;
            object.selected = chosen;
            match &object.proxy {
                Proxy::Mesh(proxy) => {
                    if recolor && object.kind == ObjectKind::Collision {
                        if let Some((_, collision)) = &snapshot.collision {
                            proxy.recolor_collision(0, layer_color(display_settings, collision));
                        }
                    }
                    if changed {
                        proxy.change(|look| {
                            look.visible = visible;
                            look.selected = chosen
                        });
                    }
                    if object.kind == ObjectKind::Mesh && visible && visibility.meshes {
                        result.meshes += 1
                    }
                }
                Proxy::Marker(proxy) => {
                    if let Some([bone, dummy]) = &markers {
                        proxy.recolor(if object.kind == ObjectKind::Dummy { dummy } else { bone });
                    }
                    if changed {
                        proxy.change(|look| {
                            look.visible = visible;
                            look.selected = chosen
                        });
                    }
                }
            }
        }
        result.labels = self.labels(display_settings);
        result
    }

    /// Animation moves only the markers in the view, leaving edits and gizmos in model space.
    pub fn pose(&mut self, controller: &Controller) {
        self.deltas.clear();
        if let Some(target) = &self.animation {
            controller.with_animator(target, |animator| {
                for (&id, &node) in &self.follow {
                    if let Some(delta) = animator.node_delta(node) {
                        self.deltas.insert(id, delta);
                    }
                }
            });
        }
        let matrix = Matrix4x4::from_quaternion(self.display.unwrap_or(Quaternion::IDENTITY));
        for id in self.follow.keys() {
            let Some(object) = self.objects.get(id) else { continue };
            if let Proxy::Marker(proxy) = &object.proxy {
                let world = self.deltas.get(id).map_or(object.local, |delta| object.local * *delta) * matrix;
                proxy.change(|look| look.world = world);
            }
        }
    }

    pub fn turn(&mut self, rotation: Quaternion) {
        if self.display == Some(rotation) {
            return;
        }
        let matrix = Matrix4x4::from_quaternion(rotation);
        if let Some(character) = &self.character {
            character.turn(matrix);
        }
        for (id, object) in &self.objects {
            let world = self.deltas.get(id).map_or(object.local, |delta| object.local * *delta) * matrix;
            match &object.proxy {
                Proxy::Mesh(proxy) => proxy.change(|look| look.world = world),
                Proxy::Marker(proxy) => proxy.change(|look| look.world = world),
            }
        }
        if let Some(before) = self.display {
            let delta = rotation * before.inverse();
            for (_, place) in &mut self.places {
                place.position = place.position.rotate(delta);
                place.rotation = delta * place.rotation;
            }
        }
        self.display = Some(rotation);
    }

    pub fn labels(&self, settings: &Settings) -> Vec<ModelLabel> {
        let config = &settings.model_editor;
        let mut labels = Vec::new();
        for (&id, object) in &self.objects {
            let Proxy::Marker(proxy) = &object.proxy else { continue };
            let labelled = if object.kind == ObjectKind::Node {
                config.ModelEditor_DisplayNodeLabels
            } else {
                config.ModelEditor_DisplayDummyLabels
            };
            if labelled && object.visible && (object.selected || !config.ModelEditor_Labels_Selected_Only) {
                let p = proxy.look().world.translation();
                labels.push((
                    id,
                    ModelLabel {
                        text: object.label.clone(),
                        position: [p.x, p.y, p.z],
                        selected: object.selected,
                        dummy: object.kind == ObjectKind::Dummy,
                    },
                ));
            }
        }
        labels.sort_by_key(|(id, label)| (!label.selected, *id));
        labels.into_iter().map(|(_, label)| label).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Loading, ModelEditorSettings, ModelList};

    #[test]
    fn each_file_list_has_its_own_mesh_switch_and_a_separate_collision_switch() {
        use ModelList::*;
        for list in ModelList::ALL {
            let settings = ModelEditorSettings {
                ModelEditor_ModelLoad_MapPieces: list == MapPieces,
                ModelEditor_ModelLoad_Objects: list == Assets,
                ModelEditor_ModelLoad_Characters: list == Characters,
                ModelEditor_ModelLoad_Parts: list == Parts,
                ModelEditor_ModelLoad_Collisions: list == Collisions,
                ..Default::default()
            };
            for kind in ModelList::ALL {
                let loading = Loading::of(kind, &settings);
                assert_eq!(loading.meshes, list == kind);
                assert_eq!(loading.collisions, list == Collisions);
            }
        }
    }
}
