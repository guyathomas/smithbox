//! Whether events and files are the same (`Framework/EmevdCompare.cs`), for the comparison with the game's and for merging.
//! Names, which are in another file, and [`Event::empty_parameters_offset`], which only says how the file is written, don't count.

use sb_scripts::emevd::{Emevd, Event};

/// The same behaviour on a rest and the same body. The ID doesn't count.
pub fn same_event(a: &Event, b: &Event) -> bool {
    a.rest_behavior == b.rest_behavior && same_body(a, b)
}

/// The same instructions and parameters, in order.
pub fn same_body(a: &Event, b: &Event) -> bool {
    a.instructions == b.instructions && a.parameters == b.parameters
}

/// What a file has besides its events.
pub fn same_properties(a: &Emevd, b: &Emevd) -> bool {
    a.format == b.format && a.linked_file_offsets == b.linked_file_offsets && a.string_data == b.string_data
}
