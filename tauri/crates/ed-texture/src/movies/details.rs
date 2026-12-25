//! What the page shows of a movie: the scene with the characters that are on it, and everything about one instance.

use std::collections::{BTreeMap, BTreeSet};

use sb_contract::{DocId, Project, Result};
use sb_gfx::{FillKind, Tag, TagBody, TagCode, TWIPS_PER_PIXEL};
use sb_io::Color;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::MovieBank;
use super::edit::{color_keyframe, colors_of, decompose};
use super::movie::{Movie, ROOT};
use super::scene::{build, find, name_path, Matrix, MovieFrames, Node};

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SceneOf {
    pub movie: DocId,
    pub frames: MovieFrames,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct InstanceOf {
    pub movie: DocId,
    pub frames: MovieFrames,
    /// The placements from the outermost instance to this one.
    pub instance: Vec<u32>,
}

/// A movie at a frame. It changes with its document.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MovieScene {
    /// Left, top, right and bottom in pixels.
    pub stage: [f32; 4],
    pub frame_rate: f32,
    /// Of SWF.
    pub version: u8,
    pub frame_count: u32,
    pub labels: Vec<Label>,
    /// Back to front, and each one before those in it.
    pub nodes: Vec<Node>,
    /// Those that the scene shows, by their ids. One that the movie doesn't define isn't there.
    pub characters: BTreeMap<i32, Character>,
    /// All images of the movie by their names, each name once.
    pub images: Vec<MovieImageUse>,
}

/// An image that a movie defines.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
pub struct MovieImageUse {
    pub file: String,
    pub width: u16,
    pub height: u16,
}

/// The name of a frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MovieLabel")]
pub struct Label {
    /// The number of its tag, for an edit.
    pub tag: u32,
    pub frame: u32,
    pub name: String,
}

/// What an instance shows.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "MovieCharacter")]
pub enum Character {
    Sprite,
    Image {
        file: String,
        width: u16,
        height: u16,
    },
    Shape {
        fill: Option<Fill>,
    },
    Text {
        /// With tags if `html`.
        text: String,
        html: bool,
        /// In pixels, or 0 for one that isn't in the file.
        font_height: f32,
        /// Left, right, center and justified are 0 to 3.
        align: u8,
        margin: f32,
        /// From 0 to 1.
        color: [f32; 4],
    },
    /// Its name.
    Other {
        name: String,
    },
}

/// The first fill of a shape. The rest of the shape isn't drawn.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "MovieFill")]
pub enum Fill {
    Solid {
        color: [f32; 4],
    },
    /// Its first color.
    Gradient {
        color: [f32; 4],
    },
    Bitmap {
        file: String,
        width: u16,
        height: u16,
        matrix: Matrix,
    },
    /// A bitmap that isn't an image of the movie, or what isn't known.
    Other,
}

fn parts(Color { r, g, b, a }: Color) -> [f32; 4] {
    [r, g, b, a].map(|value| f32::from(value) / 255.0)
}

fn fill_of(movie: &Movie, tag: &Tag) -> Option<Fill> {
    let fill = tag.first_fill()?;
    Some(match (fill.kind, fill.matrix) {
        (FillKind::Solid, _) => Fill::Solid { color: parts(fill.color) },
        (FillKind::Gradient, _) => Fill::Gradient { color: parts(fill.color) },
        (FillKind::Bitmap, Some(matrix)) => match movie.character(fill.bitmap_id.into()).map(|(_, tag)| &tag.body) {
            Some(TagBody::DefineExternalImage2(image)) => {
                // From its pixels to twips, but those of the translation are in pixels already
                let [a, b, c, d, x, y] = matrix.to_matrix3x2();
                let twips = TWIPS_PER_PIXEL;
                Fill::Bitmap {
                    file: image.file_name.clone(),
                    width: image.target_width,
                    height: image.target_height,
                    matrix: [a / twips, b / twips, c / twips, d / twips, x, y],
                }
            }
            _ => Fill::Other,
        },
        _ => Fill::Other,
    })
}

fn character(movie: &Movie, tag: &Tag) -> Character {
    match &tag.body {
        TagBody::DefineSprite(_) => Character::Sprite,
        TagBody::DefineExternalImage2(image) => {
            Character::Image { file: image.file_name.clone(), width: image.target_width, height: image.target_height }
        }
        TagBody::DefineShape(_) => Character::Shape { fill: fill_of(movie, tag) },
        TagBody::DefineEditText(text) => Character::Text {
            text: text.initial_text.clone().unwrap_or_default(),
            html: text.html,
            font_height: f32::from(text.font_height) / TWIPS_PER_PIXEL,
            align: text.layout.map_or(0, |layout| layout.align.0),
            margin: text.layout.map_or(0.0, |layout| f32::from(layout.left_margin) / TWIPS_PER_PIXEL),
            color: text.text_color.map_or([1.0; 4], parts),
        },
        _ => Character::Other { name: tag.to_string() },
    }
}

fn labels(movie: &Movie, timeline: u32) -> Vec<Label> {
    let labels = movie.labels(timeline).into_iter();
    labels.map(|(tag, frame, label)| Label { tag, frame, name: label.name.clone() }).collect()
}

pub fn scene(project: &Project, args: &SceneOf) -> Result<MovieScene> {
    let movie = &project.parts.get::<MovieBank>()?.movie(args.movie)?.movie;
    let nodes = build(movie, &args.frames);
    let shown: BTreeSet<_> = nodes.iter().map(|node| node.character).collect();
    let characters = shown.into_iter().filter_map(|id| Some((id, character(movie, movie.character(id)?.1))));
    let image = |(_, tag): (i32, &Tag)| match &tag.body {
        TagBody::DefineExternalImage2(image) => Some(MovieImageUse {
            file: image.file_name.clone(),
            width: image.target_width,
            height: image.target_height,
        }),
        _ => None,
    };
    let mut images: Vec<_> = movie.characters().filter_map(image).collect();
    images.sort_by_cached_key(|image| (image.file.to_lowercase(), image.clone()));
    images.dedup();
    let head = movie.head();
    let size = head.frame_size;
    Ok(MovieScene {
        stage: [size.x_min, size.y_min, size.x_max, size.y_max].map(|twips| twips as f32 / TWIPS_PER_PIXEL),
        frame_rate: head.frames_per_second(),
        version: head.version,
        frame_count: movie.frame_count(ROOT),
        labels: labels(movie, ROOT),
        characters: characters.collect(),
        nodes,
        images,
    })
}

/// Everything about an instance that the list doesn't have.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MovieInstance {
    /// The names from the outermost instance, as the game finds it.
    pub path: String,
    /// What it shows. Null when the movie doesn't define that.
    pub shows: Option<String>,
    /// The id of the sprite that it is in, or 0 for none.
    pub sprite: i32,
    /// How often that sprite is placed. An edit of the instance changes all of them.
    pub sprite_uses: u32,
    /// Effects that aren't drawn.
    pub filters: Vec<String>,
    pub blend_mode: Option<u8>,
    pub class_name: Option<String>,
    pub scale: [f32; 2],
    /// In degrees.
    pub rotation: f32,
    /// What red, green, blue and alpha are multiplied with, where 256 changes nothing, and what is added then.
    pub multiply: [i32; 4],
    pub add: [i32; 4],
    pub character: Option<CharacterFields>,
}

/// What can be edited of a character, which changes for all of its instances.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "MovieCharacterFields")]
pub enum CharacterFields {
    Sprite {
        id: u16,
        frames: u32,
        uses: u32,
        labels: Vec<Label>,
    },
    Text {
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        /// Null when the file has none. So are the next two.
        font_height: Option<f32>,
        align: Option<u8>,
        /// RRGGBBAA.
        color: Option<String>,
        text: String,
        font: Option<String>,
    },
    Image {
        file: String,
        width: u16,
        height: u16,
    },
    Shape {
        /// Of its tag, 1 to 4.
        version: u8,
        fill: Option<String>,
        /// The image it is filled with.
        file: Option<String>,
    },
}

/// `None` when it isn't there at these frames.
pub fn instance(project: &Project, args: &InstanceOf) -> Result<Option<MovieInstance>> {
    let movie = &project.parts.get::<MovieBank>()?.movie(args.movie)?.movie;
    let nodes = build(movie, &args.frames);
    let Some(node) = find(&nodes, &args.instance) else { return Ok(None) };
    let place = |number: u32| match &movie.tag(number).body {
        TagBody::PlaceObject(place) => Some(place),
        _ => None,
    };
    let (origin, shown) = (place(node.origin), place(node.matrix_source.unwrap_or(node.origin)));
    let filters = shown.and_then(|place| place.filters.as_ref()).or(origin.and_then(|place| place.filters.as_ref()));
    let blend_mode = shown.and_then(|place| place.blend_mode).or(origin.and_then(|place| place.blend_mode));
    let sprite = movie.sprite(node.timeline).map_or(0, |sprite| i32::from(sprite.id));
    let (x, y, rotation) = decompose(node.local);
    debug_assert!(place(color_keyframe(node)).is_some());
    let (multiply, add) = colors_of(movie, node);
    let character = movie.character(node.character);
    Ok(Some(MovieInstance {
        path: name_path(&nodes, node),
        shows: character.map(|(_, tag)| tag.to_string()),
        sprite,
        sprite_uses: movie.uses(sprite),
        filters: filters.into_iter().flatten().map(|filter| format!("{:?}", filter.r#type)).collect(),
        blend_mode: blend_mode.filter(|mode| *mode > 1),
        class_name: origin.and_then(|place| place.class_name.clone()),
        scale: [x, y],
        rotation,
        multiply,
        add,
        character: character.and_then(|(number, tag)| fields(movie, number, tag)),
    }))
}

fn fields(movie: &Movie, number: u32, tag: &Tag) -> Option<CharacterFields> {
    let pixels = |twips: i32| twips as f32 / TWIPS_PER_PIXEL;
    Some(match &tag.body {
        TagBody::DefineSprite(sprite) => CharacterFields::Sprite {
            id: sprite.id,
            frames: movie.frame_count(number),
            uses: movie.uses(sprite.id.into()),
            labels: labels(movie, number),
        },
        TagBody::DefineEditText(text) => {
            let has_font = text.font_id.is_some() || text.font_class.is_some();
            CharacterFields::Text {
                left: pixels(text.bounds.x_min),
                top: pixels(text.bounds.y_min),
                width: text.bounds.width(),
                height: text.bounds.height(),
                font_height: has_font.then(|| pixels(text.font_height.into())),
                align: text.layout.map(|layout| layout.align.0),
                color: text.text_color.map(|Color { r, g, b, a }| format!("{r:02X}{g:02X}{b:02X}{a:02X}")),
                text: text.initial_text.clone().unwrap_or_default(),
                font: text.font_class.clone().or_else(|| text.font_id.map(|id| id.to_string())),
            }
        }
        TagBody::DefineExternalImage2(image) => CharacterFields::Image {
            file: image.file_name.clone(),
            width: image.target_width,
            height: image.target_height,
        },
        TagBody::DefineShape(_) => {
            let fill = tag.first_fill();
            let bitmap = fill.as_ref().filter(|fill| fill.kind == FillKind::Bitmap);
            let bitmap = bitmap.and_then(|fill| movie.character(fill.bitmap_id.into()));
            CharacterFields::Shape {
                version: match tag.code {
                    TagCode::DEFINE_SHAPE2 => 2,
                    TagCode::DEFINE_SHAPE3 => 3,
                    TagCode::DEFINE_SHAPE4 => 4,
                    _ => 1,
                },
                fill: fill.map(|fill| format!("{:?}", fill.kind)),
                file: bitmap.and_then(|(_, tag)| match &tag.body {
                    TagBody::DefineExternalImage2(image) => Some(image.file_name.clone()),
                    _ => None,
                }),
            }
        }
        _ => return None,
    })
}
