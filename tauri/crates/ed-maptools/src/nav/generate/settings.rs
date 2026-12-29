//! Shared controls for one generated model and whole-map regeneration. Borders come from the
//! neighbouring navigation files and are never accepted from the page.

use super::super::data::Game;
use sb_contract::{AppError, Result};
use sb_navmesh::{
    nav_generate::{ngp, regenerate},
    nav_model::{NavFaceShape, NavGenParameters},
    nav_ngp, nav_nvm,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

// List editable numeric settings once, with the same valid slider ranges as the tool.
macro_rules! parameters {
    ($($name:ident : $ty:ty = $min:literal ..= $max:literal,)+) => {
        #[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
        #[serde(rename_all="camelCase")]
        pub struct Parameters {
            $(pub $name: $ty,)+
            pub snap_to_collision:bool,
            pub triangular: bool,
            pub simplify:bool,
            pub triangles_only:bool,
            pub links:bool,
        }

        impl From<NavGenParameters> for Parameters {
            fn from(p: NavGenParameters) -> Self {
                Self {
                    $($name: p.$name,)+
                    snap_to_collision:p.snap_to_collision,
                    triangular: p.shape == NavFaceShape::Triangles,
                    simplify:p.simplify,
                    triangles_only:p.triangles_only,
                    links:p.links,
                }
            }
        }

        impl Parameters {
            pub fn get(&self)->Result<NavGenParameters>{
                $(if !($min..=$max).contains(&self.$name){
                    return Err(AppError::invalid(concat!("Invalid navigation generation setting ", stringify!($name))));
                })+
                let mut p = NavGenParameters {
                    $($name: self.$name,)+
                    snap_to_collision:self.snap_to_collision,
                    shape: if self.triangular { NavFaceShape::Triangles } else { NavFaceShape::Tiles },
                    simplify:self.simplify,
                    triangles_only:self.triangles_only,
                    links:self.links,
                    borders:Vec::new(),
                };
                for (v,threshold) in [
                    (&mut p.face_size, 0.25),(&mut p.spill,0.01),(&mut p.contour_error,0.01),
                    (&mut p.jump_height,0.05),(&mut p.triangle_edge,0.5),
                ] {
                    if *v < threshold { *v=0. }
                }
                Ok(p)
            }
        }
    };
}

parameters! {
    cell_size:f32 = 0.1 ..= 1.,
    cell_height:f32 = 0.02 ..= 0.5,
    max_slope:f32 = 5. ..= 89.,
    agent_height:f32 = 0.5 ..= 8.,
    agent_radius:f32 = 0. ..= 2.,
    max_climb:f32 = 0. ..= 3.,
    min_region_area:f32 = 0. ..= 50.,
    merge_region_area:f32 = 0. ..= 200.,
    max_edge_length:f32 = 0. ..= 30.,
    max_edge_error:f32 = 0.1 ..= 3.,
    max_vertices_per_face:i32 = 3 ..= 6,
    face_size:f32 = 0. ..= 10.,
    triangle_edge:f32 = 0. ..= 30.,
    contour_error:f32 = 0. ..= 1.,
    contour_min_edge:f32 = 0.1 ..= 4.,
    simplify_error:f32 = 0.02 ..= 1.,
    spill:f32 = 0. ..= 1.,
    jump_height:f32 = 0. ..= 5.,
    fall_height:f32 = 0. ..= 25.,
    link_reach:f32 = 0.5 ..= 12.,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenerateOptions {
    pub n: Parameters,
    pub o: Parameters,
    pub show_blockers: bool,
    pub bake_runtime_cuts: bool,
    pub name_after_collision: bool,
    pub high: bool,
    pub seed_from_current: bool,
    pub keep_models: bool,
    pub keep_face_data: bool,
    pub derive_face_data: bool,
    pub skip_runtime_cuts: bool,
    pub stitch_neighbours: bool,
    pub regen_links_n: bool,
    pub regen_links_o: bool,
    pub keep_links: bool,
    pub related_tiles: bool,
    pub snap_borders: bool,
    pub current_face_height: f32,
    pub ladders: bool,
    pub seed_new: bool,
    pub mark_steep: bool,
    pub steep_slope: f32,
}

impl GenerateOptions {
    pub fn new(game: Game) -> Self {
        let n = match game {
            Game::Ngp => nav_ngp::default_parameters(),
            Game::Nvm => nav_nvm::default_parameters(),
            _ => NavGenParameters::default_n(),
        };
        let r = regenerate::Input::default();
        let g = ngp::Input::default();
        Self {
            n: n.into(),
            o: NavGenParameters::default_o().into(),
            show_blockers: true,
            bake_runtime_cuts: false,
            name_after_collision: true,
            high: false,
            seed_from_current: r.seed_from_current,
            keep_models: r.keep_models,
            keep_face_data: r.keep_face_data,
            derive_face_data: r.derive_face_data,
            skip_runtime_cuts: true,
            stitch_neighbours: r.stitch_neighbours,
            regen_links_n: r.n.links,
            regen_links_o: r.o.links,
            keep_links: r.keep_links,
            related_tiles: true,
            snap_borders: r.snap_borders,
            current_face_height: r.current_face_height,
            ladders: true,
            seed_new: true,
            mark_steep: g.mark_steep,
            steep_slope: g.steep_slope,
        }
    }

    pub fn check(&self) -> Result<()> {
        self.n.get()?;
        self.o.get()?;
        if !(0.25..=10.).contains(&self.current_face_height) || !(20.0..=89.).contains(&self.steep_slope) {
            return Err(AppError::invalid("Invalid navigation height or slope"));
        }
        Ok(())
    }
}
