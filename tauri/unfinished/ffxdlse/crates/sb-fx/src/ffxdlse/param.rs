use super::classes::write_list;
use super::{Class, ClassTable, ParamList, StreamFormat};
use sb_io::{Error, Reader, Result, Vector2, Vector4, Writer};
use serde::{Deserialize, Serialize};

/// The param types of DES, and the DS2 type that is stored the same way. Several can share one.
pub const DES_BODY_TYPES: [(i32, i32); 30] = [
    (1, 1),
    (2, 2),
    (3, 5),
    (5, 5),
    (6, 6),
    (7, 7),
    (9, 9),
    (11, 11),
    (13, 15),
    (17, 17),
    (31, 37),
    (32, 38),
    (34, 40),
    (35, 41),
    (38, 44),
    (39, 44),
    (40, 44),
    (41, 44),
    (43, 44),
    (46, 44),
    (47, 44),
    (53, 44),
    (54, 44),
    (56, 44),
    (60, 44),
    (65, 44),
    (62, 68),
    (63, 69),
    (64, 70),
    (66, 72),
];

/// An argument of an effect or action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub class_version: Option<i32>,
    /// The type in the file. In DS2 it is the one of the body; DES numbers the types differently (`DES_BODY_TYPES`).
    /// A param without one is new, and gets the first type with its body. One that is set is written as it is, so it
    /// must be cleared when the body becomes one of another type.
    pub file_type: Option<i32>,
    pub body: ParamBody,
}

/// The contents of a param, named after the type in DS2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ParamBody {
    Param1 {
        int: i32,
    },
    Param2 {
        ints: Vec<i32>,
    },
    Param5 {
        tick_ints: Vec<TickInt>,
    },
    Param6 {
        tick_ints: Vec<TickInt>,
    },
    Param7 {
        float: f32,
    },
    Param9 {
        tick_floats: Vec<TickFloat>,
    },
    Param11 {
        tick_floats: Vec<TickFloat>,
    },
    Param12 {
        tick_floats: Vec<TickFloat>,
    },
    Param13 {
        tick_float3s: Vec<TickFloat3>,
    },
    Param15 {
        color: PrimitiveColor,
    },
    Param17 {
        tick_colors: Vec<TickColor>,
    },
    Param18 {
        tick_colors: Vec<TickColor>,
    },
    Param19 {
        tick_colors: Vec<TickColor>,
    },
    Param20 {
        tick_colors: Vec<TickColor>,
    },
    Param21 {
        tick_color3s: Vec<TickColor3>,
    },
    /// Runs another effect.
    Param37 {
        effect_id: i32,
        param_list: ParamList,
    },
    /// Runs an action.
    Param38 {
        action_id: i32,
        param_list: ParamList,
    },
    Param40 {
        texture_id: i32,
    },
    Param41 {
        unk04: i32,
    },
    Param44 {
        unk04: i32,
        arg_index: i32,
    },
    Param45 {
        unk04: i32,
        arg_index: i32,
    },
    Param46 {
        unk04: i32,
        arg_index: i32,
    },
    Param47 {
        unk04: i32,
        arg_index: i32,
    },
    Param59 {
        unk04: i32,
        arg_index: i32,
    },
    Param60 {
        unk04: i32,
        arg_index: i32,
    },
    Param66 {
        unk04: i32,
        arg_index: i32,
    },
    Param68 {
        sound_id: i32,
    },
    Param69 {
        unk04: i32,
    },
    Param70 {
        tick: f32,
    },
    Param71 {
        unk04: i32,
        arg_index: i32,
    },
    /// Only DES files have it, as type 66.
    Param72 {
        unk04: i32,
        arg_index: i32,
        unk0c: i32,
    },
    Param79 {
        int1: i32,
        int2: i32,
    },
    Param81 {
        float1: f32,
        float2: f32,
    },
    Param82 {
        param: Box<Param>,
        float: f32,
    },
    Param83 {
        color1: PrimitiveColor,
        color2: PrimitiveColor,
    },
    Param84 {
        param: Box<Param>,
        color: PrimitiveColor,
    },
    Param85 {
        tick1: f32,
        tick2: f32,
    },
    Param87 {
        unk04: i32,
        arg_index: i32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PrimitiveColor {
    pub class_version: Option<i32>,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TickInt {
    pub tick: f32,
    pub int: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TickFloat {
    pub tick: f32,
    pub float: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TickFloat3 {
    pub tick: f32,
    pub float1: f32,
    pub float2: f32,
    pub float3: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TickColor {
    pub tick: f32,
    pub color: PrimitiveColor,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TickColor3 {
    pub tick: f32,
    pub color1: PrimitiveColor,
    pub color2: PrimitiveColor,
    pub color3: PrimitiveColor,
}

/// The value of a param that is neither a sequence, a call nor a reference to an argument.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ConstantValue {
    Int(i32),
    /// A float or a tick.
    Float(f32),
    Color(Vector4),
    Ints([i32; 2]),
    /// Two floats or two ticks.
    Floats(Vector2),
}

impl PrimitiveColor {
    pub fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { class_version: None, r, g, b, a }
    }

    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::PrimitiveColor, |br, _, version| {
            let c = br.read_vector4()?;
            Ok(Self { class_version: Some(version), r: c.x, g: c.y, b: c.z, a: c.w })
        })
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::PrimitiveColor, self.class_version, |bw, _| {
            bw.write_f32s(&[self.r, self.g, self.b, self.a]);
            Ok(())
        })
    }
}

impl TickInt {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        Ok(Self { tick: classes.read_tick(br)?, int: classes.read_int(br)? })
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_tick(bw, self.tick)?;
        classes.write_int(bw, self.int)
    }
}

impl TickFloat {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        Ok(Self { tick: classes.read_tick(br)?, float: classes.read_float(br)? })
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_tick(bw, self.tick)?;
        classes.write_float(bw, self.float)
    }
}

impl TickFloat3 {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        Ok(Self {
            tick: classes.read_tick(br)?,
            float1: classes.read_float(br)?,
            float2: classes.read_float(br)?,
            float3: classes.read_float(br)?,
        })
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_tick(bw, self.tick)?;
        [self.float1, self.float2, self.float3].iter().try_for_each(|&float| classes.write_float(bw, float))
    }
}

impl TickColor {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        Ok(Self { tick: classes.read_tick(br)?, color: PrimitiveColor::read(br, classes)? })
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_tick(bw, self.tick)?;
        self.color.write(bw, classes)
    }
}

impl TickColor3 {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        Ok(Self {
            tick: classes.read_tick(br)?,
            color1: PrimitiveColor::read(br, classes)?,
            color2: PrimitiveColor::read(br, classes)?,
            color3: PrimitiveColor::read(br, classes)?,
        })
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_tick(bw, self.tick)?;
        [self.color1, self.color2, self.color3].iter().try_for_each(|color| color.write(bw, classes))
    }
}

impl From<ParamBody> for Param {
    fn from(body: ParamBody) -> Self {
        Self { class_version: None, file_type: None, body }
    }
}

impl Param {
    /// The type in the file, or the DS2 type for a new param.
    pub fn file_type(&self) -> i32 {
        self.file_type.unwrap_or(self.body.type_id())
    }

    pub fn constant(&self) -> Option<ConstantValue> {
        Some(match self.body {
            ParamBody::Param1 { int: value }
            | ParamBody::Param40 { texture_id: value }
            | ParamBody::Param41 { unk04: value }
            | ParamBody::Param68 { sound_id: value }
            | ParamBody::Param69 { unk04: value } => ConstantValue::Int(value),
            ParamBody::Param7 { float: value } | ParamBody::Param70 { tick: value } => ConstantValue::Float(value),
            ParamBody::Param15 { color: c } => ConstantValue::Color(Vector4::new(c.r, c.g, c.b, c.a)),
            ParamBody::Param79 { int1, int2 } => ConstantValue::Ints([int1, int2]),
            ParamBody::Param81 { float1: a, float2: b } | ParamBody::Param85 { tick1: a, tick2: b } => {
                ConstantValue::Floats(Vector2::new(a, b))
            }
            _ => return None,
        })
    }

    /// Changes the value. False if the param isn't a constant of that kind.
    pub fn set_constant(&mut self, value: ConstantValue) -> bool {
        match (&mut self.body, value) {
            (
                ParamBody::Param1 { int: old }
                | ParamBody::Param40 { texture_id: old }
                | ParamBody::Param41 { unk04: old }
                | ParamBody::Param68 { sound_id: old }
                | ParamBody::Param69 { unk04: old },
                ConstantValue::Int(new),
            ) => *old = new,
            (ParamBody::Param7 { float: old } | ParamBody::Param70 { tick: old }, ConstantValue::Float(new)) => {
                *old = new;
            }
            (ParamBody::Param15 { color }, ConstantValue::Color(c)) => {
                *color = PrimitiveColor::new(c.x, c.y, c.z, c.w);
            }
            (ParamBody::Param79 { int1, int2 }, ConstantValue::Ints(new)) => [*int1, *int2] = new,
            (
                ParamBody::Param81 { float1: a, float2: b } | ParamBody::Param85 { tick1: a, tick2: b },
                ConstantValue::Floats(new),
            ) => (*a, *b) = (new.x, new.y),
            _ => return false,
        }
        true
    }

    pub(super) fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.nested(|classes| {
            classes.read_object(br, Class::Param, |br, classes, version| {
                let file_type = br.read_i32()?;
                let body_type = match classes.format() {
                    StreamFormat::DS2 => Some(file_type),
                    StreamFormat::DES => {
                        DES_BODY_TYPES.iter().find(|(des, _)| *des == file_type).map(|(_, body)| *body)
                    }
                };
                let unknown = || Error::invalid_data(format!("Unknown {:?} param type: {file_type}", classes.format()));
                let body_type = body_type.ok_or_else(unknown)?;
                let body = ParamBody::read(br, classes, body_type)?;
                Ok(Self { class_version: Some(version), file_type: Some(file_type), body })
            })
        })
    }

    pub(super) fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::Param);
        classes.nested(|classes| self.body.add_classes(classes))
    }

    pub(super) fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        let body_type = self.body.type_id();
        let file_type = match (self.file_type, classes.format()) {
            (Some(file_type), _) => file_type,
            (None, StreamFormat::DS2) => body_type,
            (None, StreamFormat::DES) => {
                DES_BODY_TYPES.iter().find(|(_, body)| *body == body_type).map(|(des, _)| *des).ok_or_else(|| {
                    Error::invalid_operation(format!("DES has no param type for the body of DS2's type {body_type}"))
                })?
            }
        };
        classes.write_object(bw, Class::Param, self.class_version, |bw, _| {
            bw.write_i32(file_type);
            self.body.write(bw, classes)
        })
    }
}

impl ParamBody {
    /// The type in DS2.
    pub fn type_id(&self) -> i32 {
        match self {
            Self::Param1 { .. } => 1,
            Self::Param2 { .. } => 2,
            Self::Param5 { .. } => 5,
            Self::Param6 { .. } => 6,
            Self::Param7 { .. } => 7,
            Self::Param9 { .. } => 9,
            Self::Param11 { .. } => 11,
            Self::Param12 { .. } => 12,
            Self::Param13 { .. } => 13,
            Self::Param15 { .. } => 15,
            Self::Param17 { .. } => 17,
            Self::Param18 { .. } => 18,
            Self::Param19 { .. } => 19,
            Self::Param20 { .. } => 20,
            Self::Param21 { .. } => 21,
            Self::Param37 { .. } => 37,
            Self::Param38 { .. } => 38,
            Self::Param40 { .. } => 40,
            Self::Param41 { .. } => 41,
            Self::Param44 { .. } => 44,
            Self::Param45 { .. } => 45,
            Self::Param46 { .. } => 46,
            Self::Param47 { .. } => 47,
            Self::Param59 { .. } => 59,
            Self::Param60 { .. } => 60,
            Self::Param66 { .. } => 66,
            Self::Param68 { .. } => 68,
            Self::Param69 { .. } => 69,
            Self::Param70 { .. } => 70,
            Self::Param71 { .. } => 71,
            Self::Param72 { .. } => 72,
            Self::Param79 { .. } => 79,
            Self::Param81 { .. } => 81,
            Self::Param82 { .. } => 82,
            Self::Param83 { .. } => 83,
            Self::Param84 { .. } => 84,
            Self::Param85 { .. } => 85,
            Self::Param87 { .. } => 87,
        }
    }

    fn read(br: &mut Reader, classes: &mut ClassTable, type_id: i32) -> Result<Self> {
        Ok(match type_id {
            37 => Self::Param37 { effect_id: br.read_i32()?, param_list: ParamList::read(br, classes)? },
            38 => Self::Param38 { action_id: br.read_i32()?, param_list: ParamList::read(br, classes)? },
            82 => Self::Param82 { param: Box::new(Param::read(br, classes)?), float: classes.read_float(br)? },
            84 => {
                Self::Param84 { param: Box::new(Param::read(br, classes)?), color: PrimitiveColor::read(br, classes)? }
            }
            _ => return Self::read_flat(br, classes, type_id),
        })
    }

    /// Reads those that don't hold other params. Apart from the rest, so nested params use less of the stack.
    #[inline(never)]
    fn read_flat(br: &mut Reader, classes: &mut ClassTable, type_id: i32) -> Result<Self> {
        Ok(match type_id {
            1 => Self::Param1 { int: classes.read_int(br)? },
            2 => Self::Param2 { ints: classes.read_list(br, |br, classes| classes.read_int(br))? },
            5 => Self::Param5 { tick_ints: classes.read_list(br, TickInt::read)? },
            6 => Self::Param6 { tick_ints: classes.read_list(br, TickInt::read)? },
            7 => Self::Param7 { float: classes.read_float(br)? },
            9 => Self::Param9 { tick_floats: classes.read_list(br, TickFloat::read)? },
            11 => Self::Param11 { tick_floats: classes.read_list(br, TickFloat::read)? },
            12 => Self::Param12 { tick_floats: classes.read_list(br, TickFloat::read)? },
            13 => Self::Param13 { tick_float3s: classes.read_list(br, TickFloat3::read)? },
            15 => Self::Param15 { color: PrimitiveColor::read(br, classes)? },
            17 => Self::Param17 { tick_colors: classes.read_list(br, TickColor::read)? },
            18 => Self::Param18 { tick_colors: classes.read_list(br, TickColor::read)? },
            19 => Self::Param19 { tick_colors: classes.read_list(br, TickColor::read)? },
            20 => Self::Param20 { tick_colors: classes.read_list(br, TickColor::read)? },
            21 => Self::Param21 { tick_color3s: classes.read_list(br, TickColor3::read)? },
            40 => Self::Param40 { texture_id: br.read_i32()? },
            41 => Self::Param41 { unk04: br.read_i32()? },
            44 => Self::Param44 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            45 => Self::Param45 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            46 => Self::Param46 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            47 => Self::Param47 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            59 => Self::Param59 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            60 => Self::Param60 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            66 => Self::Param66 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            68 => Self::Param68 { sound_id: br.read_i32()? },
            69 => Self::Param69 { unk04: br.read_i32()? },
            70 => Self::Param70 { tick: classes.read_tick(br)? },
            71 => Self::Param71 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            72 => Self::Param72 { unk04: br.read_i32()?, arg_index: br.read_i32()?, unk0c: br.read_i32()? },
            79 => Self::Param79 { int1: classes.read_int(br)?, int2: classes.read_int(br)? },
            81 => Self::Param81 { float1: classes.read_float(br)?, float2: classes.read_float(br)? },
            83 => {
                Self::Param83 { color1: PrimitiveColor::read(br, classes)?, color2: PrimitiveColor::read(br, classes)? }
            }
            85 => Self::Param85 { tick1: classes.read_tick(br)?, tick2: classes.read_tick(br)? },
            87 => Self::Param87 { unk04: br.read_i32()?, arg_index: br.read_i32()? },
            _ => return Err(Error::invalid_data(format!("Unknown param type: {type_id}"))),
        })
    }

    fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        match self {
            // Listed even without a value, unlike the classes of sequences
            Self::Param1 { .. } | Self::Param2 { .. } | Self::Param79 { .. } => classes.add(Class::PrimitiveInt),
            Self::Param5 { tick_ints } | Self::Param6 { tick_ints } => {
                if !tick_ints.is_empty() {
                    classes.add(Class::PrimitiveTick);
                    classes.add(Class::PrimitiveInt);
                }
            }
            Self::Param7 { .. } | Self::Param81 { .. } => classes.add(Class::PrimitiveFloat),
            Self::Param9 { tick_floats } | Self::Param11 { tick_floats } | Self::Param12 { tick_floats } => {
                if !tick_floats.is_empty() {
                    classes.add(Class::PrimitiveTick);
                    classes.add(Class::PrimitiveFloat);
                }
            }
            Self::Param13 { tick_float3s } => {
                if !tick_float3s.is_empty() {
                    classes.add(Class::PrimitiveTick);
                    classes.add(Class::PrimitiveFloat);
                }
            }
            Self::Param15 { .. } | Self::Param83 { .. } => classes.add(Class::PrimitiveColor),
            Self::Param17 { tick_colors }
            | Self::Param18 { tick_colors }
            | Self::Param19 { tick_colors }
            | Self::Param20 { tick_colors } => {
                if !tick_colors.is_empty() {
                    classes.add(Class::PrimitiveTick);
                    classes.add(Class::PrimitiveColor);
                }
            }
            Self::Param21 { tick_color3s } => {
                if !tick_color3s.is_empty() {
                    classes.add(Class::PrimitiveTick);
                    classes.add(Class::PrimitiveColor);
                }
            }
            Self::Param37 { param_list, .. } | Self::Param38 { param_list, .. } => param_list.add_classes(classes)?,
            Self::Param70 { .. } | Self::Param85 { .. } => classes.add(Class::PrimitiveTick),
            Self::Param82 { param, .. } => {
                param.add_classes(classes)?;
                classes.add(Class::PrimitiveFloat);
            }
            Self::Param84 { param, .. } => {
                param.add_classes(classes)?;
                classes.add(Class::PrimitiveColor);
            }
            Self::Param40 { .. }
            | Self::Param41 { .. }
            | Self::Param44 { .. }
            | Self::Param45 { .. }
            | Self::Param46 { .. }
            | Self::Param47 { .. }
            | Self::Param59 { .. }
            | Self::Param60 { .. }
            | Self::Param66 { .. }
            | Self::Param68 { .. }
            | Self::Param69 { .. }
            | Self::Param71 { .. }
            | Self::Param72 { .. }
            | Self::Param87 { .. } => {}
        }
        Ok(())
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        match self {
            Self::Param1 { int } => classes.write_int(bw, *int)?,
            Self::Param2 { ints } => write_list(bw, ints, |bw, &int| classes.write_int(bw, int))?,
            Self::Param5 { tick_ints } | Self::Param6 { tick_ints } => {
                write_list(bw, tick_ints, |bw, item| item.write(bw, classes))?;
            }
            Self::Param7 { float } => classes.write_float(bw, *float)?,
            Self::Param9 { tick_floats } | Self::Param11 { tick_floats } | Self::Param12 { tick_floats } => {
                write_list(bw, tick_floats, |bw, item| item.write(bw, classes))?;
            }
            Self::Param13 { tick_float3s } => write_list(bw, tick_float3s, |bw, item| item.write(bw, classes))?,
            Self::Param15 { color } => color.write(bw, classes)?,
            Self::Param17 { tick_colors }
            | Self::Param18 { tick_colors }
            | Self::Param19 { tick_colors }
            | Self::Param20 { tick_colors } => write_list(bw, tick_colors, |bw, item| item.write(bw, classes))?,
            Self::Param21 { tick_color3s } => write_list(bw, tick_color3s, |bw, item| item.write(bw, classes))?,
            Self::Param37 { effect_id: id, param_list } | Self::Param38 { action_id: id, param_list } => {
                bw.write_i32(*id);
                param_list.write(bw, classes)?;
            }
            Self::Param40 { texture_id: value }
            | Self::Param41 { unk04: value }
            | Self::Param68 { sound_id: value }
            | Self::Param69 { unk04: value } => bw.write_i32(*value),
            Self::Param44 { unk04, arg_index }
            | Self::Param45 { unk04, arg_index }
            | Self::Param46 { unk04, arg_index }
            | Self::Param47 { unk04, arg_index }
            | Self::Param59 { unk04, arg_index }
            | Self::Param60 { unk04, arg_index }
            | Self::Param66 { unk04, arg_index }
            | Self::Param71 { unk04, arg_index }
            | Self::Param87 { unk04, arg_index } => bw.write_i32s(&[*unk04, *arg_index]),
            Self::Param70 { tick } => classes.write_tick(bw, *tick)?,
            Self::Param72 { unk04, arg_index, unk0c } => bw.write_i32s(&[*unk04, *arg_index, *unk0c]),
            Self::Param79 { int1, int2 } => {
                classes.write_int(bw, *int1)?;
                classes.write_int(bw, *int2)?;
            }
            Self::Param81 { float1, float2 } => {
                classes.write_float(bw, *float1)?;
                classes.write_float(bw, *float2)?;
            }
            Self::Param82 { param, float } => {
                param.write(bw, classes)?;
                classes.write_float(bw, *float)?;
            }
            Self::Param83 { color1, color2 } => {
                color1.write(bw, classes)?;
                color2.write(bw, classes)?;
            }
            Self::Param84 { param, color } => {
                param.write(bw, classes)?;
                color.write(bw, classes)?;
            }
            Self::Param85 { tick1, tick2 } => {
                classes.write_tick(bw, *tick1)?;
                classes.write_tick(bw, *tick2)?;
            }
        }
        Ok(())
    }
}
