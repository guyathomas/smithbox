//! That meshes are put into a scene as by the C#: with the same pipelines, draws, instances and visibility. The files are made by
//! `parity-app/Generators/RendererMeshProxies.cs`. Nothing is drawn, so the pipelines are made of small shaders with the names of the
//! real ones. `tests/mesh_proxies.rs` has the pictures.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_resources::material_definitions::{shader_table, Blending, MagmaRecipe, MaterialDefinition, ResolvedMagma};
use sb_settings::{RenderFilter, ViewportSettings};
use sb_viewport::BoundingBox;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use wgpu::{CompareFunction, Face, IndexFormat, PrimitiveTopology};

use super::pipelines::{describe, Edges, PipelineLook};
use super::placed::PlacedPart;
use super::*;
use crate::basic_shaders::{corner_vertices, FOCUS, NORMAL_W_BONE, SELECTED, WIREFRAME};
use crate::flver_geometry::FaceRange;
use crate::flver_materials::{FlverMaterial, FlverShader, LoadedMaterial, MaterialOptions, MaterialSource};
use crate::flver_model::{ModelMesh, ModelResource, NODE_SIZE};
use crate::gpu_core::memory_tests::gpu;
use crate::gpu_core::{RenderPipelineDesc, ShaderFiles, ShaderKey};
use crate::lighting::{LightmapBinding, LightmapRecord, LightmapTable};
use crate::scene_core::{scene_changes, DrawOrder, InstanceData, InstancePool, RenderScene, RenderableId, SceneSizes};
use crate::textures::TableSizes;

const FILE: &str = "
    struct Surfaces {
        @location(0) color: vec4<f32>,
        @location(1) surface: vec4<f32>,
        @location(2) indirect: vec4<f32>,
        @location(3) reflection: vec4<f32>,
        @location(4) glow: vec4<f32>,
    }
    @vertex fn vs_main(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> { return vec4(position, 1.0); }
    @vertex fn vs_outline(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> { return vec4(position, 1.0); }
    @fragment fn fs_main() -> Surfaces { return Surfaces(); }
    @fragment fn fs_outline() -> @location(0) vec4<f32> { return vec4(1.0); }
    @fragment fn fs_pick() -> @location(0) vec4<u32> { return vec4(1u); }
    @fragment fn fs_depth() {}
";
const FILES: ShaderFiles =
    &[("FlverShader.wgsl", FILE), ("SimpleFlver.wgsl", FILE), ("Collision.wgsl", FILE), ("NavSolid.wgsl", FILE)];

macro_rules! lines {
    ($name:literal) => {
        lines(include_str!(concat!("../../tests/fixtures/mesh_proxies/", $name, ".jsonl")))
    };
}

fn lines<T: DeserializeOwned>(text: &str) -> Vec<T> {
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    kind: String,
    overlay: bool,
    shader: String,
    blending: String,
    depth_write: bool,
    culls: bool,
    cull_none: bool,
    decal: bool,
    strip: bool,
    wide: bool,
    never_drawn: bool,
    glows: bool,
    lightmapped: bool,
    material: u32,
    bones: Option<u32>,
    constants: Vec<Constant>,
    transparent: bool,
    lines: bool,
    has_selected_look: bool,
    replaces: bool,
    /// Where the vertices and indices of the C# begin
    geometry: [u32; 2],
    indices: [u32; 2],
    bounds: [u32; 6],
    local: [u32; 16],

    outlines: bool,
    world: [u32; 16],
    attach: [u32; 16],
    instances: Option<Vec<[u32; 16]>>,
    visible: bool,
    filter: i32,
    selected: bool,
    out_of_focus: bool,
    casts_shadow: bool,
    receives_shadow: bool,
    opacity: f32,
    tint: Option<[f32; 4]>,
    hit_color: Option<[f32; 4]>,
    lighting_set: u8,
    lightmap: String,
    pose: Option<Pose>,

    mesh: Drawn,
    prepass: Option<Drawn>,
    outline: Option<Drawn>,
    data: Vec<[u32; 24]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Constant {
    id: u16,
    is: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Pose {
    first_bone: u32,
    skin: u32,
    transform: Option<[u32; 16]>,
}

/// A renderable of the C#. The pipelines are lines of their file.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Drawn {
    slot: u32,
    bounds: [u32; 6],
    visible: bool,
    filter: i32,
    is_transparent: bool,
    is_prepass: bool,
    hidden_in_wireframe: bool,
    glows: bool,
    wide: bool,
    grass: bool,
    draw: [u32; 4],
    main: usize,
    picking: Option<usize>,
    shadow: Option<usize>,
    depth: Option<usize>,
    wireframe: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Pipeline {
    shader: String,
    constants: Vec<Constant>,
    color: [String; 3],
    alpha: [String; 3],
    writes: bool,
    writes_others: bool,
    depth_test: bool,
    depth_write: bool,
    compare: String,
    cull: String,
    front: String,
    bias: [f32; 2],
    topology: String,
    targets: usize,
}

impl MeshPose for Pose {
    fn mesh(&self, number: usize, _: u32) -> Option<PosedMesh> {
        assert_eq!(number, 0);
        let Self { first_bone, skin, transform } = *self;
        Some(PosedMesh { first_bone, skin, transform: transform.map(matrix) })
    }
}

fn matrix(bits: [u32; 16]) -> Matrix4x4 {
    let v = bits.map(f32::from_bits);
    Matrix4x4::from_rows([0, 4, 8, 12].map(|i| Vector4::new(v[i], v[i + 1], v[i + 2], v[i + 3])))
}

fn bounds(bits: [u32; 6]) -> BoundingBox {
    let v = bits.map(f32::from_bits);
    BoundingBox::new(Vector3::new(v[0], v[1], v[2]), Vector3::new(v[3], v[4], v[5]))
}

#[track_caller]
fn assert_near(what: &str, ours: &[f32], theirs: &[f32]) {
    let is_near = |(a, b): (&f32, &f32)| (a - b).abs() <= 1e-5 * a.abs().max(100.0);
    assert!(ours.len() == theirs.len() && ours.iter().zip(theirs).all(is_near), "{what}: {ours:?}, not {theirs:?}");
}

#[track_caller]
fn assert_bounds(what: &str, ours: BoundingBox, theirs: [u32; 6]) {
    let numbers = [ours.min.x, ours.min.y, ours.min.z, ours.max.x, ours.max.y, ours.max.z];
    assert_near(what, &numbers, &theirs.map(f32::from_bits));
}

struct Stage {
    resources: Arc<SceneResources>,
    view: ViewLayout,
    /// For the material of the models, and for another one
    lightmaps: [Arc<LightmapBinding>; 2],
    pipelines: Vec<Pipeline>,
}

impl Case {
    fn is_model(&self) -> bool {
        matches!(self.kind.as_str(), "Model" | "PlainModel")
    }

    fn part(&self, stage: &Stage) -> Arc<MeshPart> {
        let format = if self.wide { IndexFormat::Uint32 } else { IndexFormat::Uint16 };
        let shader = match self.shader.as_str() {
            r"FlverShader\FlverShader" => FlverShader::Standard,
            r"FlverShader\FlverShader_blend" => FlverShader::Blend,
            r"FlverShader\FlverShader_blendmask" => FlverShader::BlendMask,
            r"FlverShader\FlverShader_blend_uv3" => FlverShader::BlendUv3,
            r"FlverShader\FlverShader_blendmask_uv3" => FlverShader::BlendMaskUv3,
            r"FlverShader\FlverShader_deform" => FlverShader::Deform,
            r"FlverShader\FlverShader_deform_blend" => FlverShader::DeformBlend,
            _ => FlverShader::Simple,
        };
        let vertices = if self.is_model() { shader.vertex_format().layout() } else { corner_vertices() };
        let [first_index, index_count] = self.indices;
        let count = (first_index + index_count) as usize;
        let indices = (0..count as u32).map(|index| index % 3);
        let mut indices: Vec<u8> = match format {
            IndexFormat::Uint16 => indices.flat_map(|index| (index as u16).to_le_bytes()).collect(),
            IndexFormat::Uint32 => indices.flat_map(u32::to_le_bytes).collect(),
        };
        indices.resize(indices.len().next_multiple_of(4), 0);
        let geometry =
            stage.resources.geometry.add(vec![0; vertices.stride as usize * 3], vertices.stride, indices).unwrap();
        let geometry = Arc::new(geometry);

        if !self.is_model() {
            let new = MeshPart::new(ShaderKey::new(self.name()), geometry, vertices, format, bounds(self.bounds));
            let indices = first_index..first_index + index_count;
            return Arc::new(match self.kind.as_str() {
                "Collision" => MeshPart {
                    kind: PartKind::Collision,
                    indices,
                    blend: self.transparent.then_some(part::ALPHA_BLEND),
                    is_transparent: self.transparent,
                    depth_write: self.depth_write,
                    outline: Outline::Replaces,
                    ..new
                },
                _ => MeshPart {
                    indices,
                    blend: self.transparent.then_some(part::ALPHA_BLEND),
                    is_transparent: self.transparent,
                    depth_write: self.depth_write,
                    cull: self.culls.then_some(Face::Back),
                    topology: match self.lines {
                        true => PrimitiveTopology::LineList,
                        false => PrimitiveTopology::TriangleList,
                    },
                    has_selected_look: self.has_selected_look,
                    outline: if self.replaces { Outline::Replaces } else { Outline::BackFaces },
                    ..new
                },
            });
        }

        let game = ProjectType::DS3;
        let mut definition = MaterialDefinition::from_mtd("", &Default::default(), shader_table(game), game);
        definition.cull_none = self.cull_none;
        definition.magma = self.glows.then(magma);
        let source =
            MaterialSource { name: None, mtd: "C[A]_One.mtd", textures: Vec::new(), blend_mask_intensity: None };
        let options =
            MaterialOptions { has_textures: false, ..MaterialOptions::new(game, &ViewportSettings::default()) };
        let mut material = FlverMaterial::new(&source, Some(Arc::new(definition)), &options);
        material.shader = shader;
        material.blending = match self.blending.as_str() {
            "Opaque" => Blending::Opaque,
            "Alpha" => Blending::Alpha,
            "Add" => Blending::Add,
            "Subtract" => Blending::Subtract,
            "Multiply" => Blending::Multiply,
            other => panic!("{other}"),
        };
        material.depth_write = self.depth_write;
        material.is_decal = self.decal;
        material.has_only_placeholders = self.never_drawn;
        material.uses_lightmap = self.lightmapped;
        for constant in &self.constants {
            material.constants = material.constants.with(constant.id, constant.is);
        }

        let nodes = self.bones.map(|_| Arc::new(stage.resources.bones.allocate(NODE_SIZE, NODE_SIZE).unwrap()));
        let model = ModelResource {
            data: None,
            materials: vec![Arc::new(LoadedMaterial::without_textures(&stage.resources, material).unwrap())],
            meshes: vec![ModelMesh {
                material: 0,
                geometry,
                format: shader.vertex_format(),
                index_format: format,
                vertex_count: 3,
                face_sets: vec![FaceRange {
                    first_index,
                    index_count,
                    is_triangle_strip: self.strip,
                    culls_backfaces: self.culls,
                    lod: 0,
                    is_motion_blur: false,
                }],
                bounds: bounds(self.bounds),
                local_transform: matrix(self.local),
                has_node_in_normal: false,
                is_static: true,
            }],
            bounds: bounds(self.bounds),
            nodes,
            triangle_count: 0,
            surface_area: 0.0,
            has_low_detail_name: false,
            parts: Default::default(),
        };
        model.parts()[0].clone()
    }

    fn name(&self) -> &'static str {
        if self.kind == "Collision" {
            "Collision"
        } else {
            "NavSolid"
        }
    }

    fn check(&self, stage: &Stage) {
        let set = if self.overlay { RenderSet::Overlay } else { RenderSet::Scene };
        let (sender, mut queue) = scene_changes();
        let meshes = MeshScene::new(&stage.resources, &stage.view, set, sender.clone());
        meshes.set_options(MeshOptions { selection_outline: self.outlines, wireframe: true, ..Default::default() });
        let part = self.part(stage);

        let look = MeshLook {
            world: matrix(self.world),
            instances: self.instances.as_ref().map(|all| all.iter().copied().map(matrix).collect()),
            visible: self.visible,
            filter: RenderFilter(self.filter),
            selected: self.selected,
            out_of_focus: self.out_of_focus,
            casts_shadow: self.casts_shadow,
            receives_shadow: self.receives_shadow,
            opacity: self.opacity,
            tint: self.tint,
            collision_color: self.hit_color,
            lighting_set: self.lighting_set,
            lightmaps: match self.lightmap.as_str() {
                "None" => None,
                "Found" => Some(stage.lightmaps[0].clone()),
                _ => Some(stage.lightmaps[1].clone()),
            },
            ..Default::default()
        };
        let proxy = MeshProxy::new(&meshes, [MeshSource::parts([part.clone()])], look);
        let pose = self.pose.as_ref().map(|pose| Arc::new(Pose { ..*pose }) as Arc<dyn MeshPose>);
        proxy.change_source(0, |source| {
            source.attach = matrix(self.attach);
            source.pose = pose;
        });
        stage.resources.geometry.flush();
        let mut scene = RenderScene::new();
        let end = Instant::now() + Duration::from_secs(60);
        // A card that needs copies for it can't show the wireframe of a mesh that is skinned
        let is_skinned = self.pose.as_ref().is_some_and(|pose| pose.skin >> 31 != 0);
        let has_wireframe = self.mesh.wireframe.is_some() && (meshes.has_triangle_edges || !is_skinned);
        let is_there = |scene: &RenderScene| {
            let mesh = proxy.shared.state.lock().sources[0].parts[0].mesh.and_then(|id| scene.get(id));
            self.never_drawn || mesh.is_some_and(|mesh| mesh.pipelines.wireframe.is_some() == has_wireframe)
        };
        while !is_there(&scene) || sender.waiting() > 0 {
            assert!(Instant::now() < end, "it never comes");
            queue.run(&mut scene, &stage.resources);
            std::thread::sleep(Duration::from_millis(1));
        }

        let state = proxy.shared.state.lock();
        let placed = &state.sources[0].parts[0];
        if self.never_drawn {
            // The C# puts in a draw of no triangles
            assert!(
                self.mesh.draw[0] == 0 && placed.mesh.is_none() && placed.prepass.is_none() && placed.outline.is_none()
            );
            return;
        }
        for (what, id, theirs) in [
            ("mesh", placed.mesh, Some(&self.mesh)),
            ("prepass", placed.prepass, self.prepass.as_ref()),
            ("outline", placed.outline, self.outline.as_ref()),
        ] {
            assert_eq!(id.is_some(), theirs.is_some(), "{what}");
            if let Some((id, theirs)) = id.zip(theirs) {
                self.check_renderable(what, &scene, id, theirs, &part);
            }
        }
        self.check_pipelines(stage, set, &meshes, &part);
        self.check_instances(stage, placed);
    }

    fn check_renderable(&self, what: &str, scene: &RenderScene, id: RenderableId, theirs: &Drawn, part: &MeshPart) {
        let ours = scene.get(id).unwrap();
        assert_bounds(what, ours.bounds, theirs.bounds);
        let order = match (theirs.is_prepass, theirs.is_transparent) {
            (true, _) => DrawOrder::DepthPrepass,
            (_, true) => DrawOrder::Transparent,
            _ => DrawOrder::Opaque,
        };
        assert_eq!((ours.order, ours.visible), (order, theirs.visible), "{what}");
        assert_eq!(ours.hidden_in_wireframe, theirs.hidden_in_wireframe, "{what}");
        // The C# shows outlines whatever the filter says
        let filter = if what == "outline" { self.filter } else { theirs.filter };
        assert_eq!(ours.filter, RenderFilter(filter), "{what}");
        if what == "mesh" {
            assert_eq!(ours.can_glow, theirs.glows);
        }

        let mesh = &ours.mesh;
        assert_eq!((mesh.format == IndexFormat::Uint32, mesh.pool == InstancePool::Grass), (theirs.wide, theirs.grass));
        let (first_index, base_vertex) =
            (part.geometry.first_index(part.index_format), part.geometry.base_vertex(part.vertices.stride));
        let draw = &mesh.arguments;
        let from_start = [draw.first_index - first_index, (draw.base_vertex - base_vertex) as u32];
        let [indices, instances, first, base] = theirs.draw;
        let expected = [indices, instances, first - self.geometry[1], base - self.geometry[0]];
        assert_eq!([draw.index_count, draw.instance_count, from_start[0], from_start[1]], expected, "{what}");

        let has = &ours.pipelines;
        if what == "mesh" {
            let ours = [has.shadow.is_some(), has.depth.is_some()];
            let theirs = [theirs.shadow.is_some(), theirs.depth.is_some()];
            assert_eq!(ours, theirs, "shadow and depth");
        }
    }

    fn check_pipelines(&self, stage: &Stage, set: RenderSet, meshes: &MeshScene, part: &MeshPart) {
        let look = PipelineLook {
            selected: self.selected,
            out_of_focus: self.out_of_focus,
            fades: self.opacity < 1.0 && part.is_model(),
            outlines: self.outlines,
        };
        let descs = describe(part, look, set, Edges::OfCard, &meshes.layouts);
        let theirs = |line: Option<usize>| line.map(|line| &stage.pipelines[line]);
        let check = |what: &str, ours: Option<&RenderPipelineDesc>, line: Option<usize>| {
            assert_eq!(ours.is_some(), line.is_some(), "{what}");
            if let Some((ours, theirs)) = ours.zip(theirs(line)) {
                theirs.check(what, ours);
            }
        };
        check("main", Some(&descs.main), Some(self.mesh.main));
        check("picking", descs.picking.as_ref(), self.mesh.picking);
        check("depth", descs.depth.as_ref(), self.mesh.depth);
        check("wireframe", descs.wireframe.as_deref(), self.mesh.wireframe);
        check("prepass", descs.prepass.as_ref(), self.prepass.as_ref().map(|drawn| drawn.main));
        check("outline", descs.outline.as_ref(), self.outline.as_ref().map(|drawn| drawn.main));
    }

    fn check_instances(&self, stage: &Stage, placed: &PlacedPart) {
        let instances = &placed.instances.as_ref().unwrap().slot;
        let pool = if self.instances.is_some() { stage.resources.grass().unwrap() } else { &stage.resources.instances };
        stage.resources.update();
        let range = instances.offset()..instances.offset() + instances.size();
        let bytes = crate::gpu_core::read_buffer(&stage.resources.gpu, &pool.buffer(), range).unwrap();
        let words: Vec<_> = bytes.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect();
        let ours = words.as_chunks::<24>().0;
        assert_eq!(ours.len(), self.data.len());
        let transform = self.pose.as_ref().and_then(|pose| pose.transform);
        for (number, (ours, theirs)) in ours.iter().zip(&self.data).enumerate() {
            let mut place = theirs.map(f32::from_bits);
            if let Some((transform, instances)) = transform.zip(self.instances.as_ref()) {
                // The C# leaves out how the mesh is moved if there are several of it
                let world = matrix(transform) * matrix(instances[number]) * matrix(self.attach) * matrix(self.world);
                place[..16].copy_from_slice(&world.rows().map(|row| [row.x, row.y, row.z, row.w]).concat());
            }
            assert_near("place", &ours.map(f32::from_bits)[..16], &place[..16]);

            let mut expected = *theirs;
            let [material, first_bone, skin, entity] = &mut expected[16..20] else { unreachable!() };
            if self.is_model() {
                let own = placed.part.material.as_ref().unwrap().index();
                assert_eq!(*material & !InstanceData::NO_SHADOW_MATERIAL, self.material);
                *material = *material & InstanceData::NO_SHADOW_MATERIAL | own;
            }
            if self.pose.is_none() {
                assert_eq!(*first_bone, self.bones.unwrap_or(0));
                *first_bone = placed.part.bones.as_ref().map_or(0, |bones| bones.index(NODE_SIZE));
            }
            const THEIRS: u32 = 77;
            if *skin == InstanceData::LIGHTMAP | THEIRS {
                *skin = InstanceData::LIGHTMAP | stage.lightmaps[0].entry("C[A]_One").unwrap().index();
            }
            assert_eq!(*entity & 0x3FFF_FFFF, self.mesh.slot);
            *entity = placed.mesh.unwrap().entity();
            assert_eq!(ours[16..], expected[16..]);
        }
    }
}

fn magma() -> ResolvedMagma {
    let MagmaRecipe { red_sample, .. } = MagmaRecipe::default();
    ResolvedMagma {
        texture_type: String::new(),
        red_sample,
        color: [0.0; 3],
        power: 1.0,
        strength: 1.0,
        distort: [0.0; 2],
        scroll0: [0.0; 2],
        scale0: [1.0; 2],
        scroll1: [0.0; 2],
        scale1: [1.0; 2],
        limit: 1.0,
    }
}

impl Pipeline {
    /// The shader that stands for the one of the C#, and where its vertices are made
    fn key(&self) -> (ShaderKey, &'static str) {
        let (name, defines) = match self.shader.strip_suffix("_wire") {
            Some(name) => (name, Some(WIREFRAME)),
            None => (self.shader.as_str(), None),
        };
        let looks = [("_selected", SELECTED), ("_focus", FOCUS)];
        let look = looks.iter().find_map(|(end, define)| Some((name.strip_suffix(end)?, *define)));
        let (name, look) = look.map_or((name, None), |(name, define)| (name, Some(define)));
        let (key, vertex) = match name {
            "SimpleFlver" => (ShaderKey::new("SimpleFlver"), "vs_main"),
            "SimpleFlver_Outline" => (ShaderKey::new("SimpleFlver"), "vs_outline"),
            "Collision" => (ShaderKey::new("Collision"), "vs_main"),
            "NavSolid" => (ShaderKey::new("NavSolid"), "vs_main"),
            r"FlverShader\FlverShader_deform_outline" => (FlverShader::Deform.key(), "vs_outline"),
            r"FlverShader\FlverShader" => (FlverShader::Standard.key(), "vs_main"),
            r"FlverShader\FlverShader_blend" => (FlverShader::Blend.key(), "vs_main"),
            r"FlverShader\FlverShader_blendmask" => (FlverShader::BlendMask.key(), "vs_main"),
            r"FlverShader\FlverShader_blend_uv3" => (FlverShader::BlendUv3.key(), "vs_main"),
            r"FlverShader\FlverShader_blendmask_uv3" => (FlverShader::BlendMaskUv3.key(), "vs_main"),
            r"FlverShader\FlverShader_deform" => (FlverShader::Deform.key(), "vs_main"),
            r"FlverShader\FlverShader_deform_blend" => (FlverShader::DeformBlend.key(), "vs_main"),
            other => panic!("{other}"),
        };
        (look.into_iter().chain(defines).fold(key, ShaderKey::with), vertex)
    }

    #[track_caller]
    fn check(&self, what: &str, ours: &RenderPipelineDesc) {
        assert_eq!((ours.shader.clone(), ours.vertex), self.key(), "{what}");
        // Those that say which pass it is are entry points here
        let theirs: Vec<_> = self.constants.iter().filter(|constant| constant.id < 98).collect();
        let theirs: Vec<_> = theirs.iter().map(|constant| (constant.id, f64::from(constant.is))).collect();
        let mut constants: Vec<_> = ours.constants.iter().filter(|(id, _)| *id != NORMAL_W_BONE).collect();
        constants.sort_by_key(|(id, _)| *id);
        assert_eq!(constants, theirs, "{what}");

        let depth = ours.depth.as_ref().unwrap();
        assert!(self.depth_test && self.compare == "GreaterOrEqual" && self.front == "CounterClockwise");
        assert_eq!(depth.depth_compare, Some(CompareFunction::GreaterEqual));
        assert_eq!(depth.depth_write_enabled, Some(self.depth_write), "{what}");
        assert_eq!([depth.bias.constant as f32, depth.bias.slope_scale], self.bias, "{what}");
        let cull = match self.cull.as_str() {
            "None" => None,
            "Back" => Some(Face::Back),
            "Front" => Some(Face::Front),
            other => panic!("{other}"),
        };
        assert_eq!(ours.primitive.cull_mode, cull, "{what}");
        assert_eq!(format!("{:?}", ours.primitive.topology), self.topology, "{what}");

        // The colours that are picked aren't blended here
        if what == "picking" {
            return;
        }
        assert_eq!(ours.targets.len(), self.targets, "{what}");
        for (number, target) in ours.targets.iter().flatten().enumerate() {
            let writes = if number == 0 { self.writes } else { self.writes_others };
            assert_eq!(!target.write_mask.is_empty(), writes, "{what} {number}");
            let replaces = ["One", "Zero", "Add"].map(str::to_owned);
            let blend = (number == 0 && writes && (&self.color, &self.alpha) != (&replaces, &replaces))
                .then(|| [&self.color, &self.alpha].map(|numbers| numbers.join(" ").replace("DstColor", "Dst")));
            let of = |part: wgpu::BlendComponent| {
                format!("{:?} {:?} {:?}", part.src_factor, part.dst_factor, part.operation)
            };
            let ours = target.blend.map(|blend| [of(blend.color), of(blend.alpha)]);
            assert_eq!(ours, blend, "{what} {number}");
        }
    }
}

#[test]
fn meshes_are_put_into_a_scene_as_by_the_original() {
    let Some((_alone, gpu)) = gpu() else { return };
    let textures = TableSizes { textures: 16, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 16, grass: 1 << 16, materials: 1 << 16, bones: 1 << 16, textures };
    let resources = SceneResources::new(&gpu, sizes, &[FILES]).unwrap();
    let table = LightmapTable::new(&resources).unwrap();
    let lightmap = |material| {
        let entry = table.add(&LightmapRecord::new(0, 0, Vector4::default(), Vector3::default())).unwrap();
        Arc::new(LightmapBinding::by_material([(material, entry)]))
    };
    let stage = Stage {
        view: ViewLayout::new(&resources).unwrap(),
        lightmaps: [lightmap("c[a]_ONE"), lightmap("Other")],
        pipelines: lines!("pipelines"),
        resources,
    };
    let cases: Vec<Case> = lines!("cases");
    assert!(cases.len() >= 200);
    for (number, case) in cases.iter().enumerate() {
        let run = std::panic::AssertUnwindSafe(|| case.check(&stage));
        if let Err(error) = std::panic::catch_unwind(run) {
            eprintln!("case {number}: {}", case.kind);
            std::panic::resume_unwind(error);
        }
    }
}
