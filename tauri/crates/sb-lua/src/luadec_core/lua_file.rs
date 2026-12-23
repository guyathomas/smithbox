use sb_io::{encoding, Error, Reader, Result};
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::ops::Range;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LuaVersion {
    Lua50,
    /// Havok Script, a variant of Lua 5.1
    Lua51Hks,
}

/// A compiled Lua file.
#[derive(Debug, Clone)]
pub struct LuaFile {
    pub header: Header,
    /// All functions, each before the ones within it. The index is the function's id, and the first is the main function.
    functions: Vec<Function>,
}

#[derive(Debug, Clone)]
pub struct Header {
    pub lua_version: LuaVersion,
    pub version: u8,
    pub endianness: u8,
    pub int_size: u8,
    pub long_size: u8,
    pub instruction_size: u8,
    pub op_size: u8,
    pub a_size: u8,
    pub b_size: u8,
    pub c_size: u8,
    pub lua_number_size: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    Nil,
    Boolean(bool),
    Number(f64),
    Int(u64),
    /// None if the file has a length of zero there
    String(Option<String>),
}

/// A local variable from the debug information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub name: Option<String>,
    /// The first instruction where the variable is in scope
    pub start: i32,
    pub end: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Function {
    pub function_id: usize,
    pub name: Option<String>,
    /// Havok Script only
    pub path: Option<String>,
    /// Lua 5.0 only
    pub line_defined: i32,
    pub num_up_values: u8,
    pub num_params: u32,
    /// Havok Script only
    pub num_slots: u32,
    pub is_var_arg: u8,
    pub max_stack_size: u8,
    pub up_values_count: i32,
    pub constants: Vec<Constant>,
    pub locals: Vec<Local>,
    pub up_value_names: Vec<Option<String>>,
    /// The ids of the functions directly within this one
    pub child_functions: Vec<usize>,
    pub bytecode: Vec<u8>,
    /// The indices of the named locals by their first instruction
    local_map: HashMap<i32, Vec<usize>>,
    /// The text of each constant that isn't a string, once something asked for one
    constant_texts: OnceLock<Vec<String>>,
}

impl LuaFile {
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut br = Reader::new(false, data);
        let header = Header::read(&mut br)?;
        if header.lua_version == LuaVersion::Lua51Hks {
            br.big_endian = true;
            br.set_position(0xEE);
        }
        let functions = read_functions(&mut br, &header)?;
        Ok(Self { header, functions })
    }

    pub fn version(&self) -> LuaVersion {
        self.header.lua_version
    }

    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    pub fn main_function(&self) -> &Function {
        // Reading fails if there is none
        &self.functions[0]
    }

    /// The ids of a function and all those within it
    pub(super) fn functions_within(&self, function_id: usize) -> Range<usize> {
        let mut last = function_id;
        while let Some(&child) = self.functions.get(last).and_then(|function| function.child_functions.last()) {
            last = child;
        }
        function_id..last + 1
    }
}

impl Header {
    fn read(br: &mut Reader) -> Result<Self> {
        br.read_u32()?; // Magic
        let version = br.read_u8()?;
        let lua_version = match version {
            0x51 => {
                br.assert_u8(&[0x0E])?; // Havok Script
                LuaVersion::Lua51Hks
            }
            // The C# reads these files, but there is nothing in it that decompiles them
            0x53 => return Err(Error::unsupported("Lua 5.3 bytecode isn't supported.")),
            _ => LuaVersion::Lua50,
        };
        let is_lua50 = lua_version == LuaVersion::Lua50;
        let endianness = br.read_u8()?;
        let int_size = br.read_u8()?;
        let long_size = br.read_u8()?;
        let instruction_size = br.read_u8()?;
        let [op_size, a_size, b_size, c_size] = match is_lua50 {
            true => [br.read_u8()?, br.read_u8()?, br.read_u8()?, br.read_u8()?],
            false => [0; 4],
        };
        let lua_number_size = br.read_u8()?;
        if is_lua50 {
            br.read_f64()?; // Test number
        } else {
            br.read_u8()?; // Whether numbers are integers
        }
        Ok(Self {
            lua_version,
            version,
            endianness,
            int_size,
            long_size,
            instruction_size,
            op_size,
            a_size,
            b_size,
            c_size,
            lua_number_size,
        })
    }
}

fn read_string(br: &mut Reader, version: LuaVersion) -> Result<Option<String>> {
    let length = br.read_u64()?;
    if length == 0 {
        return Ok(None);
    }
    let bytes = br.read_bytes(to_count((length as i32).wrapping_sub(1))?)?;
    let text = match version {
        LuaVersion::Lua50 => encoding::decode_shift_jis(bytes),
        LuaVersion::Lua51Hks => String::from_utf8_lossy(bytes).into_owned(),
    };
    br.assert_u8(&[0])?;
    Ok(Some(text))
}

fn to_count(count: i32) -> Result<usize> {
    usize::try_from(count).map_err(|_| Error::invalid_data(format!("Negative count: {count}")))
}

fn read_count(br: &mut Reader) -> Result<usize> {
    to_count(br.read_i32()?)
}

fn read_list<T>(br: &mut Reader, count: usize, mut read: impl FnMut(&mut Reader) -> Result<T>) -> Result<Vec<T>> {
    // The list grows with what is read, so a wrong count doesn't allocate anything
    let mut list = Vec::new();
    for _ in 0..count {
        list.push(read(br)?);
    }
    Ok(list)
}

fn read_bytecode(br: &mut Reader, count: i32) -> Result<Vec<u8>> {
    Ok(br.read_bytes(to_count(count.wrapping_mul(4))?)?.to_vec())
}

fn read_functions(br: &mut Reader, header: &Header) -> Result<Vec<Function>> {
    let mut functions: Vec<Function> = Vec::new();
    // The functions being read, with the number of functions still to come within them
    let mut stack: Vec<(usize, usize)> = Vec::new();
    loop {
        let function_id = functions.len();
        let (function, child_count) = Function::read(br, header, function_id)?;
        functions.push(function);
        if let Some(&(parent, _)) = stack.last() {
            functions[parent].child_functions.push(function_id);
        }
        stack.push((function_id, child_count));
        loop {
            let Some((function, child_count)) = stack.last_mut() else { return Ok(functions) };
            if *child_count > 0 {
                *child_count -= 1;
                break;
            }
            // In Lua 5.0 the bytecode comes after the functions within
            if header.lua_version == LuaVersion::Lua50 {
                let count = br.read_i32()?;
                functions[*function].bytecode = read_bytecode(br, count)?;
            }
            stack.pop();
        }
    }
}

/// Whether a name is that of one of the compiler's own variables, such as "(for index)". The C# compares with the rules of
/// a language, which skip control characters and take a parenthesis with a sound mark for one character.
fn is_internal_name(name: &str) -> bool {
    let is_skipped = |c: char| c.is_control() && !matches!(c, '\t'..='\r' | '\u{85}');
    let rest = name.trim_start_matches(is_skipped).strip_prefix('(');
    rest.is_some_and(|rest| !rest.starts_with(['\u{FF9E}', '\u{FF9F}']))
}

impl Function {
    /// Reads a function up to the ones within it. Returns how many there are.
    fn read(br: &mut Reader, header: &Header, function_id: usize) -> Result<(Self, usize)> {
        let version = header.lua_version;
        let read_name = |br: &mut Reader| read_string(br, version);
        let read_local =
            |br: &mut Reader| Ok(Local { name: read_string(br, version)?, start: br.read_i32()?, end: br.read_i32()? });
        let read_constant = |br: &mut Reader| Constant::read(br, header);
        let mut function = Self { function_id, ..Default::default() };
        if version == LuaVersion::Lua50 {
            function.name = read_name(br)?;
            function.line_defined = br.read_i32()?;
            function.num_up_values = br.read_u8()?;
            function.num_params = br.read_u8()?.into();
            function.is_var_arg = br.read_u8()?;
            function.max_stack_size = br.read_u8()?;
            let count = read_count(br)?;
            read_list(br, count, |br| br.read_i32())?; // Line numbers
            let count = read_count(br)?;
            function.locals = read_list(br, count, read_local)?;
            function.up_values_count = br.read_i32()?;
            function.up_value_names = read_list(br, to_count(function.up_values_count)?, read_name)?;
            let count = read_count(br)?;
            function.constants = read_list(br, count, read_constant)?;
        } else {
            br.read_i32()?;
            function.num_params = br.read_u32()?;
            br.read_u8()?;
            function.num_slots = br.read_u32()?;
            br.read_u32()?;
            let bytecode_count = br.read_i32()?;
            br.pad(4)?;
            function.bytecode = read_bytecode(br, bytecode_count)?;
            let count = read_count(br)?;
            function.constants = read_list(br, count, read_constant)?;
            br.read_i32()?;
            br.read_i32()?;
            let local_count = br.read_i32()?;
            function.up_values_count = br.read_i32()?;
            br.read_i32()?; // First line
            br.read_i32()?; // Last line
            function.path = read_name(br)?;
            function.name = read_name(br)?;
            read_list(br, to_count(bytecode_count)?, |br| br.read_i32())?; // Line numbers
            function.locals = read_list(br, to_count(local_count)?, read_local)?;
            function.up_value_names = read_list(br, to_count(function.up_values_count)?, read_name)?;
        }
        for (i, local) in function.locals.iter().enumerate() {
            // The compiler's own variables, such as "(for index)", don't count
            if local.name.as_ref().is_some_and(|name| !is_internal_name(name)) {
                function.local_map.entry(local.start).or_default().push(i);
            }
        }
        let child_count = read_count(br)?;
        Ok((function, child_count))
    }

    /// The named locals that start at an instruction
    pub fn locals_at(&self, i: i32) -> Option<Vec<&Local>> {
        Some(self.local_map.get(&i)?.iter().filter_map(|&i| self.locals.get(i)).collect())
    }

    /// A constant as text, whatever it is. Only a damaged file has anything but a string where this is used.
    pub(crate) fn constant_text(&self, i: usize) -> Option<&str> {
        if let Constant::String(Some(text)) = self.constants.get(i)? {
            return Some(text);
        }
        let to_text = |constant: &Constant| match constant {
            Constant::String(Some(_)) => String::new(),
            _ => constant.to_string(),
        };
        let texts = self.constant_texts.get_or_init(|| self.constants.iter().map(to_text).collect());
        texts.get(i).map(String::as_str)
    }
}

impl Constant {
    fn read(br: &mut Reader, header: &Header) -> Result<Self> {
        let constant_type = br.read_u8()?;
        if header.lua_version == LuaVersion::Lua51Hks {
            return match constant_type {
                0 => Ok(Self::Nil),
                1 => Ok(Self::Boolean(br.read_bool()?)),
                3 if header.lua_number_size == 8 => Ok(Self::Number(br.read_f64()?)),
                3 => Ok(Self::Number(br.read_f32()?.into())),
                4 => Ok(Self::String(read_string(br, LuaVersion::Lua51Hks)?)),
                _ => Err(Error::invalid_data("Unimplemented HKS type")),
            };
        }
        match constant_type {
            // The C# reads the value of a boolean, but goes on to the next types and makes it nil. Lua 5.0 has no
            // booleans in its constants anyway.
            1 => br.read_bool().map(|_| Self::Nil),
            3 => Ok(Self::Number(br.read_f64()?)),
            4 | 0x14 => Ok(Self::String(read_string(br, LuaVersion::Lua50)?)),
            0x13 => Ok(Self::Int(br.read_u64()?)),
            _ => Ok(Self::Nil),
        }
    }
}

/// The name of a global, or whatever a damaged file has there
impl Display for Constant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String(Some(text)) => f.write_str(text),
            Self::Number(number) => f.write_str(&sb_params::format_f64(*number)),
            Self::Boolean(value) => write!(f, "{value}"),
            Self::Nil => f.write_str("nil"),
            Self::String(None) | Self::Int(_) => f.write_str("NULL"),
        }
    }
}
