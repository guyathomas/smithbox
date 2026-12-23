use super::{StreamFormat, MAX_DEPTH};
use sb_io::{Error, Reader, Result, Writer};

/// A count or length from a file, which must not be negative.
pub(crate) fn count(value: i32) -> Result<usize> {
    usize::try_from(value).map_err(|_| Error::invalid_data(format!("Invalid count: {value}")))
}

/// The number of items as a file stores it.
pub(crate) fn stored_count(length: usize) -> Result<i32> {
    i32::try_from(length).map_err(|_| Error::invalid_operation(format!("Too many items to write: {length}")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    Vector,
    Effect,
    ParamList,
    Param,
    StateMap,
    State,
    Action,
    Trigger,
    Evaluatable,
    ResourceSet,
    PrimitiveInt,
    PrimitiveFloat,
    PrimitiveTick,
    PrimitiveColor,
}

const CLASSES: [Class; 14] = [
    Class::Vector,
    Class::Effect,
    Class::ParamList,
    Class::Param,
    Class::StateMap,
    Class::State,
    Class::Action,
    Class::Trigger,
    Class::Evaluatable,
    Class::ResourceSet,
    Class::PrimitiveInt,
    Class::PrimitiveFloat,
    Class::PrimitiveTick,
    Class::PrimitiveColor,
];

impl Class {
    fn name(self) -> &'static str {
        match self {
            Self::Vector => "DLVector",
            Self::Effect => "FXSerializableEffect",
            Self::ParamList => "FXSerializableParamList",
            Self::Param => "FXSerializableParam",
            Self::StateMap => "FXSerializableStateMap",
            Self::State => "FXSerializableState",
            Self::Action => "FXSerializableAction",
            Self::Trigger => "FXSerializableTrigger",
            Self::Evaluatable => "FXSerializableEvaluatable<dl_int32>",
            Self::ResourceSet => "FXResourceSet",
            Self::PrimitiveInt => "FXSerializablePrimitive<dl_int32>",
            Self::PrimitiveFloat => "FXSerializablePrimitive<dl_float32>",
            Self::PrimitiveTick => "FXSerializablePrimitive<FXTick>",
            Self::PrimitiveColor => "FXSerializablePrimitive<FXColorRGBA>",
        }
    }

    /// The version DS2 uses.
    fn version(self) -> i32 {
        match self {
            Self::Effect => 5,
            Self::ParamList | Self::Param => 2,
            _ => 1,
        }
    }

    /// The versions DES uses, besides the one of DS2.
    fn des_versions(self) -> &'static [i32] {
        match self {
            Self::Effect => &[3, 4],
            _ => &[1],
        }
    }

    fn new_version(self, format: StreamFormat) -> i32 {
        match (format, self.des_versions()) {
            (StreamFormat::DES, &[.., last]) => last,
            _ => self.version(),
        }
    }
}

/// The numbers of a file's classes, and how its objects are framed.
pub(super) struct ClassTable {
    format: StreamFormat,
    /// In the order they are listed.
    listed: Vec<Class>,
    /// The place in the file's list, from 1, or 0 for one that isn't listed.
    numbers: [i16; CLASSES.len()],
    depth: usize,
}

impl ClassTable {
    pub fn new(format: StreamFormat) -> Self {
        Self { format, listed: Vec::new(), numbers: [0; CLASSES.len()], depth: 0 }
    }

    pub fn read(br: &mut Reader, format: StreamFormat) -> Result<Self> {
        let mut table = Self::new(format);
        let class_count = br.read_i16()?;
        for number in 1..=class_count {
            let length = count(br.read_i32()?)?;
            let name = br.read_ascii_len(length)?;
            if let Some(&class) = CLASSES.iter().find(|c| c.name() == name) {
                if table.number(class) == 0 {
                    table.numbers[class as usize] = number;
                }
            }
        }
        Ok(table)
    }

    pub fn write(&self, bw: &mut Writer) {
        bw.write_i16(self.listed.len() as i16);
        for class in &self.listed {
            bw.write_i32(class.name().len() as i32);
            bw.write_ascii(class.name(), false);
        }
    }

    pub fn add(&mut self, class: Class) {
        if self.number(class) == 0 {
            self.listed.push(class);
            self.numbers[class as usize] = self.listed.len() as i16;
        }
    }

    pub fn number(&self, class: Class) -> i16 {
        self.numbers[class as usize]
    }

    pub fn format(&self) -> StreamFormat {
        self.format
    }

    /// Goes one level deeper. Without a limit, a damaged file could use up the stack.
    pub fn nested<T>(&mut self, step: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth == MAX_DEPTH {
            return Err(Error::invalid_data(format!("Objects are nested more than {MAX_DEPTH} deep")));
        }
        self.depth += 1;
        let result = step(self);
        self.depth -= 1;
        result
    }

    /// Reads an object. Its own data is read by the function, which gets the class version.
    pub fn read_object<T>(
        &mut self,
        br: &mut Reader,
        class: Class,
        read: impl FnOnce(&mut Reader, &mut Self, i32) -> Result<T>,
    ) -> Result<T> {
        let start = br.position();
        br.assert_i16(&[self.number(class)])?;
        match self.format {
            StreamFormat::DS2 => {
                let version = br.assert_i32(&[class.version()])?;
                let length = br.read_i32()?;
                let object = read(br, self, version)?;
                if br.position() != start + i64::from(length) {
                    return Err(Error::invalid_data(format!(
                        "{} at 0x{start:X} should be {length} bytes, but is {}",
                        class.name(),
                        br.position() - start
                    )));
                }
                Ok(object)
            }
            StreamFormat::DES => {
                let version = br.read_i32()?;
                if version != class.version() && !class.des_versions().contains(&version) {
                    return Err(Error::invalid_data(format!(
                        "{}: unexpected DES class version {version} at 0x{start:X}",
                        class.name()
                    )));
                }
                read(br, self, version)
            }
        }
    }

    /// Writes an object. Its own data is written by the function, which gets the class version.
    pub fn write_object(
        &self,
        bw: &mut Writer,
        class: Class,
        version: Option<i32>,
        write: impl FnOnce(&mut Writer, i32) -> Result<()>,
    ) -> Result<()> {
        let start = bw.position();
        let version = version.unwrap_or_else(|| class.new_version(self.format));
        bw.write_i16(self.number(class));
        bw.write_i32(version);
        match self.format {
            StreamFormat::DS2 => {
                let name = format!("{start:X}Length");
                bw.reserve_i32(name.as_str())?;
                write(bw, version)?;
                bw.fill_i32(name, stored_count((bw.position() - start) as usize)?)
            }
            StreamFormat::DES => write(bw, version),
        }
    }

    pub fn read_vector(&self, br: &mut Reader) -> Result<Vec<i32>> {
        br.assert_i16(&[self.number(Class::Vector)])?;
        let length = count(br.read_i32()?)?;
        br.read_i32s(length)
    }

    pub fn write_vector(&self, bw: &mut Writer, vector: &[i32]) -> Result<()> {
        bw.write_i16(self.number(Class::Vector));
        bw.write_i32(stored_count(vector.len())?);
        bw.write_i32s(vector);
        Ok(())
    }

    pub fn read_int(&mut self, br: &mut Reader) -> Result<i32> {
        self.read_object(br, Class::PrimitiveInt, |br, _, _| br.read_i32())
    }

    pub fn write_int(&self, bw: &mut Writer, value: i32) -> Result<()> {
        self.write_object(bw, Class::PrimitiveInt, None, |bw, _| {
            bw.write_i32(value);
            Ok(())
        })
    }

    pub fn read_float(&mut self, br: &mut Reader) -> Result<f32> {
        self.read_object(br, Class::PrimitiveFloat, |br, _, _| br.read_f32())
    }

    pub fn write_float(&self, bw: &mut Writer, value: f32) -> Result<()> {
        self.write_object(bw, Class::PrimitiveFloat, None, |bw, _| {
            bw.write_f32(value);
            Ok(())
        })
    }

    pub fn read_tick(&mut self, br: &mut Reader) -> Result<f32> {
        self.read_object(br, Class::PrimitiveTick, |br, _, _| br.read_f32())
    }

    pub fn write_tick(&self, bw: &mut Writer, value: f32) -> Result<()> {
        self.write_object(bw, Class::PrimitiveTick, None, |bw, _| {
            bw.write_f32(value);
            Ok(())
        })
    }

    /// Reads a count, then as many items. The list grows with what is really there, whatever the count says.
    pub fn read_list<T>(
        &mut self,
        br: &mut Reader,
        mut read: impl FnMut(&mut Reader, &mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let length = count(br.read_i32()?)?;
        self.read_items(br, length, &mut read)
    }

    pub fn read_items<T>(
        &mut self,
        br: &mut Reader,
        length: usize,
        mut read: impl FnMut(&mut Reader, &mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut items = Vec::new();
        for _ in 0..length {
            items.push(read(br, self)?);
        }
        Ok(items)
    }
}

/// Writes the count, then every item.
pub(super) fn write_list<T>(
    bw: &mut Writer,
    items: &[T],
    mut write: impl FnMut(&mut Writer, &T) -> Result<()>,
) -> Result<()> {
    bw.write_i32(stored_count(items.len())?);
    items.iter().try_for_each(|item| write(bw, item))
}
