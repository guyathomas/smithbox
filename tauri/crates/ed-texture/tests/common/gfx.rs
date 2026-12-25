//! Scaleform movies for the tests.

use sb_gfx::{
    DefineEditText, DefineExternalImage2, DefineShape, DefineSprite, EditTextLayout, FrameLabel, Gfx, Matrix,
    PlaceObject, Rect, Tag, TagBody, TagCode, TextAlign,
};
use sb_io::{Color, SoulsFile};

fn rect(width: i32, height: i32) -> Rect {
    Rect { x_max: width * 20, y_max: height * 20, ..Rect::default() }
}

fn image(id: u32, file: &str, size: u16) -> Tag {
    let image = DefineExternalImage2 {
        id,
        bitmap_format: 13,
        target_width: size,
        target_height: size,
        export_name: file.trim_end_matches(".tga").to_owned(),
        file_name: file.to_owned(),
        extra: Vec::new(),
    };
    Tag::new(TagCode::GFX_DEFINE_EXTERNAL_IMAGE2, TagBody::DefineExternalImage2(Box::new(image)))
}

/// A filled rectangle.
fn shape(id: u16, (width, height): (i32, i32), [r, g, b, a]: [u8; 4]) -> Tag {
    let records = vec![1, 0, r, g, b, a, 0, 0x10, 0];
    let bounds = rect(width, height);
    let shape = DefineShape { id, bounds, edge_bounds: None, shape4_flags: 0, records };
    Tag::new(TagCode::DEFINE_SHAPE3, TagBody::DefineShape(Box::new(shape)))
}

fn text(id: u16, text: &str) -> Tag {
    let text = DefineEditText {
        id,
        bounds: rect(200, 30),
        html: text.contains('<'),
        font_id: Some(1),
        font_height: 400,
        text_color: Some(Color { r: 255, g: 240, b: 200, a: 255 }),
        layout: Some(EditTextLayout { align: TextAlign::CENTER, ..EditTextLayout::default() }),
        initial_text: Some(text.to_owned()),
        ..DefineEditText::default()
    };
    Tag::new(TagCode::DEFINE_EDIT_TEXT, TagBody::DefineEditText(Box::new(text)))
}

fn put(place: PlaceObject) -> Tag {
    Tag::new(TagCode::PLACE_OBJECT2, TagBody::PlaceObject(Box::new(place)))
}

fn place(depth: u16, character: u16, name: &str, (x, y): (i32, i32)) -> Tag {
    let matrix = Matrix { translate_x: x * 20, translate_y: y * 20, ..Matrix::default() };
    let name = (!name.is_empty()).then(|| name.to_owned());
    put(PlaceObject { depth, character_id: Some(character), matrix: Some(matrix), name, ..PlaceObject::default() })
}

fn move_to(depth: u16, (x, y): (i32, i32)) -> Tag {
    let matrix = Matrix { translate_x: x * 20, translate_y: y * 20, ..Matrix::default() };
    put(PlaceObject { depth, r#move: true, matrix: Some(matrix), ..PlaceObject::default() })
}

fn label(name: &str) -> Tag {
    let label = FrameLabel { name: name.to_owned(), extra: Vec::new() };
    Tag::new(TagCode::FRAME_LABEL, TagBody::FrameLabel(Box::new(label)))
}

fn show() -> Tag {
    Tag::new(TagCode::SHOW_FRAME, TagBody::Raw(Vec::new()))
}

fn sprite(id: u16, mut tags: Vec<Tag>) -> Tag {
    let frames = tags.iter().filter(|tag| tag.code == TagCode::SHOW_FRAME).count();
    tags.push(Tag::new(TagCode::END, TagBody::Raw(Vec::new())));
    let sprite = DefineSprite { id, frame_count: frames as u16, tags };
    Tag::new(TagCode::DEFINE_SPRITE, TagBody::DefineSprite(Box::new(sprite)))
}

fn movie(mut tags: Vec<Tag>) -> Vec<u8> {
    let frames = tags.iter().filter(|tag| tag.code == TagCode::SHOW_FRAME).count();
    tags.push(Tag::new(TagCode::END, TagBody::Raw(Vec::new())));
    let movie = Gfx {
        signature: "GFX".to_owned(),
        version: 10,
        frame_size: rect(640, 360),
        frame_rate: 30 << 8,
        frame_count: frames as u16,
        tags,
        after_end: Vec::new(),
        padding_alignment: 16,
        trailing: Vec::new(),
        typed_fallbacks: Vec::new(),
    };
    movie.to_bytes().unwrap()
}

/// A window with an icon that is animated, a text and a button, which is there twice.
pub fn menu() -> Vec<u8> {
    let window = vec![
        label("Idle"),
        place(1, 3, "", (0, 0)),
        place(2, 1, "Icon", (20, 20)),
        place(3, 4, "Caption", (100, 20)),
        show(),
        label("Moved"),
        move_to(2, (40, 60)),
        show(),
    ];
    let button = vec![place(1, 5, "", (0, 0)), place(2, 2, "Glow", (10, 0)), show()];
    movie(vec![
        image(1, "MENU_ItemIcon_00001.tga", 64),
        image(2, "MENU_Glow.tga", 40),
        shape(3, (320, 120), [40, 60, 90, 255]),
        text(4, "<p align=\"center\">Items &amp; more<br/>Second</p>"),
        shape(5, (80, 40), [150, 60, 40, 255]),
        sprite(6, window),
        sprite(7, button),
        label("Start"),
        place(1, 6, "Window", (100, 60)),
        place(2, 7, "Button_1", (120, 220)),
        place(3, 7, "Button_2", (260, 220)),
        show(),
        show(),
    ])
}

/// The first page of item icons, with the icons 1 and 3.
pub fn icons() -> Vec<u8> {
    let frames = (0..1000).flat_map(|frame| {
        let placed = match frame {
            0 => Some(place(1, 1, "", (0, 0))),
            1 | 3 => Some(place(1, frame / 2 + 2, "", (0, 0))),
            _ => None,
        };
        let remove = Tag::new(TagCode::REMOVE_OBJECT2, TagBody::RemoveObject2(sb_gfx::RemoveObject2 { depth: 1 }));
        [placed.as_ref().filter(|_| frame > 0).map(|_| remove), placed, Some(show())].into_iter().flatten()
    });
    let frames = frames.collect();
    movie(vec![
        image(1, "MENU_ItemIcon_00000d.tga", 64),
        image(2, "MENU_ItemIcon_00001.tga", 64),
        image(3, "MENU_ItemIcon_00003.tga", 64),
        sprite(4, frames),
        place(1, 4, "Icons", (10, 10)),
        show(),
    ])
}
