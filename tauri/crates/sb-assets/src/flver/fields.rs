//! Access by C# name to everything in a FLVER2 model, for the properties, searches and comparisons of the Model Editor.
//!
//! - Left out are properties that only repeat others: `Mesh.Dynamic` (`UseBoneWeights` as a number), the `Size` of layouts
//!   and their members, and `Compression`, which reading gives beside the model.
//! - A `GXList` is a list in C#; its items are called `Items` here.
//! - The values of vertices are hidden: C# has fields there, and the editor only looks for properties.
//! - Flags are an enum with the attribute `Flags`. Several at once have no name, where C# writes and reads `Mesh, Bone`.
//! - C# can't add an item to a list of `LayoutMember`, `Vertex`, `VertexBuffer` or `SkeletonSet.Bone`, as it doesn't know
//!   what a new one is. Here there is a default.

use super::flver2::{
    BoundingBoxes, FaceSet, Flver2, GxItem, GxList, Header, Material, Mesh, SkeletonBone, SkeletonSet, Texture,
    TilingType, VertexBuffer,
};
use super::{BufferLayout, Dummy, LayoutMember, LayoutSemantic, LayoutType, Node, Vertex, VertexColor};
use sb_fields::{
    Attribute, Described, EnumDesc, EnumOption, EnumRef, EnumRepr, EnumValue, Field, FieldError, FieldType, Items,
    NodeMut, Object, TypeDesc, TypeRef, Value,
};
use std::borrow::Cow;
use std::sync::LazyLock;

/// For enums of `file_enum!`, which only have their known values.
macro_rules! enums {
    ($($type:ident: $repr:ident $desc:ident as $name:literal { $($option:ident)* })*) => {$(
        static $desc: EnumDesc = EnumDesc {
            name: Cow::Borrowed($name),
            repr: EnumRepr::$repr,
            options: Cow::Borrowed(&[
                $(EnumOption { name: Cow::Borrowed(stringify!($option)), value: $type::$option as i64 }),*
            ]),
            closed: true,
        };

        impl Field for $type {
            fn field_type() -> FieldType {
                FieldType::Enum(EnumRef::Static(&$desc))
            }

            fn get(&self) -> Value {
                EnumValue { ty: EnumRef::Static(&$desc), value: *self as i64 }.into()
            }

            fn set(&mut self, value: Value) -> sb_fields::Result<()> {
                let number = Self::field_type().convert(value)?.as_integer();
                // The conversion only lets these through
                if let Some(known) = [$($type::$option),*].into_iter().find(|option| Some(*option as i128) == number) {
                    *self = known;
                }
                Ok(())
            }
        }
    )*};
}

enums! {
    TilingType: U8 TILING_TYPE as "SoulsFormats.FLVER2+Texture+TilingType" {
        None Repeat MirrorRepeat Clamp Border MirrorOnce
    }
    LayoutType: U32 LAYOUT_TYPE as "SoulsFormats.FLVER+LayoutType" {
        Float1 Float2 Float3 Float4 Color UByte4 Byte4 UByte4Norm Byte4Norm Short2 Short4 UShort2 UShort4 Short4Norm Half2
        Half4 Byte4E EdgeCompressed
    }
    LayoutSemantic: U32 LAYOUT_SEMANTIC as "SoulsFormats.FLVER+LayoutSemantic" {
        Position BoneWeights BoneIndices Normal UV Tangent Bitangent VertexColor
    }
}

/// A number whose bits have names. The field has the attribute `Flags`, as the C# enum does.
static NODE_FLAGS: EnumDesc = EnumDesc {
    name: Cow::Borrowed("SoulsFormats.FLVER+Node+NodeFlags"),
    repr: EnumRepr::I32,
    options: Cow::Borrowed(&[
        option("Disabled", Node::DISABLED as i64),
        option("DummyOwner", Node::DUMMY_OWNER as i64),
        option("Mesh", Node::MESH as i64),
        option("Bone", Node::BONE as i64),
    ]),
    closed: false,
};

static FACE_SET_FLAGS: EnumDesc = EnumDesc {
    name: Cow::Borrowed("SoulsFormats.FLVER2+FaceSet+FSFlags"),
    repr: EnumRepr::U32,
    options: Cow::Borrowed(&[
        option("None", 0),
        option("LodLevel1", FaceSet::LOD_LEVEL1 as i64),
        option("LodLevel2", FaceSet::LOD_LEVEL2 as i64),
        option("LodLevelEx", FaceSet::LOD_LEVEL_EX as i64),
        option("EdgeCompressed", FaceSet::EDGE_COMPRESSED as i64),
        option("MotionBlur", FaceSet::MOTION_BLUR as i64),
    ]),
    closed: false,
};

const fn option(name: &'static str, value: i64) -> EnumOption {
    EnumOption { name: Cow::Borrowed(name), value }
}

/// `sb_fields::fields!` for a struct with one number of flags, which is given as the enum it is in C#.
macro_rules! fields_with_flags {
    ($($type:ident as $name:literal ($flags:ident: $repr:ident is $desc:ident) {
        $($field:ident $label:literal),* $(,)?
    })*) => {$(
        const _: () = {
            static TYPE: LazyLock<TypeDesc> = LazyLock::new(|| {
                let new = <$type as Default>::default();
                let mut fields = vec![$(sb_fields::field_desc!(new.$field, $label)),*];
                let flags = &mut fields[Index::$flags as usize];
                flags.ty = FieldType::Enum(EnumRef::Static(&$desc));
                flags.default = named(&$desc, new.$flags.into());
                flags.attributes = vec![Attribute { name: Cow::Borrowed("Flags"), args: Cow::Borrowed(&[]) }];
                TypeDesc { name: Cow::Borrowed($name), variant_of: None, fields }
            });

            // Doesn't compile if a field isn't listed
            #[allow(dead_code)]
            fn all_listed(value: &$type) {
                let $type { $($field: _),* } = value;
            }

            sb_fields::field_access! { $type { $($field)* } }

            impl Object for $type {
                fn object_type(&self) -> TypeRef {
                    TypeRef::Static(&TYPE)
                }

                fn get_at(&self, index: usize) -> Option<Value> {
                    if index == Index::$flags as usize {
                        return Some(named(&$desc, self.$flags.into()));
                    }
                    self.field(index).map(Field::get)
                }

                fn set_at(&mut self, index: usize, value: Value) -> sb_fields::Result<()> {
                    if index == Index::$flags as usize {
                        // Converting checks the range
                        if let Value::Enum(value) = FieldType::Enum(EnumRef::Static(&$desc)).convert(value)? {
                            self.$flags = value.value as $repr;
                        }
                        return Ok(());
                    }
                    let len = TYPE.fields.len();
                    self.field_mut(index).ok_or(FieldError::OutOfRange { index, len })?.set(value)
                }

                fn node_at(&self, index: usize) -> sb_fields::Node<'_> {
                    self.field(index).map_or(sb_fields::Node::Leaf, Field::node)
                }

                fn node_at_mut(&mut self, index: usize) -> NodeMut<'_> {
                    self.field_mut(index).map_or(NodeMut::Leaf, Field::node_mut)
                }
            }

            impl Described for $type {
                fn describe() -> TypeRef {
                    TypeRef::Static(&TYPE)
                }
            }

            impl Field for $type {
                fn field_type() -> FieldType {
                    FieldType::Object(Self::describe())
                }

                fn get(&self) -> Value {
                    sb_fields::snapshot(self).into()
                }

                fn set(&mut self, value: Value) -> sb_fields::Result<()> {
                    match value {
                        Value::Object(object) => sb_fields::assign(self, &object),
                        value => Err(FieldError::Mismatch { expected: $name.to_string(), value: value.to_string() }),
                    }
                }

                fn node(&self) -> sb_fields::Node<'_> {
                    sb_fields::Node::Object(self)
                }

                fn node_mut(&mut self) -> NodeMut<'_> {
                    NodeMut::Object(self)
                }
            }
        };
    )*};
}

fn named(desc: &'static EnumDesc, value: i64) -> Value {
    EnumValue { ty: EnumRef::Static(desc), value }.into()
}

fields_with_flags! {
    Node as "SoulsFormats.FLVER+Node" (flags: i32 is NODE_FLAGS) {
        name "Name",
        parent_index "ParentIndex",
        first_child_index "FirstChildIndex",
        next_sibling_index "NextSiblingIndex",
        previous_sibling_index "PreviousSiblingIndex",
        translation "Translation",
        rotation "Rotation",
        scale "Scale",
        bounding_box_min "BoundingBoxMin",
        bounding_box_max "BoundingBoxMax",
        flags "Flags",
    }
    FaceSet as "SoulsFormats.FLVER2+FaceSet" (flags: u32 is FACE_SET_FLAGS) {
        flags "Flags",
        triangle_strip "TriangleStrip",
        cull_backfaces "CullBackfaces",
        unk06 "Unk06",
        indices "Indices",
    }
}

sb_fields::fields! {
    Flver2 as "SoulsFormats.FLVER2" {
        header "Header",
        dummies "Dummies",
        materials "Materials",
        gx_lists "GXLists",
        nodes "Nodes",
        meshes "Meshes",
        buffer_layouts "BufferLayouts",
        skeletons "Skeletons",
    }
    Header as "SoulsFormats.FLVER2+FLVERHeader" {
        big_endian "BigEndian",
        version "Version",
        bounding_box_min "BoundingBoxMin",
        bounding_box_max "BoundingBoxMax",
        unicode "Unicode",
        unk4a "Unk4A",
        unk4b "Unk4B",
        unk4c "Unk4C",
        unk5c "Unk5C",
        unk5d "Unk5D",
        unk68 "Unk68",
        special_modifier "SpecialModifier",
        unk74 "Unk74",
    }
    Dummy as "SoulsFormats.FLVER+Dummy" {
        position "Position",
        forward "Forward",
        upward "Upward",
        reference_id "ReferenceID",
        parent_bone_index "ParentBoneIndex",
        attach_bone_index "AttachBoneIndex",
        color "Color",
        follow_attach_bone "FollowAttachBone",
        use_upward_vector "UseUpwardVector",
        unk30 "Unk30",
        unk34 "Unk34",
    }
    Material as "SoulsFormats.FLVER2+Material" {
        name "Name",
        mtd "MTD",
        textures "Textures",
        gx_index "GXIndex",
        index "Index",
    }
    Texture as "SoulsFormats.FLVER2+Texture" {
        param_name "ParamName",
        path "Path",
        tiling_scale "TilingScale",
        tiling_type_u "TilingTypeU",
        tiling_type_v "TilingTypeV",
        unk14 "Unk14",
        unk18 "Unk18",
        unk1c "Unk1C",
    }
    GxList as "SoulsFormats.FLVER2+GXList" {
        items "Items",
        terminator_id "TerminatorID",
        terminator_length "TerminatorLength",
    }
    GxItem as "SoulsFormats.FLVER2+GXItem" {
        id "ID",
        unk04 "Unk04",
        data "Data",
    }
    Mesh as "SoulsFormats.FLVER2+Mesh" {
        use_bone_weights "UseBoneWeights",
        material_index "MaterialIndex",
        node_index "NodeIndex",
        bone_indices "BoneIndices",
        face_sets "FaceSets",
        vertex_buffers "VertexBuffers",
        vertices "Vertices",
        bounding_box "BoundingBox",
    }
    BoundingBoxes as "SoulsFormats.FLVER2+Mesh+BoundingBoxes" {
        min "Min",
        max "Max",
        unk "Unk",
    }
    VertexBuffer as "SoulsFormats.FLVER2+VertexBuffer" {
        edge_compressed "EdgeCompressed",
        buffer_index "BufferIndex",
        layout_index "LayoutIndex",
    }
    LayoutMember as "SoulsFormats.FLVER+LayoutMember" {
        stream "Stream",
        special_modifier "SpecialModifier",
        r#type "Type",
        semantic "Semantic",
        index "Index",
    }
    SkeletonSet as "SoulsFormats.FLVER2+SkeletonSet" {
        base_skeleton "BaseSkeleton",
        all_skeletons "AllSkeletons",
    }
    SkeletonBone as "SoulsFormats.FLVER2+SkeletonSet+Bone" {
        parent_index "ParentIndex",
        first_child_index "FirstChildIndex",
        next_sibling_index "NextSiblingIndex",
        previous_sibling_index "PreviousSiblingIndex",
        node_index "NodeIndex",
    }
    Vertex as "SoulsFormats.FLVER+Vertex" {
        position "Position" (hidden),
        bone_weights "BoneWeights" (hidden),
        bone_indices "BoneIndices" (hidden),
        normal "Normal" (hidden),
        normal_w "NormalW" (hidden),
        uvs "UVs" (hidden),
        tangents "Tangents" (hidden),
        bitangent "Bitangent" (hidden),
        colors "Colors" (hidden),
    }
    VertexColor as "SoulsFormats.FLVER+VertexColor" {
        a "A" (hidden),
        r "R" (hidden),
        g "G" (hidden),
        b "B" (hidden),
    }
}

/// A list, as in C#.
impl Field for BufferLayout {
    fn field_type() -> FieldType {
        Vec::<LayoutMember>::field_type()
    }

    fn get(&self) -> Value {
        Field::get(&self.0)
    }

    fn set(&mut self, value: Value) -> sb_fields::Result<()> {
        self.0.set(value)
    }

    fn node(&self) -> sb_fields::Node<'_> {
        sb_fields::Node::Items(&self.0 as &dyn Items)
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        NodeMut::Items(&mut self.0)
    }
}
