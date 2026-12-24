// All records of materials, and all tables of the lighting, in rows of 16 bytes. They hold numbers of any kind, so they are whole ones
// here.
@group(4) @binding(0) var<storage, read> materials: array<vec4<u32>>;
