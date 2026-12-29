//! Run rotation and the interchange formats read by the image-comparison tools.
use chrono::Local;
use sb_contract::{AppError, InFile, Result};
use sb_render::capture::{Captured, MaterialOracleImages, SnapshotPixels};
use sb_settings::ViewportSettings;
use serde::Serialize;
use serde_json::json;
use ts_rs::TS;

use super::{files::Folder, sets::SnapshotPlan};

#[derive(Serialize, TS)]
#[serde(rename_all = "PascalCase")]
pub struct SnapshotResult {
    pub container: String,
    pub model: Option<String>,
    pub image: String,
    pub outcome: String,
    pub dirty: bool,
}

#[derive(Serialize, TS)]
pub struct SnapshotReport {
    pub folder: String,
    pub results: Vec<SnapshotResult>,
}

fn timestamp() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn save_json(folder: &Folder, name: &str, value: serde_json::Value) -> Result<()> {
    let data = serde_json::to_vec_pretty(&value).in_file(folder.path.join(name))?;
    folder.save(name, &data)
}

pub(super) struct Run<'a> {
    plan: &'a SnapshotPlan,
    started: String,
    root: Folder,
    output: Folder,
}

impl<'a> Run<'a> {
    pub fn begin(root: Folder, plan: &'a SnapshotPlan) -> Result<Self> {
        let output = root.current(&plan.game, plan.oracle)?;
        Ok(Self { plan, started: timestamp(), root, output })
    }

    pub fn save(&self, index: usize, model: &str, meshes: &[usize], capture: Captured) -> Result<()> {
        let entry = &self.plan.entries[index];
        if self.plan.oracle {
            let images = capture.material.ok_or_else(|| AppError::internal("Material capture returned no data."))?;
            // Publish only a complete set. Never leave a previous completion
            // marker next to partly overwritten texture channels.
            self.output.material(&self.root, &self.plan.game, &entry.output, |staging| {
                material(staging, &images)?;
                save_json(
                    staging,
                    "smithbox.json",
                    json!({
                        "Game": self.plan.game,
                        "Container": entry.container,
                        "Model": model,
                        "Material": entry.material,
                        "Meshes": meshes,
                        "Width": images.width,
                        "Height": images.height,
                        "Layout": "color: albedo rgb + metallic; surface: normal * 0.5 + 0.5 + gloss; indirect.x: coverage; glow: emissive",
                        "Captured": timestamp(),
                    }),
                )
            })
        } else {
            let mut pixels = capture.pixels;
            for pixel in pixels.rgba.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
            self.output.save(&entry.output, &pixels.png()?)
        }
    }

    pub fn finish(
        self,
        results: Vec<SnapshotResult>,
        complete: bool,
        viewport: &ViewportSettings,
    ) -> Result<SnapshotReport> {
        let plan = self.plan;
        if !plan.oracle {
            save_json(
                &self.output,
                "manifest.json",
                json!({
                    "Game": plan.game,
                    "Started": self.started,
                    "Finished": timestamp(),
                    "Complete": complete,
                    "SmithboxVersion": env!("CARGO_PKG_VERSION"),
                    "Width": plan.size[0],
                    "Height": plan.size[1],
                    "Yaw": plan.yaw,
                    "Pitch": plan.pitch,
                    "Fov": plan.fov,
                    "Time": plan.time,
                    "Settings": {
                        "RenderMode": if plan.render_mode == 1 {"Game"} else {"Editor"},
                        "Texturing": if viewport.Viewport_Texturing_Mode == 1 {"Normal"} else {"Diffuse"},
                        "PostEffects": viewport.Viewport_Post_Effects,
                        "AutoExposure": viewport.Viewport_Post_Auto_Exposure,
                        "Bloom": viewport.Viewport_Post_Bloom,
                        "Glow": viewport.Viewport_Post_Glow,
                        "Fxaa": viewport.Viewport_Post_Fxaa,
                        "Ssao": viewport.Viewport_Post_Ssao,
                        "Ssr": viewport.Viewport_Post_Ssr,
                        "ColorGrading": viewport.Viewport_Post_Color_Grading,
                        "ToneCorrection": viewport.Viewport_Post_Tone_Correction,
                        "MaterialAnimation": viewport.Viewport_Enable_Material_Animation,
                    },
                    "Results": results,
                }),
            )?;
        }
        Ok(SnapshotReport { folder: self.output.path.display().to_string(), results })
    }
}

fn byte(value: f32, srgb: bool) -> u8 {
    let v = if value.is_finite() { value.clamp(0., 1.) } else { 0. };
    let v = if !srgb {
        v
    } else if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (v * 255.).round_ties_even() as u8
}

fn material(path: &Folder, images: &MaterialOracleImages) -> Result<()> {
    let width = images.width;
    let height = images.height;
    let row = width as usize * 4;
    let length = height as usize * row;
    if length == 0 {
        return Err(AppError::internal("Empty material capture."));
    }
    // Screen coordinates start at the top. Each file starts on the V=0 side.
    for (name, plane) in
        [("color", &images.color), ("surface", &images.surface), ("indirect", &images.indirect), ("glow", &images.glow)]
    {
        if plane.len() != length {
            return Err(AppError::internal("Material capture size mismatch."));
        }
        let mut bytes = Vec::with_capacity(length * 4);
        for pixel in plane.chunks_exact(row).rev().flatten() {
            bytes.extend_from_slice(&pixel.to_le_bytes());
        }
        path.save(&format!("{name}.f32"), &bytes)?;
    }
    for (name, plane, channels, srgb) in [
        ("albedo", &images.color, [0, 1, 2], true),
        ("metallic", &images.color, [3; 3], false),
        ("normal", &images.surface, [0, 1, 2], false),
        ("gloss", &images.surface, [3; 3], false),
        ("emissive", &images.glow, [0, 1, 2], true),
        ("coverage", &images.indirect, [0; 3], false),
    ] {
        let mut rgba = Vec::with_capacity(length);
        for row in plane.chunks_exact(row).rev() {
            for pixel in row.as_chunks::<4>().0 {
                rgba.extend(channels.map(|i| byte(pixel[i], srgb)));
                rgba.push(255);
            }
        }
        let image = SnapshotPixels { width, height, rgba };
        path.save(&format!("{name}.png"), &image.png()?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channels_use_srgb_only_for_albedo_and_glow() {
        assert_eq!(byte(f32::INFINITY, true), 0);
        assert_eq!(byte(f32::NAN, false), 0);
        assert_eq!(byte(0.5, true), 188);
        assert_eq!(byte(0.5, false), 128);
        assert_eq!(byte(0.003, true), 10);
        assert_eq!(byte(-1., false), 0);
        assert_eq!(byte(2., true), 255);
    }
}
