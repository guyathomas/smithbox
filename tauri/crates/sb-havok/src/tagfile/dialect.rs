use crate::profile::HavokSdk;

/// What differs between the binary tagfiles of the SDK versions. Reading accepts every variant (section names, padding,
/// partial type bodies, member extra values, an absent PTCH), so the dialect mostly decides how files are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagfileDialect {
    /// The SDKV string, e.g. "20180100".
    pub sdk_version: &'static str,
    pub sdk: HavokSdk,
    /// TSTR, or TST1 in 2019 files.
    pub type_strings_section: &'static str,
    /// FSTR, or FST1 in 2019 files.
    pub field_strings_section: &'static str,
    /// TNA1, or TNAM in 2015 files.
    pub type_names_section: &'static str,
    /// TBDY, or TBOD in 2015 files.
    pub type_bodies_section: &'static str,
    /// The byte string sections are padded with: 0 (2018) or 0xFF (2019).
    pub string_padding: u8,
    /// Write a TCRF compendium reference when the compendium holds every type needed, instead of a TYPE section.
    pub write_compendium_reference: bool,
    /// Write back the TYPE section a file was read with, while it holds every type needed.
    pub reuse_type_section: bool,
    /// Number and write items in SDK order: pointed-to objects in the order found, each followed by the arrays and
    /// strings it owns breadth first, references numbered by member then array element with strings last. When false,
    /// items are written in the order they were found.
    pub sdk_item_order: bool,
    /// Align array items to at least 16 bytes (strings excepted).
    pub align_arrays_to_16: bool,
    /// Pad the DATA section to 16 bytes.
    pub pad_data_to_16: bool,
    /// Leave PTCH out when there are no pointers, and order its entries by type index.
    pub compact_patches: bool,
    /// Write equal strings once. When false, a string is written once per allocation (`Arc<str>`): reading gives the
    /// fields that share a string the same one, so a rewrite shares exactly the strings the original shared.
    pub merge_equal_strings: bool,
    /// With [`merge_equal_strings`](Self::merge_equal_strings) false: whether empty strings share one item. The files
    /// don't tell which ones did in a way the C# library could keep, so this picks one for the SDK.
    pub share_empty_strings: bool,
    /// Record hkRelArray pointers in PTCH (2018 does; 2019 only patches hkRelArray32).
    pub patch_rel_arrays: bool,
    /// Members flagged 0x80 carry an extra value after their flags (2019).
    pub member_extra_values: bool,
}

impl TagfileDialect {
    /// What the 2018 files hold.
    pub const HK2018: Self = Self {
        sdk_version: "20180100",
        sdk: HavokSdk::Hk2018,
        type_strings_section: "TSTR",
        field_strings_section: "FSTR",
        type_names_section: "TNA1",
        type_bodies_section: "TBDY",
        string_padding: 0,
        write_compendium_reference: true,
        reuse_type_section: true,
        sdk_item_order: true,
        align_arrays_to_16: true,
        pad_data_to_16: true,
        compact_patches: true,
        merge_equal_strings: false,
        share_empty_strings: true,
        patch_rel_arrays: true,
        member_extra_values: false,
    };

    /// The 2018 dialect exactly as HKLib's 2018 serializer writes it: always a TYPE section built from the registry,
    /// items in the order found, no extra alignment, PTCH always present.
    pub const HK2018_LEGACY: Self = Self {
        write_compendium_reference: false,
        reuse_type_section: false,
        sdk_item_order: false,
        align_arrays_to_16: false,
        pad_data_to_16: false,
        compact_patches: false,
        merge_equal_strings: true,
        patch_rel_arrays: false,
        ..Self::HK2018
    };

    /// Sekiro's 2016 files: laid out like 2018 files.
    pub const HK2016: Self =
        Self { sdk_version: "20160200", sdk: HavokSdk::Hk2016, share_empty_strings: false, ..Self::HK2018 };

    /// DS1R's 2015 files: the 2018 layout with other names for the type name and body sections.
    pub const HK2015: Self = Self {
        sdk_version: "20150100",
        sdk: HavokSdk::Hk2015,
        type_names_section: "TNAM",
        type_bodies_section: "TBOD",
        ..Self::HK2018
    };

    /// AC6's 2019 files.
    pub const HK2019: Self = Self {
        sdk_version: "20190100",
        sdk: HavokSdk::Hk2019,
        type_strings_section: "TST1",
        field_strings_section: "FST1",
        string_padding: 0xFF,
        merge_equal_strings: true,
        patch_rel_arrays: false,
        member_extra_values: true,
        ..Self::HK2018
    };

    /// The dialect of an SDK's files. None for the packfile SDKs.
    pub fn for_sdk(sdk: HavokSdk) -> Option<&'static Self> {
        match sdk {
            HavokSdk::Hk2015 => Some(&Self::HK2015),
            HavokSdk::Hk2016 => Some(&Self::HK2016),
            HavokSdk::Hk2018 => Some(&Self::HK2018),
            HavokSdk::Hk2019 => Some(&Self::HK2019),
            _ => None,
        }
    }
}
