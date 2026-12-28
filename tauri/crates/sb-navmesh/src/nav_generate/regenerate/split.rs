//! Split an already generated mesh by model ID. A shared edge across two labels becomes a directed cut
//! on each side. These become NVA connectors only after the final model slots are known.

use super::{Cut, SetReport};
use crate::nav_model::{mesh::edges_of, EditError, EditResult, NO_FACE};
use crate::nav_rules::{
    bounds,
    user_edges::{self, MeshState, UserLink},
};
use indexmap::IndexMap;
use sb_hkgeom::nav::{Aabb, NavEdge, NavFace, NavMesh};
use std::collections::HashMap;

fn vertex(mesh: &mut NavMesh, indices: &mut HashMap<i32, i32>, whole: &NavMesh, index: i32) -> i32 {
    *indices.entry(index).or_insert_with(|| {
        mesh.vertices.push(whole.vertices[index as usize]);
        (mesh.vertices.len() - 1) as i32
    })
}

pub(super) fn run(
    whole: &NavMesh,
    labels: &[i32],
    links: &[UserLink],
    report: &mut SetReport,
) -> EditResult<(IndexMap<i32, NavMesh>, Vec<Cut>)> {
    let mut groups = IndexMap::new();
    for (f, &model) in labels.iter().enumerate() {
        if model >= 0 {
            groups.entry(model).or_insert_with(Vec::new).push(f)
        }
    }
    let mut new_face = vec![0; whole.faces.len()];
    let mut new_edge = vec![0; whole.edges.len()];
    for faces in groups.values() {
        let mut edge = 0;
        for (i, &f) in faces.iter().enumerate() {
            new_face[f] = i;
            for k in edges_of(&whole.faces[f]) {
                new_edge[k as usize] = edge;
                edge += 1;
            }
        }
    }
    let mut own: HashMap<i32, Vec<UserLink>> = HashMap::new();
    for link in links {
        let (from, to) = (labels[link.from_face], labels[link.to_face]);
        if from < 0 || to < 0 {
            continue;
        }
        if from == to {
            own.entry(from).or_default().push(UserLink {
                from_face: new_face[link.from_face],
                to_face: new_face[link.to_face],
                ..*link
            });
        } else {
            report.links_across_models += 1
        }
    }
    let mut cuts = Vec::new();
    let mut models = IndexMap::new();
    for (model, faces) in groups {
        let mut mesh = NavMesh {
            face_data_striding: 1,
            edge_data_striding: 1,
            flags: whole.flags,
            erosion_radius: whole.erosion_radius,
            user_data: whole.user_data,
            ..Default::default()
        };
        let mut vertices = HashMap::new();
        for f in faces {
            let face = &whole.faces[f];
            mesh.faces.push(NavFace {
                start_edge_index: mesh.edges.len() as i32,
                start_user_edge_index: -1,
                num_user_edges: 0,
                ..face.clone()
            });
            mesh.face_data.push(whole.face_data[f * whole.face_data_striding as usize]);
            for k in edges_of(face) {
                let e = k as usize;
                let edge = &whole.edges[e];
                let (mut opposite_face, mut opposite_edge) = (NO_FACE, NO_FACE);
                let other = edge.opposite_face as usize;
                if other < whole.faces.len() {
                    let other_edge = new_edge[edge.opposite_edge as usize];
                    if labels[other] == model {
                        opposite_face = new_face[other] as u32;
                        opposite_edge = other_edge as u32;
                    } else if labels[other] >= 0 {
                        cuts.push(Cut {
                            model_a: model,
                            face_a: new_face[f],
                            edge_a: new_edge[e],
                            model_b: labels[other],
                            face_b: new_face[other],
                            edge_b: other_edge,
                        });
                    }
                }
                let a = vertex(&mut mesh, &mut vertices, whole, edge.a);
                let b = vertex(&mut mesh, &mut vertices, whole, edge.b);
                mesh.edges.push(NavEdge {
                    a,
                    b,
                    opposite_face,
                    opposite_edge,
                    flags: edge.flags,
                    user_edge_cost: edge.user_edge_cost,
                    ..Default::default()
                });
                mesh.edge_data.push(whole.edge_data[e * whole.edge_data_striding as usize]);
            }
        }
        let (lo, hi) = bounds(mesh.vertices.iter().map(|v| v.xyz()));
        mesh.aabb = Aabb { min: lo.extend(whole.aabb.min.w), max: hi.extend(whole.aabb.max.w) };
        if let Some(part) = own.get(&model) {
            let mut state = MeshState { mesh, caches: Vec::new() };
            match user_edges::add_all(&mut state, part) {
                Ok(_) => report.links += part.len(),
                Err(EditError::Refused(reason)) => {
                    report.link_errors.push(format!("{model}: {reason} ({} links)", part.len()))
                }
                Err(error) => return Err(error),
            }
            mesh = state.mesh;
        }
        models.insert(model, mesh);
    }
    report.cut_edges = cuts.len();
    report.models = models.len();
    Ok((models, cuts))
}
