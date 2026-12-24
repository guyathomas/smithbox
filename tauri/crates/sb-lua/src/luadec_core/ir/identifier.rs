use crate::luadec_core::{Exception, NetHashSet, NetKey, Result};
use std::fmt::{self, Debug, Display};

/// A register, up-value or global of a function in one number: the type in the top 3 bits, then a register number
/// (8 bits) with its subscript (16 bits), or a constant id (24 bits).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Identifier(u32);

pub type IdentifierSet = NetHashSet<Identifier>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentifierType {
    Register,
    RenamedRegister,
    Global,
    GlobalTable,
    UpValue,
    StackUpValue,
    Varargs,
    Null,
}

impl NetKey for Identifier {
    fn key_hash(self) -> u32 {
        self.0.key_hash()
    }
}

impl Identifier {
    const REGISTER: u32 = 0 << 29;
    const RENAMED_REGISTER: u32 = 1 << 29;
    const GLOBAL: u32 = 2 << 29;
    const UP_VALUE: u32 = 4 << 29;
    const VARARGS: u32 = 6 << 29;
    pub const NULL: Self = Self(7 << 29);

    fn check_register(reg_num: u32) -> Result<u32> {
        if reg_num > 255 {
            return Err(Exception::new("Register number out of bounds"));
        }
        Ok(reg_num)
    }

    pub fn register(reg_num: u32) -> Result<Self> {
        Ok(Self(Self::REGISTER | Self::check_register(reg_num)?))
    }

    pub fn renamed_register(reg_num: u32, subscript: u32) -> Result<Self> {
        let reg_num = Self::check_register(reg_num)?;
        if subscript > 0xFFFF {
            return Err(Exception::new("Register subscript number out of bounds"));
        }
        Ok(Self(Self::RENAMED_REGISTER | subscript << 8 | reg_num))
    }

    pub fn up_value(up_value_num: u32) -> Result<Self> {
        Ok(Self(Self::UP_VALUE | Self::check_register(up_value_num)?))
    }

    pub fn global(constant_id: u32) -> Result<Self> {
        if constant_id > 0xFF_FFFF {
            return Err(Exception::new("Constant id out of bounds"));
        }
        Ok(Self(Self::GLOBAL | constant_id))
    }

    pub fn var_args() -> Self {
        Self(Self::VARARGS)
    }

    pub fn identifier_type(self) -> IdentifierType {
        match self.0 >> 29 {
            0 => IdentifierType::Register,
            1 => IdentifierType::RenamedRegister,
            2 => IdentifierType::Global,
            3 => IdentifierType::GlobalTable,
            4 => IdentifierType::UpValue,
            5 => IdentifierType::StackUpValue,
            6 => IdentifierType::Varargs,
            _ => IdentifierType::Null,
        }
    }

    pub fn reg_num(self) -> u32 {
        self.0 & 0xFF
    }

    pub fn reg_subscript_num(self) -> u32 {
        self.0 >> 8 & 0xFFFF
    }

    pub fn up_value_num(self) -> u32 {
        self.reg_num()
    }

    pub fn constant_id(self) -> u32 {
        self.0 & 0xFF_FFFF
    }

    /// The register without its subscript
    pub fn without_subscript(self) -> Self {
        Self(Self::REGISTER | self.reg_num())
    }

    pub fn is_register(self) -> bool {
        self.0 >> 29 <= 1
    }

    pub fn is_renamed_register(self) -> bool {
        self.identifier_type() == IdentifierType::RenamedRegister
    }

    pub fn is_global(self) -> bool {
        self.identifier_type() == IdentifierType::Global
    }

    pub fn is_null(self) -> bool {
        self == Self::NULL
    }
}

/// The name in debug output and error messages, where the function's names aren't known.
impl Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.identifier_type() {
            IdentifierType::Register => write!(f, "REG{}", self.reg_num()),
            IdentifierType::RenamedRegister => write!(f, "REG{}_{}", self.reg_num(), self.reg_subscript_num()),
            IdentifierType::UpValue => write!(f, "UPVAL{}", self.up_value_num()),
            IdentifierType::GlobalTable => f.write_str("_G"),
            IdentifierType::Varargs => f.write_str("..."),
            IdentifierType::Global | IdentifierType::StackUpValue | IdentifierType::Null => Ok(()),
        }
    }
}

impl Debug for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} {self}", self.identifier_type())
    }
}
