//! Each path is allocated before conversion so a rerun reaches the same
//! output model. Older shapes use a target FLVER entry, while ER/NR binders
//! carry over the source's full set of entries.
use super::{
    ernr::{materials::Materials, root},
    game::{leaf, Game},
    geometry,
    manifest::Manifest,
    msb::source::{models, Source},
    objects::replace,
    pair::PortRequest,
    pieces::{sdt, vertex, Pieces},
    stage::Stage,
};
use sb_assets::flver::flver2::Flver2;
use sb_containers::{unwrap_dcx, BinderFile, Bnd4, DcxType};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_io::{SoulsFile, Vector3};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Built {
    pub numbers: BTreeMap<String, String>,
    pub bounds: BTreeMap<String, (Vector3, Vector3)>,
}
pub enum Converter<'a> {
    Legacy(&'a mut Pieces),
    Modern(&'a mut Materials),
}

pub struct Builder<'a> {
    pub request: &'a PortRequest,
    pub folder: &'a str,
    pub input: &'a Game,
    pub output: &'a Game,
    pub manifest: &'a mut Manifest,
    pub stage: &'a mut Stage,
}

fn donor(output: &Game, map: &str) -> Result<(Bnd4, DcxType)> {
    for path in output.pieces(map) {
        if let Some(bytes) = output.original(&path)? {
            return output.decode(&bytes);
        }
    }
    Err(AppError::not_found(format!("No vanilla piece binder for {map}.")))
}

fn path(game: &Game, map: &str, stem: &str) -> String {
    format!("{}{stem}.mapbnd.dcx", game.map_folder(map))
}
fn flver_name(file: &BinderFile) -> Option<&str> {
    file.name.as_deref().filter(|s| s.to_ascii_lowercase().ends_with(".flver"))
}
fn rename(
    name: &str,
    from: &str,
    to: &str,
    source: &str,
    target: &str,
    input: ProjectType,
    output: ProjectType,
) -> String {
    let mut name = replace(name, from, to);
    if output == ProjectType::ER {
        let dir = format!(r"\map\{}\{target}\", &target[..3]);
        name = replace(&name, &format!(r"\map\{}\{source}\", &source[..3]), &dir);
        name = replace(&name, &format!(r"\map\{source}\"), &dir);
    }
    let name = replace(&name, &format!(r"\{source}\"), &format!(r"\{target}\"));
    replace(&name, root(input), root(output))
}

impl Builder<'_> {
    fn loose(&self, model: &str, stem: &str) -> Result<Option<Vec<BinderFile>>> {
        let map = self.folder;
        let file =
            if self.input.kind == ProjectType::DS1R { format!("{model}A{}", &map[1..3]) } else { stem.to_owned() };
        let Some(bytes) = self.input.optional(&format!("{}{file}.flver.dcx", self.input.map_folder(map)))? else {
            return Ok(None);
        };
        let raw = unwrap_dcx(&bytes, &self.input.options)?.0.into_owned();
        Ok(Some(vec![BinderFile::new(
            sb_containers::binder::FileFlags::FLAG1,
            200,
            Some(format!("{stem}.flver")),
            raw,
        )]))
    }

    pub fn pieces(&mut self, cx: &TaskContext, source: &Source, mut converter: Converter<'_>) -> Result<Built> {
        let mut result = Built::default();
        let target = &self.request.target_map;
        let (mut template, compression) = donor(self.output, target)?;
        let sample = std::mem::take(&mut template.files)
            .into_iter()
            .find(|f| flver_name(f).is_some())
            .ok_or_else(|| AppError::invalid("Missing FLVER in the target map piece template."))?;
        let template_name = flver_name(&sample).unwrap_or_default();
        let models = models(&source.pieces);
        for (i, model) in models.iter().enumerate() {
            self.stage.flush();
            cx.progress(i, models.len())?;
            let Some(id) = model
                .strip_prefix('m')
                .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
            else {
                self.stage.warnings.push(format!("Skipped invalid map piece {model}."));
                continue;
            };
            let from = format!("{}_{id}", self.folder);
            let src_path = path(self.input, self.folder, &from);
            let mut files = if let Some(bytes) = self.input.optional(&src_path)? {
                self.input.binder(&bytes)?
            } else if let Some(loose) = self.loose(model, &from)? {
                loose
            } else {
                self.stage.warnings.push(format!("No source binder or loose model for {model}."));
                continue;
            };
            let number = self.manifest.model_number(target, &self.request.source_map, model, |n| {
                self.output.occupied_models.contains(&format!("m{n}"))
                    || self.output.exists(&path(self.output, target, &format!("{target}_{n}")))
            })?;
            let to = format!("{target}_{number}");
            let output_path = path(self.output, target, &to);
            let generated = match &mut converter {
                Converter::Legacy(pieces) => {
                    if pieces.sdt
                        && files
                            .iter()
                            .any(|f| f.name.as_deref().is_some_and(|n| n.to_ascii_lowercase().contains(".hkx")))
                    {
                        self.stage.notes.push(format!("{model}: Sekiro piece physics left out."));
                    }
                    let Some((file, name)) = files.iter().find_map(|f| {
                        let name = flver_name(f)?;
                        (!pieces.sdt || !name.to_ascii_lowercase().ends_with("_s.flver")).then_some((f, name))
                    }) else {
                        self.stage.warnings.push(format!("Missing FLVER in {src_path}."));
                        continue;
                    };
                    let original = pieces.read_source(&file.bytes, false)?;
                    if original.meshes.is_empty() {
                        self.stage.notes.push(format!("{model}: all meshes excluded by conversion rules."));
                        continue;
                    }
                    let mut flver = original.clone();
                    let fixes = pieces.convert(self.manifest, &mut flver, leaf(name), &to, None)?;
                    geometry::normalize(&mut flver);
                    let bytes = flver.to_bytes()?;
                    let back = Flver2::from_bytes(&bytes)?;
                    if pieces.sdt {
                        sdt::check(&original, &back)?
                    } else {
                        vertex::check(&original, &back, &fixes)?
                    }
                    result
                        .bounds
                        .insert(model.clone(), (original.header.bounding_box_min, original.header.bounding_box_max));
                    let renamed = template_name.replace(leaf(template_name), &to);
                    vec![BinderFile::new(sample.flags, sample.id, Some(renamed), bytes)]
                }
                Converter::Modern(materials) => {
                    let mut any = false;
                    for file in &mut files {
                        if flver_name(file).is_some() {
                            let mut flver = Flver2::from_bytes(&file.bytes)?;
                            result
                                .bounds
                                .insert(model.clone(), (flver.header.bounding_box_min, flver.header.bounding_box_max));
                            for node in &mut flver.nodes {
                                node.name = replace(&node.name, &from, &to);
                            }
                            let count = flver.meshes.iter().map(|m| m.vertices.len()).collect::<Vec<_>>();
                            materials.model(self.manifest, &mut flver, false)?;
                            if self.output.kind == ProjectType::ER {
                                geometry::normalize(&mut flver);
                            }
                            file.bytes = flver.to_bytes()?;
                            let back = Flver2::from_bytes(&file.bytes)?;
                            let expected = if self.output.kind == ProjectType::ER { 0x2001A } else { 0x20021 };
                            if back.header.version != expected
                                || !back.meshes.iter().map(|m| m.vertices.len()).eq(count)
                            {
                                return Err(AppError::invalid(format!(
                                    "Incorrect FLVER version or vertex counts in {to}."
                                )));
                            }
                            any = true;
                        }
                        file.name = Some(rename(
                            file.name.as_deref().unwrap_or_default(),
                            &from,
                            &to,
                            self.folder,
                            target,
                            self.input.kind,
                            self.output.kind,
                        ));
                    }
                    if !any {
                        self.stage.warnings.push(format!("Missing FLVER in {src_path}."));
                        continue;
                    }
                    files
                }
            };
            template.files = generated;
            let bytes = self.output.pack(cx, template.to_bytes()?, compression)?;
            let (back, _) = self.output.decode::<Bnd4>(&bytes)?;
            if back.files.len() != template.files.len()
                || back.files.iter().zip(&template.files).any(|(a, b)| a.name != b.name || a.bytes != b.bytes)
            {
                return Err(AppError::invalid(format!("Incorrect readback of {output_path}.")));
            }
            self.stage.put(self.output, &output_path, bytes)?;
            result.numbers.insert(model.clone(), number);
        }
        self.stage.notes.push(format!("{} of {} map piece models ported.", result.numbers.len(), models.len()));
        Ok(result)
    }
}

#[cfg(test)]
#[test]
fn retargets_both_long_and_short_source_folders() {
    use ProjectType::*;
    for sub in [r"m11\", ""] {
        let path = format!(r"{}\map\{sub}m11_00_00_00\m11_00_00_00_123456.flver", root(DB_NT));
        let name =
            rename(&path, "m11_00_00_00_123456", "m12_00_00_00_900000", "m11_00_00_00", "m12_00_00_00", DB_NT, ER);
        assert_eq!(name, r"N:\GR\data\INTERROOT_win64\map\m12\m12_00_00_00\m12_00_00_00_900000.flver");
    }
}
