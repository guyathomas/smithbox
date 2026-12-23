/// First set of flags indicating param file format; highly speculative.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FormatFlags1(pub u8);

impl FormatFlags1 {
    pub const NONE: Self = Self(0);
    /// Unknown.
    pub const FLAG01: Self = Self(0b0000_0001);
    /// Expanded header with 32-bit data offset, if `FLAG01` is set too.
    pub const INT_DATA_OFFSET: Self = Self(0b0000_0010);
    /// Expanded header with 64-bit data offset.
    pub const LONG_DATA_OFFSET: Self = Self(0b0000_0100);
    /// Param type string is written separately instead of fixed-width in the header.
    pub const OFFSET_PARAM_TYPE: Self = Self(0b1000_0000);

    pub fn has(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }

    /// The header has a 32-bit data offset.
    pub(crate) fn int_header(self) -> bool {
        self.has(Self::FLAG01) && self.has(Self::INT_DATA_OFFSET)
    }

    /// Row headers and the data offset are 64-bit.
    pub(crate) fn long_header(self) -> bool {
        self.has(Self::LONG_DATA_OFFSET)
    }
}

/// Second set of flags indicating param file format; highly speculative.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FormatFlags2(pub u8);

impl FormatFlags2 {
    pub const NONE: Self = Self(0);
    /// Row names are written as UTF-16.
    pub const UNICODE_ROW_NAMES: Self = Self(0b0000_0001);
    /// Unknown.
    pub const FLAG02: Self = Self(0b0000_0010);
    /// Unknown.
    pub const FLAG04: Self = Self(0b0000_0100);

    pub fn has(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }

    pub(crate) fn unicode_names(self) -> bool {
        self.has(Self::UNICODE_ROW_NAMES)
    }
}
