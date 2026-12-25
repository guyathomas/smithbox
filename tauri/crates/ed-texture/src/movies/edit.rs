//! The edits of movies (`MovieView.cs`, `MovieActions.cs`). A definition or an instance in a sprite is shared: an edit of it
//! changes every use.

use std::collections::BTreeSet;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_gfx::{PlaceObject, Tag, TagBody, TextAlign, TWIPS_PER_PIXEL};
use sb_io::Color;
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::bank::MovieBank;
use super::movie::{gone, Movie};
use super::scene::{build, find, unproject, Matrix, MovieFrames, Node, Tracks};

/// What a step does to one movie.
#[derive(Debug, Clone)]
pub enum MovieChange {
    /// Tags get other bodies.
    Bodies(Vec<(u32, TagBody)>),
    /// Timelines get other tags. `new` are those that no timeline had, and the first of them has the number `first`.
    Timelines { timelines: Vec<(u32, Vec<u32>)>, first: u32, new: Vec<Tag> },
}

impl MovieChange {
    /// Makes the change and becomes the one that takes it back. After an error nothing has happened.
    pub fn flip(&mut self, movie: &mut Movie) -> Result<()> {
        match self {
            Self::Bodies(bodies) => {
                if bodies.iter().any(|(number, _)| movie.find(*number).is_none()) {
                    return Err(gone());
                }
                bodies.iter_mut().try_for_each(|(number, body)| movie.swap_body(*number, body))
            }
            Self::Timelines { timelines, first, new } => movie.swap_timelines(timelines, *first, new),
        }
    }
}

/// One step in movies, each of which is there once.
pub struct EditMovies {
    changes: Vec<(DocId, MovieChange)>,
    description: Description,
}

impl EditMovies {
    pub fn new(name: impl Into<String>, changes: Vec<(DocId, MovieChange)>) -> Self {
        Self { changes, description: Description::new(name) }
    }

    fn run(&mut self, project: &mut Project) -> Result<Changes> {
        let bank = project.parts.get_mut::<MovieBank>()?;
        for (doc, _) in &self.changes {
            bank.movie(*doc)?;
        }
        for index in 0..self.changes.len() {
            let (doc, change) = &mut self.changes[index];
            let Err(error) = bank.movie_mut(*doc).and_then(|movie| change.flip(movie)) else { continue };
            for (doc, change) in &mut self.changes[..index] {
                if let Err(error) = bank.movie_mut(*doc).and_then(|movie| change.flip(movie)) {
                    tracing::error!("A change of a movie couldn't be taken back: {error}");
                }
            }
            return Err(error);
        }
        let docs: BTreeSet<_> = self.changes.iter().map(|(doc, _)| *doc).collect();
        // Tags have numbers of their movie, not ids
        Ok(Changes { docs: docs.into_iter().collect(), ids: ChangedIds::All, reveal: None })
    }
}

impl Action for EditMovies {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.run(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.run(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// An edit of an instance or of the character it shows. Lengths are in pixels.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum MovieEdit {
    /// By a way on the stage. `whole` moves all keyframes of its animation, or else only the one that is shown.
    Move {
        x: f32,
        y: f32,
        whole: bool,
    },
    /// Its place in the instance that it is in.
    X {
        value: f32,
        whole: bool,
    },
    Y {
        value: f32,
        whole: bool,
    },
    /// This and the next ones are of the keyframe that is shown. Skew isn't kept.
    ScaleX {
        value: f32,
    },
    ScaleY {
        value: f32,
    },
    /// In degrees.
    Rotation {
        value: f32,
    },
    /// What red, green, blue or alpha (0 to 3) is multiplied with, where 256 changes nothing.
    Multiply {
        channel: usize,
        value: i32,
    },
    /// What is added to it then.
    Add {
        channel: usize,
        value: i32,
    },
    /// The game finds the instance by its name. Nothing gives it none.
    Name {
        value: String,
    },
    /// The name of a frame, by the number of its tag.
    Label {
        tag: u32,
        value: String,
    },
    TextLeft {
        value: f32,
    },
    TextTop {
        value: f32,
    },
    TextWidth {
        value: f32,
    },
    TextHeight {
        value: f32,
    },
    FontHeight {
        value: f32,
    },
    /// Left, right, center and justified are 0 to 3.
    Align {
        value: u8,
    },
    /// RRGGBB or RRGGBBAA.
    TextColor {
        value: String,
    },
    InitialText {
        value: String,
    },
    /// The image that the game shows.
    ImageFile {
        value: String,
    },
}

/// What an edit is about.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct EditMovie {
    /// The view whose history gets the edit.
    pub view: u32,
    pub movie: DocId,
    pub frames: MovieFrames,
    /// The placements from the outermost instance to the one to edit. Not needed for a label.
    pub instance: Vec<u32>,
    pub edit: MovieEdit,
}

fn twips(pixels: f32) -> i32 {
    (pixels * TWIPS_PER_PIXEL).round_ties_even() as i32
}

/// Scale and rotation in degrees, for a matrix without skew.
pub(super) fn decompose([a, b, c, d, ..]: [f32; 6]) -> (f32, f32, f32) {
    let x = (a * a + b * b).sqrt();
    let y = if x > 1e-6 { (a * d - b * c) / x } else { d };
    (x, y, b.atan2(a) * 180.0 / std::f32::consts::PI)
}

/// The placement that the scale and rotation of an instance are changed on.
fn keyframe(node: &Node) -> u32 {
    node.matrix_source.unwrap_or(node.origin)
}

/// The placement that has the colors of an instance.
pub(super) fn color_keyframe(node: &Node) -> u32 {
    node.color_source.unwrap_or_else(|| keyframe(node))
}

/// The placements that a move changes. One without a place yet gets it where the instance is made.
fn moved(movie: &Movie, node: &Node, whole: bool) -> Vec<u32> {
    match node.matrix_source {
        None => vec![node.origin],
        Some(shown) if whole => {
            let tracks = Tracks::new(movie, node.timeline);
            match tracks.keyframes(node.origin) {
                [] => vec![shown],
                keyframes => keyframes.to_vec(),
            }
        }
        Some(shown) => vec![shown],
    }
}

/// `None` when there is nothing to do.
pub fn edit(project: &Project, args: &EditMovie) -> Result<Option<EditMovies>> {
    let words = project.shared.get::<Localization>();
    let movie = &project.parts.get::<MovieBank>()?.movie(args.movie)?.movie;
    let change = change(movie, &args.frames, &args.instance, &args.edit).map_err(|error| {
        let message = words.get("TEXVIEW_Movie_Log_Edit_Failed").to_string();
        AppError { message, ..error.clone().with_details(error.message) }
    })?;
    let name = words.get(name_of(&args.edit)).to_string();
    Ok(change.map(|change| EditMovies::new(name, vec![(args.movie, change)])))
}

/// What an edit does to a movie.
pub fn change(movie: &Movie, frames: &MovieFrames, instance: &[u32], edit: &MovieEdit) -> Result<Option<MovieChange>> {
    let changed = match edit {
        MovieEdit::Label { tag, value } => renamed(movie, *tag, value)?,
        edit => {
            let nodes = build(movie, frames);
            let node = find(&nodes, instance).ok_or_else(gone)?;
            changed(movie, node, node.parent.map(|parent| nodes[parent as usize].world), edit)?
        }
    };
    let mut bodies = Vec::new();
    for (number, mut tag) in changed {
        let bytes = tag.to_bytes()?.into_owned();
        if *movie.tag(number).to_bytes()? != *bytes {
            // As the file will have it, which can be less than what was asked for
            tag.set_bytes(&bytes)?;
            bodies.push((number, tag.body));
        }
    }
    Ok((!bodies.is_empty()).then_some(MovieChange::Bodies(bodies)))
}

/// The key of the field.
fn name_of(edit: &MovieEdit) -> &'static str {
    match edit {
        MovieEdit::Move { .. } => "TEXVIEW_Movie_Step_Move",
        MovieEdit::X { .. } => "TEXVIEW_Movie_Step_X",
        MovieEdit::Y { .. } => "TEXVIEW_Movie_Step_Y",
        MovieEdit::ScaleX { .. } | MovieEdit::ScaleY { .. } => "TEXVIEW_Movie_Step_Scale",
        MovieEdit::Rotation { .. } => "TEXVIEW_Movie_Step_Rotation",
        MovieEdit::Multiply { .. } | MovieEdit::Add { .. } => "TEXVIEW_Movie_Step_Color",
        MovieEdit::Name { .. } => "TEXVIEW_Movie_Step_Name",
        MovieEdit::Label { .. } => "TEXVIEW_Movie_Step_Label",
        MovieEdit::ImageFile { .. } => "TEXVIEW_Movie_Step_Image",
        _ => "TEXVIEW_Movie_Step_Text",
    }
}

/// A label with another name, which can't be empty.
fn renamed(movie: &Movie, label: u32, name: &str) -> Result<Vec<(u32, Tag)>> {
    let mut tag = movie.find(label).ok_or_else(gone)?.clone();
    let TagBody::FrameLabel(new) = &mut tag.body else { return Err(gone()) };
    if name.is_empty() {
        return Ok(Vec::new());
    }
    name.clone_into(&mut new.name);
    Ok(vec![(label, tag)])
}

/// The tags with their new values. `parent` is the place on the stage of what the instance is in.
fn changed(movie: &Movie, node: &Node, parent: Option<Matrix>, edit: &MovieEdit) -> Result<Vec<(u32, Tag)>> {
    let places = |numbers: Vec<u32>, change: &dyn Fn(&mut PlaceObject)| {
        let place = |number: u32| {
            let mut tag = movie.tag(number).clone();
            match &mut tag.body {
                TagBody::PlaceObject(place) => change(place),
                _ => return Err(gone()),
            }
            Ok((number, tag))
        };
        numbers.into_iter().map(place).collect::<Result<Vec<_>>>()
    };
    let translate = |dx: i32, dy: i32, whole: bool| match (dx, dy) {
        (0, 0) => Ok(Vec::new()),
        _ => places(moved(movie, node, whole), &|place| place.matrix.get_or_insert_default().translate(dx, dy)),
    };
    let compose = |x: f32, y: f32, degrees: f32| {
        places(vec![keyframe(node)], &|place| {
            let matrix = place.matrix.get_or_insert_default();
            let (sin, cos) = (degrees * std::f32::consts::PI / 180.0).sin_cos();
            let [.., left, top] = matrix.to_matrix3x2();
            matrix.set_matrix3x2([x * cos, x * sin, -y * sin, y * cos, left, top]);
        })
    };
    let (scale_x, scale_y, rotation) = decompose(node.local);
    let is_other = |new: f32, old: f32, least: f32| (new - old).abs() > least;
    let kept = Ok(Vec::new());

    match edit {
        MovieEdit::Move { x, y, whole } => {
            let way = parent.and_then(|parent| unproject(parent, (*x, *y))).unwrap_or((*x, *y));
            translate(twips(way.0), twips(way.1), *whole)
        }
        MovieEdit::X { value, whole } => translate(twips(value - node.local[4]), 0, *whole),
        MovieEdit::Y { value, whole } => translate(0, twips(value - node.local[5]), *whole),
        MovieEdit::ScaleX { value } if is_other(*value, scale_x, 1e-5) => compose(*value, scale_y, rotation),
        MovieEdit::ScaleY { value } if is_other(*value, scale_y, 1e-5) => compose(scale_x, *value, rotation),
        MovieEdit::Rotation { value } if is_other(*value, rotation, 1e-4) => compose(scale_x, scale_y, *value),
        MovieEdit::ScaleX { .. } | MovieEdit::ScaleY { .. } | MovieEdit::Rotation { .. } => kept,
        MovieEdit::Multiply { channel, value } => {
            let old = colors_of(movie, node).0.get(*channel).copied().ok_or_else(gone)?;
            if old == *value {
                return kept;
            }
            places(vec![color_keyframe(node)], &|place| {
                let color = place.color_transform.get_or_insert_default();
                color.has_mult = true;
                let channels =
                    [&mut color.red_mult, &mut color.green_mult, &mut color.blue_mult, &mut color.alpha_mult];
                *channels.into_iter().nth(*channel).expect("it was found above") = (*value).clamp(-4096, 4096);
            })
        }
        MovieEdit::Add { channel, value } => {
            let old = colors_of(movie, node).1.get(*channel).copied().ok_or_else(gone)?;
            if old == *value {
                return kept;
            }
            places(vec![color_keyframe(node)], &|place| {
                let color = place.color_transform.get_or_insert_default();
                color.has_add = true;
                let channels = [&mut color.red_add, &mut color.green_add, &mut color.blue_add, &mut color.alpha_add];
                *channels.into_iter().nth(*channel).expect("it was found above") = (*value).clamp(-255, 255);
            })
        }
        MovieEdit::Name { value } if *value == node.name.clone().unwrap_or_default() => kept,
        MovieEdit::Name { value } => places(vec![node.origin], &|place| {
            place.name = Some(value.clone()).filter(|name| !name.is_empty());
        }),
        _ => {
            let (number, tag) = movie.character(node.character).ok_or_else(gone)?;
            let mut tag = tag.clone();
            change_character(&mut tag.body, edit)?;
            Ok(vec![(number, tag)])
        }
    }
}

/// What the colors of an instance are multiplied with, and what is added to them.
pub(super) fn colors_of(movie: &Movie, node: &Node) -> ([i32; 4], [i32; 4]) {
    let color = match &movie.tag(color_keyframe(node)).body {
        TagBody::PlaceObject(place) => place.color_transform,
        _ => None,
    };
    let mult = color.filter(|color| color.has_mult);
    let add = color.filter(|color| color.has_add);
    (
        mult.map_or([256; 4], |color| [color.red_mult, color.green_mult, color.blue_mult, color.alpha_mult]),
        add.map_or([0; 4], |color| [color.red_add, color.green_add, color.blue_add, color.alpha_add]),
    )
}

/// What the character doesn't have stays without it.
fn change_character(body: &mut TagBody, edit: &MovieEdit) -> Result<()> {
    if let TagBody::DefineExternalImage2(image) = body {
        if let MovieEdit::ImageFile { value } = edit {
            if !value.is_empty() {
                image.file_name.clone_from(value);
            }
            return Ok(());
        }
    }
    let TagBody::DefineEditText(text) = body else { return Err(gone()) };
    let bounds = &mut text.bounds;
    match edit {
        MovieEdit::TextLeft { value } => {
            let width = bounds.x_max.wrapping_sub(bounds.x_min);
            bounds.x_min = twips(*value);
            bounds.x_max = bounds.x_min.wrapping_add(width);
        }
        MovieEdit::TextTop { value } => {
            let height = bounds.y_max.wrapping_sub(bounds.y_min);
            bounds.y_min = twips(*value);
            bounds.y_max = bounds.y_min.wrapping_add(height);
        }
        MovieEdit::TextWidth { value } if twips(*value) != bounds.x_max.wrapping_sub(bounds.x_min) => {
            bounds.x_max = bounds.x_min.wrapping_add(twips(*value).max(0));
        }
        MovieEdit::TextHeight { value } if twips(*value) != bounds.y_max.wrapping_sub(bounds.y_min) => {
            bounds.y_max = bounds.y_min.wrapping_add(twips(*value).max(0));
        }
        // It is only in the file with a font
        MovieEdit::FontHeight { value } if text.font_id.is_some() || text.font_class.is_some() => {
            text.font_height = twips(*value).clamp(0, u16::MAX.into()) as u16;
        }
        MovieEdit::Align { value } => {
            if let Some(layout) = &mut text.layout {
                layout.align = TextAlign(*value);
            }
        }
        MovieEdit::TextColor { value } => {
            if let (Some(old), Some(new)) = (&mut text.text_color, color(value)) {
                *old = new;
            }
        }
        MovieEdit::InitialText { value } if *value != text.initial_text.clone().unwrap_or_default() => {
            text.initial_text = Some(value.clone());
        }
        _ => {}
    }
    Ok(())
}

/// `None` for a text that isn't one.
pub fn color(text: &str) -> Option<Color> {
    let digits = text.trim().trim_start_matches('#');
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let part = |at: usize| digits.get(at..at + 2).and_then(|part| u8::from_str_radix(part, 16).ok());
    Some(Color { r: part(0)?, g: part(2)?, b: part(4)?, a: part(6).unwrap_or(255) })
}
