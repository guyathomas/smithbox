// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * Why a command failed. The page shows `message`, which is already in the user's language, and decides by `code`.
 */
export type AppError = { code: ErrorCode, message: string, 
/**
 * For the log and a bug report, such as the file and the offset in it.
 */
details: string | null, };

export type Availability = { "kind": "Available" } | { "kind": "Off" } | { "kind": "Unsupported" } | { "kind": "Needs", editor: string, };

export type Cause = { "kind": "Edit", history: HistoryId, } | { "kind": "Undo", history: HistoryId, } | { "kind": "Redo", history: HistoryId, } | { "kind": "Live", history: HistoryId, } | { "kind": "Replace" };

export type Cell = { 
/**
 * One text for each part of the value; a vector has several. None when this column has no such object or field.
 */
text: Array<string>, 
/**
 * The objects of the target have different values. `text` is that of the first.
 */
mixed: boolean, 
/**
 * The value isn't the one its column is compared with ([`ColumnKind`]).
 */
differs: boolean, 
/**
 * In the first column: several projects changed this value, each to another one.
 */
conflict: boolean, };

/**
 * The objects that changed, were added or were removed.
 */
export type ChangedIds = "All" | { "These": Array<number> };

/**
 * What an action changed.
 */
export type Changes = { 
/**
 * Every document it touched. Unloading one of them drops the step.
 */
docs: Array<DocId>, ids: ChangedIds, reveal: Reveal | null, };

export type Choice = { 
/**
 * What the edit sends.
 */
value: string, label: string, };

/**
 * What a column is compared with, and so its colours.
 */
export type ColumnKind = "Edited" | "Vanilla" | "Other" | "Compared";

/**
 * Something beside or under a value.
 */
export type Decoration = { "kind": "Label", text: string, 
/**
 * False when another field of the object says that the value isn't one of these now.
 */
active: boolean, } | { "kind": "Hint", text: string, tip?: string, } | { "kind": "Warning", text: string, tip?: string, } | { "kind": "Reference", text: string, tip?: string, 
/**
 * Goes there. Null when it refers to nothing that exists.
 */
command: string | null, 
/**
 * Goes there in a new view, where that can be done.
 */
newView?: string, } | { "kind": "Menu", label: string, tip?: string, 
/**
 * Null for one that only says something. It is grey.
 */
command: string | null, } | { "kind": "IsReference" } | { "kind": "Action", label: string, tip?: string, command: string, args: unknown, } | { "kind": "Pick", label: string, link: unknown, } | { "kind": "Search", label: string, tip?: string, link: unknown, id: number, } | { "kind": "Custom", name: string, data: unknown, };

/**
 * How the history list and the undo menu call a step.
 */
export type Description = { name: string, 
/**
 * For the tooltip, such as the whole script of a mass edit.
 */
details: string | null, };

export type DocChanged = { project: ProjectId, cause: Cause, 
/**
 * [`Project::version`](crate::Project::version) after the change, which is now the version of these documents.
 */
version: number, docs: Array<DocId>, ids: ChangedIds, };

/**
 * An open document. One of the project's ids, like those of the objects in it.
 */
export type DocId = number;

export type ErrorCode = "Invalid" | "NotFound" | "NotLoaded" | "Refused" | "Held" | "Conflict" | "Unsupported" | "Cancelled" | "Io" | "Internal";

/**
 * Tells the page, the viewport and the servers that something changed. Events are small: whoever needs more asks.
 */
export type Event = { "kind": "doc-changed" } & DocChanged | { "kind": "view-changed" } & ViewChanged | { "kind": "files-changed" } & FilesChanged | { "kind": "task" } & TaskInfo | { "kind": "navigate" } & Navigate | { "kind": "projects-changed" } & ProjectsChanged | { "kind": "textures-saved" } & TexturesSaved | { "kind": "materials-changed" } & MaterialsChanged | { "kind": "previews-changed" } & PreviewsChanged | { "kind": "log" } & LogLine | { "kind": "settings-changed" } & SettingsChanged | { "kind": "viewport-changed" } & ViewportChanged | { "kind": "locale-changed" } | { "kind": "close-requested" };

export type FailedFile = { name: string, error: AppError, };

export type FilesChanged = { project: ProjectId, 
/**
 * All of them, not only those that changed.
 */
unsaved: Array<UnsavedFile>, };

/**
 * An undo history belongs to one view of an editor.
 */
export type HistoryId = { editor: string, view: number, };

/**
 * An open list. One of the project's ids.
 */
export type ListId = number;

/**
 * The answer of `list/open` and `list/refresh`.
 */
export type ListInfo = { list: ListId, version: number, count: number, docs: Array<DocId>, };

export type ListRow = { id: number, 
/**
 * The texts to show. An empty one keeps its place.
 */
cells: Array<string>, vanilla: VanillaStatus, depth: number, 
/**
 * Whether a branch of a tree is open. Null for a row without children.
 */
open: boolean | null, heading: boolean, selected: boolean, 
/**
 * The one of the selected rows that the other panels show.
 */
active: boolean, };

/**
 * The rows on screen.
 */
export type ListWindow = { list: ListId, 
/**
 * The rows are from this version of the list. Drop them when a refresh has given a newer one.
 */
version: number, count: number, first: number, rows: Array<ListRow>, };

export type LoadState = "Loading" | "Loaded";

export type LogLevel = "Debug" | "Information" | "Warning" | "Error";

export type LogLine = { 
/**
 * Counts up, so that the page can ask for the lines it missed.
 */
number: number, 
/**
 * Local time, `HH:mm:ss`.
 */
time: string, level: LogLevel, priority: LogPriority, 
/**
 * The part of the program it comes from.
 */
source: string, text: string, details: string | null, };

export type LogPriority = "Low" | "Normal" | "High";

/**
 * A material edit can settle before the viewports refresh. A save is ready immediately.
 */
export type MaterialsChanged = { project: ProjectId, saved: boolean, };

export type Navigate = { project: ProjectId, 
/**
 * As in the C# program's command queue: `param/select/new/NpcParam/100`.
 */
command: string, };

export type OpenProjectInfo = { id: ProjectId, 
/**
 * Which project in the list it is.
 */
guid: string, name: string, state: LoadState, };

export type Options = { "Inline": Array<Choice> } | { "Named": string };

/**
 * The cached model pictures of this project were cleared.
 */
export type PreviewsChanged = { project: ProjectId, };

/**
 * One open project. A project that is opened again gets a new one, so an outdated id never reaches it.
 */
export type ProjectId = number;

export type ProjectsChanged = { open: Array<OpenProjectInfo>, selected: ProjectId | null, };

export type PropertyColumn = { 
/**
 * Empty for the only column.
 */
label: string, kind: ColumnKind, };

/**
 * An edit in the grid. Text is parsed in Rust, by the type of the field.
 */
export type PropertyEdit = { "kind": "Set", path: string, text: Array<string | null>, } | { "kind": "Step", path: string, part: number, steps: number, } | { "kind": "Insert", path: string, index: number, 
/**
 * One of the `entries` of [`Widget::List`]. Without it a default one is added.
 */
entry?: string, } | { "kind": "Remove", path: string, index: number, } | { "kind": "Revert", path: string, };

export type PropertyRow = { 
/**
 * As `sb-fields` writes it: `EntityData.EntityID`, `EntityGroupIDs[3]`.
 */
path: string, 
/**
 * The C# name, for search, mass edit and copying.
 */
name: string, label: string, help: string, depth: number, widget: Widget, 
/**
 * One for each column.
 */
cells: Array<Cell>, readOnly: boolean, 
/**
 * How many rows are inside this one, whether it is open or not.
 */
children: number, decorations: Array<Decoration>, };

/**
 * Selects these objects afterwards.
 */
export type Reveal = { editor: string, view: number, objects: Array<number>, };

export type SaveReport = { saved: Array<string>, 
/**
 * These are still unsaved.
 */
failed: Array<FailedFile>, warnings: Array<string>, };

export type SaveScope = { "kind": "Current", view: number, } | { "kind": "All" };

export type SettingsChanged = { 
/**
 * The C# names of the settings that changed. Empty when all may have.
 */
keys: Array<string>, };

/**
 * One step in a history.
 */
export type StepId = number;

/**
 * What a grid shows: one object, or several that are edited together.
 */
export type Target = { 
/**
 * `param/row`, `map/entity`, `hkx/object`.
 */
source: string, objects: Array<number>, 
/**
 * The view of the editor it is shown in, for a provider whose rows depend on that: on a search, or on an object that is
 * compared. An edit doesn't depend on it.
 */
view?: number, };

export type TaskId = number;

export type TaskInfo = { id: TaskId, project: ProjectId | null, command: string, 
/**
 * For the user. Empty for a task that isn't worth showing.
 */
title: string, 
/**
 * From 0 to 1, or null when it isn't known.
 */
progress: number | null, message: string, state: TaskState, };

export type TaskState = "Waiting" | "Running" | "Done" | "Failed" | "Cancelled";

/**
 * Containers with textures were written, so scenes and icons that show some of them load them again.
 */
export type TexturesSaved = { project: ProjectId, 
/**
 * The paths of the containers in the game. None when any of them can be another one.
 */
files: Array<string>, };

export type TimelineBar = { id: TimelineId, row: number, start: number, 
/**
 * `None`: to the end of the timeline. That end can't be dragged.
 */
end: number | null, label: string, 
/**
 * For CSS, also `var(--name)`.
 */
color: string, selected: boolean, 
/**
 * The one of several selected whose values the properties show.
 */
primary: boolean, edit: TimelineEdit, 
/**
 * Can't be selected either: a press does what it does beside the bars.
 */
locked: boolean, 
/**
 * Paler, such as what a filter leaves out.
 */
dull: boolean, 
/**
 * Won't have any effect.
 */
hatched: boolean, 
/**
 * The colour of a triangle in the corner.
 */
corner?: string, 
/**
 * A colour.
 */
outline?: string, 
/**
 * Times of small diamonds on the bar, which are only there to be seen.
 */
points?: Array<number>, };

/**
 * What a drag or an arrow key asks for, on everything that is selected. A distance in frames and no new times, as Rust does the
 * arithmetic. It is a whole number unless the user asked for exact times.
 *
 * `id` is the item that was taken hold of. Change nothing when that item is there and isn't selected: the press on it may have
 * been refused, and then something else would be moved.
 */
export type TimelineDrag = { "kind": "move", id: TimelineId, by: number, copy: boolean, } | { "kind": "start", id: TimelineId, by: number, } | { "kind": "end", id: TimelineId, by: number, } | { "kind": "scale", id: TimelineId, pivot: number, factor: number, copy: boolean, };

/**
 * What of a bar can be dragged.
 */
export type TimelineEdit = { move: boolean, start: boolean, end: boolean, };

/**
 * What a press beside the bars and marks of a row does.
 */
export type TimelineEmpty = "box" | "scrub";

/**
 * The same item has the same one again after an undo. No bar has the id of a mark. A mark that stands for several keys has an
 * id of its own. An item keeps its id while a live edit moves it; without live edits it may be made of the row and the frame.
 */
export type TimelineId = number | string;

export type TimelineMark = { id: TimelineId, row: number, at: number, color: string, shape: TimelineShape, 
/**
 * From its middle to its edge, in rem.
 */
size?: number, selected: boolean | "some", };

/**
 * What the user wants to have selected.
 */
export type TimelinePicked = { "kind": "only", id: TimelineId, } | { "kind": "toggle", id: TimelineId, } | { "kind": "add", id: TimelineId, } | { "kind": "none" } | { "kind": "box", rows: [number, number], span: TimelineSpan, add: boolean, };

export type TimelineRow = { 
/**
 * Unique in the timeline, and the same for the same row when the rows are made anew.
 */
id: string, label: string, 
/**
 * How far it is indented, in steps.
 */
depth: number, tone?: TimelineTone, 
/**
 * `None`: there is nothing to fold.
 */
open?: boolean, empty: TimelineEmpty, };

export type TimelineShape = "diamond" | "square";

/**
 * From one time to a later one.
 */
export type TimelineSpan = { start: number, end: number, };

export type TimelineTone = "dull" | "active";

/**
 * What the page needs: what is seen and half as much on each side.
 */
export type TimelineWindow = { firstRow: number, 
/**
 * Not included.
 */
lastRow: number, from: number, to: number, 
/**
 * Frames in a pixel. Marks that are closer than that can be joined to one.
 */
perPixel: number, };

export type UnsavedFile = { editor: string, 
/**
 * As the prompt lists it.
 */
name: string, doc: DocId | null, };

export type Use = { editor: string, text: string, 
/**
 * The link that goes there.
 */
command: string | null, };

/**
 * How something compares with the game's own copy, as `VanillaStatus.cs`.
 */
export type VanillaStatus = "None" | "NoVanilla" | "Unchanged" | "Modified" | "Added";

export type ViewChange = "Opened" | "Closed" | "Active" | "Selection" | "Filter" | "History";

export type ViewChanged = { project: ProjectId, editor: string, view: number, change: ViewChange, };

export type ViewportChange = "Camera" | "Grids" | "Loads";

/**
 * Something that the page shows beside or over the picture of a 3D viewport.
 */
export type ViewportChanged = { viewport: number, change: ViewportChange, };

/**
 * How a value is shown and edited.
 */
export type Widget = { "kind": "Text", multiline: boolean, } | { "kind": "Number", 
/**
 * What one step of a drag adds. Null for a number that can't be dragged.
 */
step: number | null, } | { "kind": "Bool" } | { "kind": "Enum", options: Options, } | { "kind": "Flags", options: Options, } | { "kind": "Vector", labels: Array<string>, step: number | null, } | { "kind": "Color", alpha: boolean, max: number, } | { "kind": "Bytes" } | { "kind": "Group" } | { "kind": "List", resizable: boolean, 
/**
 * The kinds of entries to choose from when one is added, by the names for [`PropertyEdit::Insert`]. Empty when all
 * entries are of one kind.
 */
entries?: Array<string>, } | { "kind": "Custom", name: string, data: unknown, };
