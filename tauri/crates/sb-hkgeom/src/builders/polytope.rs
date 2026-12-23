//! Which edges of a polytope's faces meet, as hknp shapes since 2016 store it: C#'s `PolytopeConnectivity`.

use std::collections::HashMap;

use sb_io::{Error, Result, Vector3};

/// An edge of a face: the one from corner `edge` to the next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FaceEdge {
    pub face: u16,
    pub edge: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connectivity {
    /// An edge that starts at each vertex.
    pub vertex_edges: Vec<FaceEdge>,
    /// The edge on the other side of each edge of each face. One without another side has itself.
    pub face_links: Vec<FaceEdge>,
}

impl Connectivity {
    /// The connectivity of faces, which are given by their first index and number of indices. Vertices that no face
    /// uses, such as those that fill up a group of four, get the edge of the vertex in the same place, or else the
    /// first edge of the first face.
    pub fn new(faces: &[(u16, u8)], indices: &[u8], vertices: &[Vector3]) -> Result<Self> {
        let index = |at: usize| {
            let index = indices.get(at).copied();
            index.ok_or_else(|| Error::invalid_data(format!("A face has index {at} of {}.", indices.len())))
        };
        let mut edges = Vec::new();
        for (face, &(first, count)) in faces.iter().enumerate() {
            let corner = |edge: u8| index(usize::from(first) + usize::from(edge));
            for edge in 0..count {
                let next = if edge + 1 == count { 0 } else { edge + 1 };
                edges.push((corner(edge)?, corner(next)?, FaceEdge { face: face as u16, edge }));
            }
        }

        // Of edges between the same vertices, the last one counts
        let by_ends: HashMap<_, _> = edges.iter().map(|&(a, b, edge)| ((a, b), edge)).collect();
        let face_links = edges.iter().map(|(a, b, edge)| *by_ends.get(&(*b, *a)).unwrap_or(edge)).collect();

        // Only these can have an edge of their own, since indices are bytes
        let mut used = vec![None; vertices.len().min(256)];
        for &(a, _, edge) in &edges {
            if let Some(used @ None) = used.get_mut(usize::from(a)) {
                *used = Some(edge);
            }
        }
        let in_place = |vertex: &Vector3| used.iter().zip(vertices).find(|(edge, v)| edge.is_some() && *v == vertex);
        let vertex_edges = vertices.iter().enumerate().map(|(i, vertex)| {
            let own = used.get(i).copied().flatten();
            own.or_else(|| in_place(vertex).and_then(|(edge, _)| *edge)).unwrap_or_default()
        });
        Ok(Self { vertex_edges: vertex_edges.collect(), face_links })
    }
}
