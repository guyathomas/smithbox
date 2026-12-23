//! The part of the Text Editor. Not there yet: it needs the crate `ed-text`. Until then the tools say so.
//!
//! What it has to do, with the C# program's `McpTools.cs`, `McpProjectTools.cs` and `McpVanillaTools.cs`:
//!
//! * [`EditorPart::name`](super::EditorPart::name) is `text`; `require` fails with "The Text Editor is not enabled for this
//!   project." (`McpTools.cs`, `RequireTextEditor`).
//! * `words` are `("text", "text file(s)")` (`McpProjectTools.cs`, `SaveSync`), so that `save` says "No unsaved text
//!   changes." and "Saved 2 text file(s).". `save`, `undo` and the unsaved files in `get_status` need nothing else.
//! * `history` is that of the active view (`McpProjectTools.cs`, `Undo`).
//! * `compare` is `CompareText` (`McpVanillaTools.cs` lines 175 to 243): `file` finds a text file by its path or its name
//!   (`RequireTextFile`), `fmg` an FMG by ID or name (`RequireFmg`), `item` one entry. The game's is `FindVanillaFmg` (lines
//!   840 to 853).
//! * `revert` is `RevertText` (lines 663 to 713), as one step to undo.
//!
//! The fixtures of what those answer have to be recorded then, as `CoreMcpHost.cs` does it for the params.

use ed_text as _;
use sb_contract::Registry;

pub(super) fn register(_r: &mut Registry) {}
