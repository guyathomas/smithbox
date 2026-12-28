use std::sync::Arc;

use ed_preview::{
    composition::{Appearance, Characters, FaceGenFiles, FacePart, FieldRow, Outfit, Overrides, Sex},
    wardrobe::{self, Dependencies},
};
use sb_contract::{AppError, Project, Result};
use sb_facegen::solver::Side;
use sb_settings::Settings;

use super::{colors::Colors, texture::Recipe, FacePicture};
use crate::facegen_core::{FaceParams, FaceView};

#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    pub appearance: Appearance,
    pub fields: Vec<FacePart>,
    pub texturing: bool,
    masks: bool,
    equipment: Dependencies,
}

pub struct Snapshot {
    pub key: Key,
    pub bundle: Arc<FaceGenFiles>,
    pub shape: Option<Vec<f32>>,
    pub colors: Colors,
    pub texture: Option<Recipe>,
    pub picture: FacePicture,
}

impl Snapshot {
    pub fn of(project: &Project) -> Result<Option<Self>> {
        let view = project.parts.get::<FaceView>()?;
        let params = FaceParams::of(project)?;
        let Some(face) = view.shown(&params) else { return Ok(None) };
        let (doc, index) = params.find(face.row)?;
        let row =
            FieldRow::new(doc.param(), index).ok_or_else(|| AppError::not_found("This face is no longer available"))?;
        let settings = project.shared.get::<Settings>();
        let body = settings.face_gen_editor.FaceGenEditor_Body;
        let sex = match body {
            1 => Sex::Male,
            2 => Sex::Female,
            _ => params.sex_of(doc, face.id),
        };
        let characters = Characters::of(project)?;
        let faces = &params.faces;
        let fields = faces.parts(row, sex);
        let mut models = Vec::new();
        for model in fields.iter().flat_map(|f| [f.body.as_deref(), f.model.as_deref()]).flatten() {
            if !models.contains(&model) {
                models.push(model)
            }
        }
        let choices = view.outfit();
        let worn = (!choices.is_bare()).then(|| choices.resolve(&characters, Some(sex)));
        let appearance = characters.with_parts(sex, models, worn.as_ref().map_or(Outfit::Bare, Outfit::Wears));
        let equipment = Dependencies::of(project, worn.is_some(), false);
        let mut docs = vec![doc.id];
        if body != 1 && body != 2 {
            docs.extend(params.sources().iter().map(|d| d.id))
        }
        if let Some(ranges) = characters.param("FaceRangeParam") {
            docs.push(ranges.id)
        }
        docs.extend(equipment.docs());
        docs.sort_unstable();
        docs.dedup();
        let picture = FacePicture {
            selected: Some(face.row),
            female: sex == Sex::Female,
            docs,
            choices,
            parts: wardrobe::describe(project, &appearance)?,
            ..Default::default()
        };
        let overrides = Overrides::default();
        let mut shape = faces.coefficients(row, Side::Shape, &overrides);
        if !settings.face_gen_editor.FaceGenEditor_Apply_Shape {
            if let Some(shape) = &mut shape {
                shape.fill(0.)
            }
        }
        let texture = faces.sliders().and_then(|t| {
            Some(Recipe {
                base: t.texture_base.clone()?,
                coefficients: faces.coefficients(row, Side::Texture, &overrides)?,
            })
        });
        Ok(Some(Self {
            key: Key {
                appearance,
                fields,
                equipment,
                texturing: settings.viewport.Viewport_Enable_Texturing,
                masks: settings.viewport.Viewport_Enable_Model_Masks,
            },
            bundle: faces.facegen().clone(),
            colors: Colors::new(faces, row),
            shape,
            texture,
            picture,
        }))
    }
}
