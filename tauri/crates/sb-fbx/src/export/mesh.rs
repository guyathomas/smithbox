//! Skinned meshes of an exported file.

use super::{numbers, property, Builder};
use crate::interchange::{InterchangeMesh, InterchangeTransform};
use crate::inverse;
use crate::node::{FbxNode, FbxProperty};
use crate::numerics::Matrix4x4;
use sb_io::{Error, Result, Vector3};
use std::collections::BTreeMap;

/// The vertices that a joint moves, with its share of each.
#[derive(Default)]
struct Cluster {
    vertices: Vec<i32>,
    weights: Vec<f64>,
}

impl Builder {
    /// Adds a mesh in a model at the origin, with a skin that has a cluster for each joint that moves some of it. Gives
    /// the number of clusters.
    pub(super) fn add_mesh(
        &mut self,
        mesh: &InterchangeMesh,
        joints: &[i64],
        rest_world: &[Matrix4x4],
    ) -> Result<usize> {
        check_mesh(mesh)?;
        let geometry = self.add_geometry(mesh);
        let model = self.add_model(&mesh.name, "Mesh", InterchangeTransform::IDENTITY, Vec::new());
        self.connect(geometry, model);
        self.connect(model, 0);
        let material = self.material(&mesh.material);
        self.connect(material, model);
        self.pose.push((model, Matrix4x4::IDENTITY));

        let (skin, node) = self.add_object("Deformer", FbxProperty::object_name("", "Deformer"), "Skin");
        node.add_value("Version", 101);
        // The FBX SDK's own spelling
        node.add_value("Link_DeformAcuracy", 50.0);
        self.connect(skin, geometry);

        let clusters = clusters(mesh, joints.len());
        let mirror = self.handedness.matrix();
        for (&joint, cluster) in &clusters {
            let bind = mesh.joint_bind.get(joint).copied().flatten();
            let link = bind.map_or(rest_world[joint], |bind| mirror * bind * mirror);
            self.add_cluster(cluster, link, joints[joint], skin);
        }
        Ok(clusters.len())
    }

    /// Adds the shape of a mesh. The mirror makes the game's clockwise triangles FBX's counterclockwise ones, so the
    /// order of their corners stays.
    fn add_geometry(&mut self, mesh: &InterchangeMesh) -> i64 {
        let handedness = self.handedness;
        let mirrored = |v: Vector3| {
            let v = handedness.mirror_vector(v);
            [v.x, v.y, v.z].map(f64::from)
        };
        let corners: Vec<i32> = mesh.triangles.iter().flatten().map(|&vertex| vertex as i32).collect();
        // The last corner of a polygon is marked by its complement
        let polygons: Vec<i32> =
            mesh.triangles.iter().flat_map(|&[a, b, c]| [a as i32, b as i32, !(c as i32)]).collect();
        let positions: Vec<f64> = mesh.positions.iter().flat_map(|&v| mirrored(v)).collect();
        let normals: Vec<f64> =
            mesh.triangles.iter().flatten().flat_map(|&v| mirrored(mesh.normals[v as usize])).collect();

        let name = FbxProperty::object_name(&mesh.name, "Geometry");
        let (id, geometry) = self.add_object("Geometry", name, "Mesh");
        geometry.add_value("Vertices", positions);
        geometry.add_value("PolygonVertexIndex", polygons);
        geometry.add_value("GeometryVersion", 124);

        let mut layers = vec!["LayerElementNormal"];
        let layer = geometry.add(layer_element("LayerElementNormal", "", "ByPolygonVertex", "Direct"));
        layer.add_value("Normals", normals);
        if let Some(uvs) = &mesh.uvs {
            layers.push("LayerElementUV");
            let layer = geometry.add(layer_element("LayerElementUV", "UVMap", "ByPolygonVertex", "IndexToDirect"));
            let coordinates: Vec<f64> = uvs.iter().flat_map(|uv| [uv.x, uv.y].map(f64::from)).collect();
            layer.add_value("UV", coordinates);
            layer.add_value("UVIndex", corners);
        }
        layers.push("LayerElementMaterial");
        let layer = geometry.add(layer_element("LayerElementMaterial", "", "AllSame", "IndexToDirect"));
        layer.add_value("Materials", vec![0]);

        let layer = geometry.add(FbxNode::new("Layer").with(0));
        layer.add_value("Version", 100);
        for name in layers {
            let element = layer.add(FbxNode::new("LayerElement"));
            element.add_value("Type", name);
            element.add_value("TypedIndex", 0);
        }
        id
    }

    /// The material of this name, which meshes share. It has a colour, but no textures.
    fn material(&mut self, name: &str) -> i64 {
        let name = if name.is_empty() { "Material" } else { name };
        if let Some(&id) = self.materials.get(name) {
            return id;
        }
        let (id, material) = self.add_object("Material", FbxProperty::object_name(name, "Material"), "");
        material.add_value("Version", 102);
        material.add_value("ShadingModel", "phong");
        material.add_value("MultiLayer", 0);
        material.add(FbxNode::new("Properties70")).children =
            vec![property("DiffuseColor", "Color", "", "A").with(0.8).with(0.8).with(0.8)];
        self.materials.insert(name.to_owned(), id);
        id
    }

    /// Adds what a joint moves. `link` is the joint's world matrix when the mesh was bound.
    fn add_cluster(&mut self, cluster: &Cluster, link: Matrix4x4, joint: i64, skin: i64) {
        let (id, node) = self.add_object("Deformer", FbxProperty::object_name("", "SubDeformer"), "Cluster");
        node.add_value("Version", 100);
        node.add(FbxNode::new("UserData").with("").with(""));
        node.add_value("Indexes", cluster.vertices.clone());
        node.add_value("Weights", cluster.weights.clone());
        node.add_value("Transform", numbers(inverse(&link)));
        node.add_value("TransformLink", numbers(link));
        self.connect(id, skin);
        self.connect(joint, id);
    }
}

fn check_mesh(mesh: &InterchangeMesh) -> Result<()> {
    let count = mesh.positions.len();
    let error = |what: &str| Err(Error::invalid_operation(format!("The mesh {} {what}.", mesh.name)));
    let lengths =
        [mesh.normals.len(), mesh.uvs.as_ref().map_or(count, Vec::len), mesh.joints.len(), mesh.weights.len()];
    if lengths.iter().any(|&length| length != count) {
        return error("doesn't have a normal, texture coordinates, joints and weights for each vertex");
    }
    if i32::try_from(count).is_err() || mesh.triangles.iter().flatten().any(|&vertex| vertex as usize >= count) {
        return error("has triangles with vertices that don't exist");
    }
    Ok(())
}

/// What each joint moves, in the order of joints. Vertices may name a joint more than once.
fn clusters(mesh: &InterchangeMesh, joint_count: usize) -> BTreeMap<usize, Cluster> {
    let mut clusters: BTreeMap<usize, Cluster> = BTreeMap::new();
    for (vertex, (joints, weights)) in mesh.joints.iter().zip(&mesh.weights).enumerate() {
        for (&joint, &weight) in joints.iter().zip(weights) {
            let Some(joint) =
                usize::try_from(joint).ok().filter(|&joint| joint < joint_count && (weight > 0.0 || weight.is_nan()))
            else {
                continue;
            };
            let cluster = clusters.entry(joint).or_default();
            cluster.vertices.push(vertex as i32);
            cluster.weights.push(weight.into());
        }
    }
    clusters
}

/// The start of a layer: how its values belong to the corners of polygons.
fn layer_element(kind: &str, name: &str, mapping: &str, reference: &str) -> FbxNode {
    let mut layer = FbxNode::new(kind).with(0);
    layer.add_value("Version", 101);
    layer.add_value("Name", name);
    layer.add_value("MappingInformationType", mapping);
    layer.add_value("ReferenceInformationType", reference);
    layer
}
