//! Reads a scene from a document.

use super::properties::{first_number, read_properties};
use super::{
    CurveNode, CurveNodesByProperty, FbxAnimationStack, FbxAxes, FbxAxis, FbxCurve, FbxModel, FbxProperties,
    FbxPropertyValue, FbxScene,
};
use crate::document::FbxDocument;
use crate::node::{FbxNode, FbxProperty};
use indexmap::IndexMap;
use sb_io::{Error, Matrix4x4, Result, Vector4};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

impl FbxScene {
    /// Reads a binary or an ASCII file.
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        Self::read(&FbxDocument::from_bytes(data)?)
    }

    /// Reads a document of version 7.
    pub fn read(document: &FbxDocument) -> Result<Self> {
        let version = document.version;
        if version < 7000 {
            return Err(Error::unsupported(format!(
                "FBX {}.{} files aren't supported: save the file as FBX 7 (2011 or later)",
                version / 1000,
                version / 100 % 10
            )));
        }
        let header = document.find("FBXHeaderExtension");
        let creator = document.find("Creator").and_then(|n| n.properties.first());
        let creator = creator.or_else(|| header?.child_value("Creator"));
        let comment = header.and_then(|h| h.child("SceneInfo")?.child("MetaData")?.child_value("Comment"));
        let text = |value: Option<&FbxProperty>| value.map(|v| v.as_text().into_owned()).unwrap_or_default();

        let mut scene = Self { version, creator: text(creator), comment: text(comment), ..Self::default() };
        scene.read_global_settings(document.find("GlobalSettings"));

        let objects = document.find("Objects").ok_or_else(|| Error::invalid_data("The FBX file has no Objects."))?;
        let objects = Objects::read(objects, &model_template(document), &mut scene)?;
        let connections: Vec<Connection> = document
            .find("Connections")
            .into_iter()
            .flat_map(|n| n.children_named("C"))
            .filter_map(Connection::read)
            .collect();
        scene.connect(objects, &connections);

        scene.other_inherit_types =
            scene.models.values().filter(|m| m.properties.number("InheritType", 1.0) as i32 != 1).count();
        scene.parents_first = scene.sort_parents_first()?;
        Ok(scene)
    }

    fn read_global_settings(&mut self, settings: Option<&FbxNode>) {
        let properties = settings.map(read_properties).unwrap_or_default();
        let number = |name: &str| first_number(properties.get(name));
        let integer = |name: &str, default| number(name).map_or(default, |v| v as i32);
        let axis = |name: &str, default: FbxAxis| FbxAxis {
            axis: integer(name, default.axis),
            sign: integer(&format!("{name}Sign"), default.sign),
        };

        let default = FbxAxes::default();
        self.axes = FbxAxes {
            up: axis("UpAxis", default.up),
            front: axis("FrontAxis", default.front),
            coord: axis("CoordAxis", default.coord),
        };
        self.unit_scale_factor = match number("UnitScaleFactor") {
            Some(factor) if factor <= 0.0 => 1.0,
            factor => factor.unwrap_or(1.0),
        };
        self.frame_rate = match integer("TimeMode", 0) {
            1 => 120.0,
            2 => 100.0,
            3 => 60.0,
            4 => 50.0,
            5 => 48.0,
            6 | 7 => 30.0,
            8 | 9 => 29.97,
            10 => 25.0,
            11 | 13 => 24.0,
            12 => 1000.0,
            15 => 96.0,
            16 => 72.0,
            17 => 59.94,
            _ => number("CustomFrameRate").filter(|&rate| rate > 0.0).unwrap_or(30.0),
        };
    }

    fn connect(&mut self, objects: Objects, connections: &[Connection]) {
        let Objects { mut curve_nodes, curves, layers, clusters } = objects;
        let mut stacks = HashMap::new();
        for (index, stack) in self.stacks.iter().enumerate() {
            stacks.entry(stack.id).or_insert(index);
        }
        let mut nodes_of_layers: HashMap<i64, Vec<usize>> = HashMap::new();

        for connection in connections {
            let &Connection { ref kind, child, parent, ref property } = connection;
            if let Some(model) = self.models.get_index_of(&child) {
                if kind == "OO" {
                    self.attach(model, parent);
                }
            } else if let Some((curve, node)) = curves.get_index_of(&child).zip(curve_nodes.get_mut(&parent)) {
                if let Some(axis) = curve_axis(property) {
                    node.curves[axis] = Some(curve);
                }
            } else if let Some((index, _, node)) = curve_nodes.get_full_mut(&child) {
                match self.models.get_index_of(&parent) {
                    Some(model) if kind == "OP" => {
                        node.model = Some(model);
                        node.property.clone_from(property);
                    }
                    _ if layers.contains(&parent) => nodes_of_layers.entry(parent).or_default().push(index),
                    _ => {}
                }
            } else if let Some(&stack) = stacks.get(&parent).filter(|_| layers.contains(&child)) {
                self.stacks[stack].layers.push(child);
            }
        }

        // The joint of a skin's cluster is the child of the cluster, which has the joint's bind pose
        for Connection { child, parent, .. } in connections {
            if let Some(link) = clusters.get(parent).filter(|_| self.models.contains_key(child)) {
                self.bind_pose.entry(*child).or_insert(*link);
            }
        }

        self.curve_nodes = curve_nodes.into_values().collect();
        self.curves = curves;
        self.give_curve_nodes_to_stacks(nodes_of_layers);
    }

    /// Gives each take the curve nodes of its first layer, and counts those that are only on others.
    fn give_curve_nodes_to_stacks(&mut self, mut nodes_of_layers: HashMap<i64, Vec<usize>>) {
        // Later nodes replace earlier ones that drive the same property
        nodes_of_layers.values_mut().for_each(|nodes| nodes.sort_unstable());
        let mut driven = HashMap::new();
        for stack in &mut self.stacks {
            let Some((&base_layer, other_layers)) = stack.layers.split_first() else {
                continue;
            };
            let nodes_of = |layer: &i64| nodes_of_layers.get(layer).map_or(&[][..], Vec::as_slice);
            let base = nodes_of(&base_layer);
            let of_base = driven.entry(base_layer).or_insert_with(|| Arc::new(driven_by(base, &self.curve_nodes)));
            stack.base = of_base.clone();

            let mut others: HashSet<usize> = other_layers.iter().flat_map(nodes_of).copied().collect();
            others.retain(|index| self.curve_nodes[*index].model.is_some() && base.binary_search(index).is_err());
            stack.curve_nodes_on_other_layers = others.len();
            if stack.stop <= stack.start {
                stack.take_span_of_keys(&self.curve_nodes, &self.curves);
            }
        }
    }

    /// Makes a model the child of another, unless it has a parent already.
    fn attach(&mut self, model: usize, parent: i64) {
        let Some(parent) = self.models.get_index_of(&parent).filter(|&parent| parent != model) else {
            return;
        };
        let child = &mut self.models[model];
        if child.parent.is_none() {
            child.parent = Some(parent);
            self.models[parent].children.push(model);
        }
    }

    /// The indices of all models, each after its parent. Fails if a model is its own ancestor.
    fn sort_parents_first(&self) -> Result<Vec<usize>> {
        let mut order: Vec<usize> = (0..self.models.len()).filter(|&m| self.models[m].parent.is_none()).collect();
        let mut done = 0;
        while let Some(&model) = order.get(done) {
            order.extend(&self.models[model].children);
            done += 1;
        }
        if order.len() < self.models.len() {
            return Err(Error::invalid_data("The FBX file has models that are their own ancestors."));
        }
        Ok(order)
    }
}

/// The curve nodes with these indices by the model and the property that they drive.
fn driven_by(indices: &[usize], nodes: &[CurveNode]) -> CurveNodesByProperty {
    let mut driven = CurveNodesByProperty::new();
    for &index in indices {
        if let CurveNode { model: Some(model), property, .. } = &nodes[index] {
            driven.entry(*model).or_default().insert(property.clone(), index);
        }
    }
    driven
}

impl FbxAnimationStack {
    /// For a take that doesn't say when it starts and ends.
    fn take_span_of_keys(&mut self, nodes: &[CurveNode], curves: &IndexMap<i64, FbxCurve>) {
        let nodes = self.base.values().flat_map(HashMap::values).map(|&index| &nodes[index]);
        let curves = nodes.flat_map(|node| node.curves.iter().flatten()).map(|&index| &curves[index]);
        let times = curves.filter_map(|curve| Some([curve.keys.first()?.time, curve.keys.last()?.time]));
        let times: Vec<i64> = times.flatten().collect();
        if let (Some(&start), Some(&stop)) = (times.iter().min(), times.iter().max()) {
            (self.start, self.stop) = (start, stop);
        }
    }
}

/// A `C: "OO", child, parent` or `C: "OP", child, parent, property`.
struct Connection {
    kind: String,
    child: i64,
    parent: i64,
    property: String,
}

impl Connection {
    fn read(node: &FbxNode) -> Option<Self> {
        let [kind, child, parent, rest @ ..] = &node.properties[..] else {
            return None;
        };
        Some(Self {
            kind: kind.as_text().into_owned(),
            child: child.as_i64()?,
            parent: parent.as_i64()?,
            property: rest.first().map(|p| p.as_text().into_owned()).unwrap_or_default(),
        })
    }
}

/// The objects that are of use only together with the connections, by id.
#[derive(Default)]
struct Objects {
    curve_nodes: IndexMap<i64, CurveNode>,
    curves: IndexMap<i64, FbxCurve>,
    layers: HashSet<i64>,
    /// The bind poses of the joints of skins.
    clusters: HashMap<i64, Matrix4x4>,
}

impl Objects {
    /// Models, takes and bind poses go to the scene.
    fn read(node: &FbxNode, template: &Arc<IndexMap<String, FbxPropertyValue>>, scene: &mut FbxScene) -> Result<Self> {
        let mut objects = Self::default();
        for object in &node.children {
            let Some(id) = object.properties.first().and_then(FbxProperty::as_i64) else {
                continue;
            };
            let name = || object.properties.get(1).map(FbxProperty::as_object_name).unwrap_or_default();
            let kind = || object.properties.get(2).map(|p| p.as_text().into_owned()).unwrap_or_default();
            match &*object.name {
                "Model" => {
                    let properties = FbxProperties::read(object, template);
                    let model = FbxModel { name: name(), kind: kind(), properties, ..FbxModel::default() };
                    scene.models.insert(id, model);
                }
                "AnimationStack" => {
                    let properties = read_properties(object);
                    let time = |name| first_number(properties.get(name)).unwrap_or(0.0) as i64;
                    let (start, stop) = (time("LocalStart"), time("LocalStop"));
                    scene.stacks.push(FbxAnimationStack { id, name: name(), start, stop, ..Default::default() });
                }
                "AnimationLayer" => {
                    objects.layers.insert(id);
                }
                "AnimationCurveNode" => {
                    objects.curve_nodes.insert(id, read_curve_node(object));
                }
                "AnimationCurve" => {
                    objects.curves.insert(id, FbxCurve::read(object)?);
                }
                "Pose" => read_bind_pose(object, &mut scene.bind_pose)?,
                "Deformer" if kind() == "Cluster" => {
                    if let Some(link) = object.child("TransformLink") {
                        objects.clusters.insert(id, read_matrix(link));
                    }
                }
                _ => {}
            }
        }
        Ok(objects)
    }
}

fn read_curve_node(object: &FbxNode) -> CurveNode {
    let mut node = CurveNode::default();
    for (name, value) in &read_properties(object) {
        if let Some((axis, &default)) = curve_axis(name).zip(value.numbers.first()) {
            node.defaults[axis] = Some(default);
        }
    }
    node
}

fn curve_axis(property: &str) -> Option<usize> {
    ["d|X", "d|Y", "d|Z"].iter().position(|&name| name == property)
}

fn read_bind_pose(object: &FbxNode, bind_pose: &mut HashMap<i64, Matrix4x4>) -> Result<()> {
    if object.child_value("Type").is_none_or(|kind| kind.as_text() != "BindPose") {
        return Ok(());
    }
    for node in object.children_named("PoseNode") {
        if let Some((id, matrix)) = node.child_value("Node").zip(node.child("Matrix")) {
            let id = id.as_i64().ok_or_else(|| Error::invalid_data("A node of an FBX bind pose has no number."))?;
            bind_pose.insert(id, read_matrix(matrix));
        }
    }
    Ok(())
}

/// The matrix of 16 numbers, row by row. Fewer give the identity.
fn read_matrix(node: &FbxNode) -> Matrix4x4 {
    let numbers = node.doubles();
    match numbers.first_chunk::<16>() {
        Some(numbers) => {
            let (rows, _) = numbers.as_chunks::<4>();
            let row = |i: usize| {
                let [x, y, z, w] = rows[i].map(|v| v as f32);
                Vector4::new(x, y, z, w)
            };
            Matrix4x4::from_rows([row(0), row(1), row(2), row(3)])
        }
        None => Matrix4x4::IDENTITY,
    }
}

/// The properties that models have unless they say otherwise.
fn model_template(document: &FbxDocument) -> Arc<IndexMap<String, FbxPropertyValue>> {
    let is_named = |node: &FbxNode, name| node.properties.first().is_some_and(|p| p.as_text() == name);
    let types = document.find("Definitions").into_iter().flat_map(|n| n.children_named("ObjectType"));
    let templates = types.filter(|n| is_named(n, "Model")).flat_map(|n| n.children_named("PropertyTemplate"));
    let last = templates.filter(|n| is_named(n, "FbxNode")).last();
    Arc::new(last.map(read_properties).unwrap_or_default())
}
