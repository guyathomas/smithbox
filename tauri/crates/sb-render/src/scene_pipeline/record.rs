use sb_io::{Matrix4x4, Vector4};

/// What a buffer of the graphics card can hold, with the layout of WGSL. All of it consists of 4-byte numbers.
pub trait Record {
    const SIZE: u64;

    fn write(&self, bytes: &mut Vec<u8>);

    fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(Self::SIZE as usize);
        self.write(&mut bytes);
        bytes
    }
}

macro_rules! numbers {
    ($($number:ty)*) => {$(
        impl Record for $number {
            const SIZE: u64 = 4;

            fn write(&self, bytes: &mut Vec<u8>) {
                bytes.extend_from_slice(&self.to_le_bytes());
            }
        }
    )*};
}
numbers!(f32 u32);

impl Record for Vector4 {
    const SIZE: u64 = 16;

    fn write(&self, bytes: &mut Vec<u8>) {
        [self.x, self.y, self.z, self.w].write(bytes);
    }
}

impl Record for Matrix4x4 {
    const SIZE: u64 = 64;

    fn write(&self, bytes: &mut Vec<u8>) {
        self.rows().write(bytes);
    }
}

impl<T: Record, const N: usize> Record for [T; N] {
    const SIZE: u64 = T::SIZE * N as u64;

    fn write(&self, bytes: &mut Vec<u8>) {
        self.iter().for_each(|item| item.write(bytes));
    }
}

/// A struct that shaders read. Its fields follow each other without gaps, so that what WGSL aligns has to be filled up with
/// fields that begin with an underscore. A test compares it with the shader's.
macro_rules! record {
    (
        $(#[$attribute:meta])*
        pub struct $name:ident {
            $($(#[$field_attribute:meta])* $visibility:vis $field:ident: $type:ty,)*
        }
    ) => {
        $(#[$attribute])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct $name {
            $($(#[$field_attribute])* $visibility $field: $type,)*
        }

        impl $crate::scene_pipeline::record::Record for $name {
            const SIZE: u64 = 0 $(+ <$type as $crate::scene_pipeline::record::Record>::SIZE)*;

            fn write(&self, bytes: &mut Vec<u8>) {
                $($crate::scene_pipeline::record::Record::write(&self.$field, bytes);)*
            }
        }

        #[cfg(test)]
        impl $name {
            /// The name of each field, where it begins and how long it is
            pub(super) fn fields() -> Vec<(&'static str, u64, u64)> {
                let sizes = [$((stringify!($field), <$type as $crate::scene_pipeline::record::Record>::SIZE)),*];
                let mut start = 0;
                sizes.map(|(name, size)| {
                    start += size;
                    (name, start - size, size)
                }).to_vec()
            }
        }
    };
}
pub(super) use record;
