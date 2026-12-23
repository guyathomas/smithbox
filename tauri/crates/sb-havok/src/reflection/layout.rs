//! Recomputes type layouts under the rules of another C++ ABI.

use super::types::{member_flags, ArrayShape, Type, TypeKind};
use sb_io::{Error, Result};
use std::collections::{HashMap, HashSet};

/// The C++ ABI rules a Havok build laid its classes out with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HavokLayoutRules {
    /// For reports.
    pub name: &'static str,
    /// The Itanium C++ ABI (clang/gcc: PS4, Switch) places a derived class's first members in the tail padding of a
    /// non-POD base. MSVC (PC) starts them after the base's full size.
    pub reuse_base_tail_padding: bool,
    /// Types whose unlisted bytes (before a member or at the end) exist only in the source (MSVC) build, and are
    /// dropped. MSVC gives an empty secondary base storage, for one; the Itanium ABI folds it away.
    pub source_only_gaps: &'static [&'static str],
    /// Types whose own members keep starting after their base's full size even with `reuse_base_tail_padding`. Only
    /// where a game's files prove it.
    pub no_base_tail_reuse: &'static [&'static str],
}

impl HavokLayoutRules {
    /// MSVC, as PC builds use (DS3, ER, AC6...).
    pub const MSVC: Self =
        Self { name: "MSVC", reuse_base_tail_padding: false, source_only_gaps: &[], no_base_tail_reuse: &[] };

    /// The Itanium C++ ABI, as PS4 and Switch builds use (DB_NT).
    pub const ITANIUM: Self = Self {
        name: "Itanium",
        reuse_base_tail_padding: true,
        // Proven by DB_NT's files: geometry follows hknpCompositeShape directly
        source_only_gaps: &["hknpExternMeshShape"],
        no_base_tail_reuse: &[],
    };

    /// Itanium, with what BB's (PS4, hk_2014) files show of their own: the members of hknpShape and
    /// hknpShapeMassProperties stay at DS3's offsets.
    pub const ITANIUM_BB: Self = Self {
        name: "Itanium (BB)",
        reuse_base_tail_padding: true,
        source_only_gaps: &["hknpExternMeshShape"],
        no_base_tail_reuse: &["hknpShape", "hknpShapeMassProperties"],
    };
}

/// One type's layout under a set of [`HavokLayoutRules`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HavokTypeLayout {
    /// sizeof: `data_size` rounded up to `alignment`.
    pub size: i32,
    pub alignment: i32,
    /// The end of the last member (the Itanium "dsize"), where a derived class may continue.
    pub data_size: i32,
    /// Whether the type is POD for layout purposes (its tail padding is never reused).
    pub pod: bool,
    /// The offsets of the type's own members (not inherited ones), in registry order.
    pub member_offsets: Vec<i32>,
}

/// Recomputes the layouts of a registry's types under other ABI rules. A registry describes the layout of one build
/// (the PC one, for every registry there is); a console build of the same SDK may place members differently. Records
/// are recomputed from their members' alignments and sizes; everything else keeps the registry's size and alignment,
/// apart from fixed arrays, which follow their element. Gaps the source layout can't explain from its members
/// (unlisted members, a vtable) are kept as opaque blocks, and listed in `notes`.
#[derive(Debug)]
pub struct HavokLayout {
    pub pointer_size: i32,
    pub target: HavokLayoutRules,
    /// The registry's record alignments are too low (the hk_2014 registry): a record whose size is its members' end
    /// rounded up to 16 is taken as 16-aligned. Registries from the runtime or from files don't need it.
    pub infer_align16: bool,
    /// Gaps in the source layout that were kept as opaque blocks, and members the source places before their own
    /// alignment allows (the registry's alignment for them is then too big).
    pub notes: Vec<String>,
    layouts: HashMap<u32, HavokTypeLayout>,
    in_progress: HashSet<u32>,
}

impl HavokLayout {
    /// The pointer size is that of the build the registry describes. A layout is for the types of one registry.
    pub fn new(pointer_size: i32, target: HavokLayoutRules, infer_align16: bool) -> Self {
        Self {
            pointer_size,
            target,
            infer_align16,
            notes: Vec::new(),
            layouts: HashMap::new(),
            in_progress: HashSet::new(),
        }
    }

    pub fn get(&mut self, ty: Type) -> Result<HavokTypeLayout> {
        // Copies of a type are laid out apart: some differ
        let index = ty.index();
        if let Some(cached) = self.layouts.get(&index) {
            return Ok(cached.clone());
        }
        if !self.in_progress.insert(index) {
            return Err(Error::invalid_operation(format!("{ty} contains itself.")));
        }

        let layout = match (ty.kind(), ty.sub_type()) {
            (TypeKind::Record, _) => self.record(ty)?,
            (TypeKind::Array, Some(element)) if &*ty.name == "T[N]" => self.fixed_array(ty, element)?,
            _ => HavokTypeLayout {
                size: ty.size,
                alignment: own_alignment(ty),
                data_size: ty.size,
                pod: !has_constructor(ty),
                member_offsets: Vec::new(),
            },
        };

        self.in_progress.remove(&index);
        self.layouts.insert(index, layout.clone());
        Ok(layout)
    }

    fn fixed_array(&mut self, ty: Type, element: Type) -> Result<HavokTypeLayout> {
        let count = ty.format >> 8;
        let e = self.get(element)?;
        // The math types (hkVector4 and the like) are fixed arrays of floats with their own alignment
        let alignment = if element.kind() == TypeKind::Record { e.alignment } else { own_alignment(ty) };
        let size = count * e.size;
        Ok(HavokTypeLayout { size, alignment, data_size: size, pod: e.pod, member_offsets: Vec::new() })
    }

    fn record(&mut self, ty: Type) -> Result<HavokTypeLayout> {
        let parent = ty.parent();
        let parent_layout = parent.map(|p| self.get(p)).transpose()?;
        let own = ty.fields().get(parent.map_or(0, |p| p.fields().len())..).unwrap_or_default();

        // A parentless, memberless record with a size is opaque: the vtable (hkBaseObject), or a class whose members
        // the registry doesn't list. Its tail is its own.
        if parent.is_none() && own.is_empty() {
            let vtable = &*ty.name == "hkBaseObject";
            return Ok(HavokTypeLayout {
                size: ty.size,
                alignment: if vtable { self.pointer_size } else { own_alignment(ty) },
                data_size: ty.size,
                pod: !vtable,
                member_offsets: Vec::new(),
            });
        }

        let source_only = self.target.source_only_gaps.contains(&&*ty.name);
        // The source layout's cursor (a registry is a non-reusing layout: members follow the parent's full size)
        let mut source_cursor = parent.map_or(0, |p| p.size);
        let mut cursor = match &parent_layout {
            None => 0,
            Some(p)
                if self.target.reuse_base_tail_padding
                    && !p.pod
                    && !self.target.no_base_tail_reuse.contains(&&*ty.name) =>
            {
                p.data_size
            }
            Some(p) => p.size,
        };
        let mut alignment = parent_layout.as_ref().map_or(1, |p| p.alignment);
        let mut pod = parent.is_none();
        let mut offsets = Vec::with_capacity(own.len());

        for member in own {
            let member_type = ty.field_type(member);
            let m = self.get(member_type)?;
            let expected = align_up(source_cursor, m.alignment);
            if member.offset > expected {
                // Something the registry doesn't list sits before this member: keep it, with the largest alignment
                // its source offset allows (up to the record's)
                let gap = member.offset - source_cursor;
                let dropped = if source_only { " (dropped: source only)" } else { "" };
                self.notes
                    .push(format!("{ty}: {gap} unlisted bytes at {source_cursor} before {}{dropped}", member.name));
                if !source_only {
                    cursor = align_up(cursor, largest_power_of_two_dividing(source_cursor, 16)) + gap;
                }
            } else if member.offset < expected {
                self.notes.push(format!(
                    "{ty}.{}: at {}, but its type {member_type} aligns to {}",
                    member.name, member.offset, m.alignment
                ));
            }

            // Keep a member the source packs tighter than its alignment where it was relative to its predecessor
            let offset = if member.offset < expected {
                cursor + (member.offset - source_cursor)
            } else {
                align_up(cursor, m.alignment)
            };
            offsets.push(offset);
            cursor = offset + m.size;
            source_cursor = member.offset + member_type.size;
            alignment = alignment.max(m.alignment);
            if !m.pod || member.flags & (member_flags::PRIVATE | member_flags::PROTECTED) != 0 {
                pod = false;
            }
        }

        // A class may declare a bigger alignment than its members need (hkCompressedMassProperties is 8-aligned)
        alignment = alignment.max(ty.alignment & 0xFFF);

        // A size that is the members' end rounded up to 16 is a 16-aligned class (HK_ALIGN16), not hidden members: the
        // hk_2014 class dumps record lower alignments than the classes have. BB proves it for hknpConvexShape, whose
        // 12 "unlisted" bytes on PC are where hknpConvexPolytopeShape's members go on PS4.
        if self.infer_align16
            && alignment < 16
            && ty.size > align_up(source_cursor, alignment)
            && ty.size == align_up(source_cursor, 16)
        {
            alignment = 16;
        }

        // Unlisted trailing members, past the source's own padding
        if ty.size > align_up(source_cursor, alignment) {
            let gap = ty.size - source_cursor;
            let dropped = if source_only { " (dropped: source only)" } else { "" };
            self.notes
                .push(format!("{ty}: {gap} unlisted bytes at {source_cursor} at the end (size {}){dropped}", ty.size));
            if !source_only {
                cursor = align_up(cursor, largest_power_of_two_dividing(source_cursor, 16)) + gap;
            }
        }

        Ok(HavokTypeLayout {
            size: align_up(cursor, alignment),
            alignment,
            data_size: cursor,
            pod,
            member_offsets: offsets,
        })
    }
}

/// Reference-counted pointers, dynamic arrays and strings have constructors; raw pointers and scalars don't.
fn has_constructor(ty: Type) -> bool {
    match ty.kind() {
        TypeKind::Pointer => &*ty.name != "T*",
        TypeKind::String => true,
        TypeKind::Array => {
            matches!(ty.array_shape(), ArrayShape::Array | ArrayShape::SimpleArray | ArrayShape::RelArray)
        }
        _ => false,
    }
}

fn own_alignment(ty: Type) -> i32 {
    (ty.alignment & 0xFFF).max(1)
}

fn align_up(value: i32, alignment: i32) -> i32 {
    if alignment <= 1 {
        value
    } else {
        (value + alignment - 1) / alignment * alignment
    }
}

fn largest_power_of_two_dividing(value: i32, max: i32) -> i32 {
    let mut a = 1;
    while a < max && value % (a * 2) == 0 {
        a *= 2;
    }
    a
}
