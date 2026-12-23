//! The AC Assembly tool of Armored Core VI (`ParamAcAssemblyTool.cs`): the designs that rows of `CharaInitParam` name in
//! `assemDataID`. In the game a design wins over the fields of the row. Package `param-ac-assembly` (tauri/docs/waves.md).
//!
//! The designs are read when the tool is shown. Their binder is then an open document of the Param Editor, saved with the
//! params or by itself. [`Designs`](designs::Designs) is the part of the project that has them.
//!
//! What differs from C#:
//! - A section keeps its name as it is. C# cuts the last of 16 letters off, and writes `?` for what isn't ASCII.
//! - An ID that a slot has no room for is refused. C# stores another one.
//! - After an undo back to what is in the file nothing is unsaved. When the undo comes after the save, the next one writes
//!   the very bytes that were there.
//! - When a new design is undone after it was saved, the entries are numbered again. C# leaves a gap.
//! - The binder is read again for a save, and only designs with changes are replaced in it.
//! - Designs that couldn't be read can be loaded again, without opening the project again.
//! - A name has at most 64 characters; C# measures its field in bytes.
//! - The designs of a binder may have 64 MB together. One that would need more is damaged.
//! - What can't be decompressed gets one message, where C# shows those of .NET. The compressed bytes are those of another
//!   zlib.
//! - The page is there for every game and says that only Armored Core VI has designs. C# leaves it out.
//! - The designs can also be saved while none is shown. All records of the paint are on the page, not in a box that opens,
//!   and beside a part is a button to its row.

mod binder;
mod commands;
pub mod design;
mod designs;
mod lists;

use sb_contract::Registry;

pub use binder::{close, mark_unsaved, pending_file};
pub use commands::{AcDesign, AcNewDesign, AcOtherSlot, AcPanel, AcPart, AcRow};
pub use designs::{Designs, Stored};

pub fn register(r: &mut Registry) {
    binder::register(r);
    commands::register(r);
    lists::register(r);
}
