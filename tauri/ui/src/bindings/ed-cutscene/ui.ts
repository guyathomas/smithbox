// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ChangedIds, Changes, DocId, ErrorCode, Reveal, TimelineBar, TimelineDrag, TimelineEdit, TimelineEmpty, TimelineId, TimelinePicked, TimelineRow, TimelineSpan, TimelineTone } from '../contract'

export type AddCutActor = { view: number, cut: number, source: NewActorSource, 
/**
 * The one of `cutscene/character/read`.
 */
character: string, animation: string, loops: boolean, position: [number, number, number], 
/**
 * In degrees.
 */
facing: number, 
/**
 * What a human wears, in games whose files say it.
 */
equip: number | null, };

export type AddCutsceneEvent = { view: number, 
/**
 * The type of its resource, one of `cutscene/templates`.
 */
kind: number, frame: number, 
/**
 * The timeline it goes under, or at the top of the cut.
 */
under: number | null, };

export type AddCutsceneKey = { view: number, event: number, 
/**
 * Of the row with the sequence.
 */
path: string, 
/**
 * Of the cut.
 */
frame: number, };

export type ApplyCameraClip = { view: number, camera: number, file: string, startFrame: number, 
/**
 * Changes the speed so that it ends with the cut.
 */
fit: boolean, 
/**
 * The frames from one key to the next. 0 makes about one key for each sample.
 */
keyStep: number, };

/**
 * What a save writes the clip as.
 */
export type CameraClipFormat = "Auto" | "Spline" | "Interleaved";

export type CameraKeyAt = { view: number, camera: number, frame: number, };

/**
 * How a key goes over into the next one.
 */
export type CameraKeyCurve = "Smooth" | "Linear" | "Hold";

export type CameraKeyRow = { frame: number, position: [number, number, number], 
/**
 * In degrees, as the field of view.
 */
rotation: [number, number, number], fov: number, curve: CameraKeyCurve, };

/**
 * How the keys of a camera make its motion.
 */
export type CameraKeysMode = "Vanilla" | "Offset" | "Keyed";

export type CameraMotion = { isSpline: boolean, frames: number, };

/**
 * A camera for the readout of the playhead.
 */
export type CameraOfCut = { 
/**
 * The id of its resource.
 */
camera: number, name: string, 
/**
 * The first frame of each of its events, and the one after the last. The first camera that has the playhead is shown, or else the first of all.
 */
spans: Array<[number, number]>, 
/**
 * The field of view in degrees at each frame, or none without one.
 */
fovs: Array<number | null>, };

export type ChangeCutLength = { view: number, cutscene: DocId, cut: number, 
/**
 * The new number of frames, from 2 on.
 */
frames: number, mode: CutLengthMode, };

export type CheckCutsceneName = { naming: CutsceneNaming, cutscene: DocId, cut: number | null, name: string, };

export type CheckedCutsceneName = { 
/**
 * Why it can't be this one.
 */
refusal: string | null, 
/**
 * It has this name already.
 */
isSame: boolean, 
/**
 * What scripts will call the cutscene.
 */
hint: string | null, };

export type ChooseCutsceneMap = { view: number, map: string | null, };

export type ConvertCamera = { view: number, camera: number, 
/**
 * The frames from one key to the next.
 */
every: number, };

export type CopiedCut = { cut: string, cutscene: string, };

export type CopiedCutscene = { cutscene: DocId, name: string, };

/**
 * What gives an actor its looks.
 */
export type CutActorLooks = { "kind": "equip", value: number, } | { "kind": "player" } | { "kind": "part", name: string, charaInit: number | null, } | { "kind": "unresolved" } | { "kind": "own" };

export type CutActorRow = { 
/**
 * The id of its resource.
 */
actor: number, name: string, model: string | null, looks: CutActorLooks, };

/**
 * The actors of the cut that a view shows, and what a new one needs.
 */
export type CutActors = { cut: number | null, actors: Array<CutActorRow>, 
/**
 * Whether there is an animation that an actor can be in.
 */
canAdd: boolean, 
/**
 * Whether the files of this game say what a human character wears. Else its part of the map does.
 */
hasEquip: boolean, 
/**
 * In front of the player, for a new actor.
 */
position: [number, number, number], facing: number, 
/**
 * The map behind the cutscene.
 */
map: string | null, 
/**
 * Whether the Map Editor has it open, so that it can get a new part.
 */
isMapOpen: boolean, 
/**
 * The parts that the cutscene has as actors, in lower case.
 */
usedParts: Array<string>, docs: Array<DocId>, version: number, };

/**
 * What the clips do with the new length.
 */
export type CutLengthMode = "Hold" | "Loop" | "Stretch";

/**
 * What a change does.
 */
export type CutLengthPreview = { extended: number, trimmed: number, removed: number, 
/**
 * The first of those that are removed.
 */
listed: Array<string>, keysDropped: number, cameraKeysDropped: number, 
/**
 * How many folders of Havok files are written anew.
 */
folders: number, };

/**
 * Whether a cut can be moved, and where its player is.
 */
export type CutPlacement = { cut: number | null, player: PlayerStand | null, 
/**
 * Whether a part of it has an `offset.sib`, which can be moved.
 */
canMove: boolean, 
/**
 * Whether a part of it has none, and stays where it is.
 */
hasFixed: boolean, 
/**
 * The animation whose placement the player is in, or else the first that can be moved.
 */
placement: number | null, docs: Array<DocId>, version: number, };

export type CutsceneActorInfo = { name: string, event: number | null, model: string | null, bones: number | null, };

export type CutsceneAtFrame = { view: number, 
/**
 * Where the playhead is.
 */
frame: number, };

/**
 * The camera whose event a view has selected.
 */
export type CutsceneCamera = { 
/**
 * The id of its resource.
 */
camera: number, name: string, 
/**
 * None when it has no clip in the Havok file, or that isn't read.
 */
clip: CameraMotion | null, mode: CameraKeysMode, format: CameraClipFormat, keys: Array<CameraKeyRow>, 
/**
 * The frame of the selected key.
 */
key: number | null, 
/**
 * The game has no such cutscene, so keys can only be added to what the project's file has.
 */
lacksVanilla: boolean, docs: Array<DocId>, version: number, };

export type CutsceneCameraInfo = { name: string, 
/**
 * The first of its events.
 */
event: number | null, 
/**
 * From the start of the first event to the end of the last.
 */
frames: [number, number] | null, 
/**
 * In degrees, at the playhead.
 */
fov: number | null, near: number, far: number, };

export type CutsceneCharacter = { id: string, alias: string | null, };

/**
 * A character that can be an actor.
 */
export type CutsceneMapEnemy = { 
/**
 * Its index in `places`.
 */
place: number, 
/**
 * In lower case.
 */
model: string, isHuman: boolean, 
/**
 * What it wears, or -1.
 */
charaInit: number, npcParam: number, };

export type CutsceneMapPlace = { name: string, 
/**
 * Its class: `Enemy`, `Player`...
 */
kind: string, position: [number, number, number], 
/**
 * In degrees.
 */
facing: number, };

/**
 * Why the entries of a cutscene's menu can't be used, and what Delete does.
 */
export type CutsceneMenu = { renameRefusal: string | null, deleteRefusal: string | null, deleteHelp: string, 
/**
 * Of its cuts.
 */
cutDeleteRefusal: string | null, };

/**
 * What needs a name. New cuts go after `cut`.
 */
export type CutsceneNaming = "NewFile" | "StarterFile" | "PasteFile" | "RenameFile" | "NewCut" | "StarterCut" | "PasteCut" | "RenameCut";

/**
 * The lists have what the search of the view finds, and the counts all.
 */
export type CutsceneOverview = { problems: Array<string>, cameras: Array<CutsceneCameraInfo>, cameraCount: number, actors: Array<CutsceneActorInfo>, actorCount: number, placements: Array<CutscenePlacementInfo>, placementCount: number, docs: Array<DocId>, version: number, };

/**
 * What a view shows. It changes with every `view-changed` of the view and with its `docs`.
 */
export type CutscenePanel = { cutscene: ShownCutscene | null, cut: ShownCut | null, search: CutsceneSearch, propertySearch: CutsceneSearch, 
/**
 * How many cutscenes there are.
 */
count: number, 
/**
 * What a new cutscene is made beside: the selected one, or the first.
 */
beside: DocId | null, event: number | null, 
/**
 * The animation resource whose placement is selected.
 */
placement: number | null, copiedFile: CopiedCutscene | null, copiedCut: CopiedCut | null, docs: Array<DocId>, version: number, };

export type CutsceneParamRows = { 
/**
 * The param can be missing, or the Param Editor be off.
 */
isLoaded: boolean, rows: Array<ParamRowName>, };

export type CutscenePlacementInfo = { 
/**
 * The id of its animation, for `cutscene/view/select-placement`.
 */
animation: number, name: string, 
/**
 * At the playhead.
 */
position: [number, number, number], canMove: boolean, 
/**
 * Without an `offset.sib`, which `cutscene/placement/add-offsets` adds.
 */
isUnplaced: boolean, 
/**
 * There is nothing that moves it.
 */
atOrigin: boolean, };

export type CutsceneSearch = { text: string, 
/**
 * A term has to be the whole text.
 */
exact: boolean, };

/**
 * The cuts that a new one can start from.
 */
export type CutsceneStarters = { 
/**
 * Before that `cutscene/templates/read` has to read the cutscenes.
 */
isRead: boolean, 
/**
 * The simplest first. Their number is their place here.
 */
starters: Array<string>, };

/**
 * What the timeline of a view shows. It changes with every `view-changed` of the view, its `docs` and the settings of the
 * editor.
 */
export type CutsceneTimeline = { cut: number | null, frames: number, framerate: number, rows: Array<TimelineRow>, 
/**
 * The id of each row's timeline.
 */
timelines: Array<TimelineOfRow>, bars: Array<TimelineBar>, 
/**
 * What each bar is.
 */
events: Array<EventOfBar>, event: number | null, 
/**
 * The timeline of the selected event, which new events go under.
 */
timeline: TimelineOfRow | null, cameras: Array<CameraOfCut>, docs: Array<DocId>, version: number, };

export type DeleteCutsceneKey = { view: number, event: number, path: string, };

export type DeselectInCutscene = { view: number, 
/**
 * Only the camera key if one is selected.
 */
step: boolean, };

export type DragCutsceneEvent = { view: number, 
/**
 * The cut that the drag began in.
 */
cut: number, drag: TimelineDrag, };

export type DuplicateCutsceneEvent = { view: number, event: number, 
/**
 * With a resource of its own.
 */
withResource: boolean, };

export type EquipCutsceneActor = { view: number, actor: number, 
/**
 * 0 is what the player wears, and 2 nothing.
 */
value: number, };

export type EventOfBar = { id: number, 
/**
 * The ID that the game knows it by.
 */
number: number, name: string, 
/**
 * Whether it can be copied with its resource.
 */
canCopy: boolean, };

export type EventTemplateInfo = { kind: number, name: string, 
/**
 * Which event it is like.
 */
help: string, };

/**
 * The types that an event can be made of.
 */
export type EventTemplates = { 
/**
 * Before that `cutscene/templates/read` has to read the cutscenes.
 */
isRead: boolean, templates: Array<EventTemplateInfo>, };

export type MakeNamedCutscene = { view: number, naming: CutsceneNaming, cutscene: DocId, cut: number | null, name: string, 
/**
 * The place of a starter in `cutscene/starters`.
 */
starter: number | null, };

/**
 * The parts and regions of a map, to put something where one of them is.
 */
export type MapObjects = { places: Array<CutsceneMapPlace>, enemies: Array<CutsceneMapEnemy>, };

export type MoveCameraKey = { view: number, camera: number, frame: number, to: number, };

export type MoveCutTo = { view: number, cut: number, 
/**
 * Where the player will be when the cut begins.
 */
position: [number, number, number], facing: number, };

export type NameNewActor = { view: number, character: string, source: NewActorSource, };

export type NewActorName = { 
/**
 * None for a new part, which gets its name when it is made.
 */
name: string | null, 
/**
 * Why it can't be used.
 */
refusal: string | null, };

/**
 * Where a new actor is from.
 */
export type NewActorSource = { "kind": "part", name: string, } | { "kind": "dummy", map: string, npcParam: number, charaInit: number, } | { "kind": "character" };

export type OfCutscene = { view: number, cutscene: DocId, };

export type OfCutsceneActor = { view: number, 
/**
 * The id of its resource.
 */
actor: number, };

export type OfCutsceneCharacter = { character: string, };

export type OfCutsceneCut = { view: number, cutscene: DocId, cut: number, };

export type OfCutsceneEvent = { view: number, event: number, };

export type OfCutsceneMap = { map: string, };

export type OfCutsceneParam = { 
/**
 * `NpcParam` or `CharaInitParam`.
 */
param: string, };

export type OfCutsceneView = { view: number, };

export type OpenCutsceneViews = { views: Array<number>, active: number, };

export type ParamRowName = { id: number, name: string | null, };

export type PickCutsceneEvent = { view: number, pick: TimelinePicked, };

export type PlayerStand = { name: string, position: [number, number, number], 
/**
 * In degrees.
 */
facing: number, 
/**
 * The first frame of the player, which this is for.
 */
frame: number, };

/**
 * A clip that was recorded with the camera of the Map Editor.
 */
export type RecordedCameraClip = { 
/**
 * What `cutscene/camera/clips/apply` calls it.
 */
file: string, name: string, 
/**
 * The map it was recorded in, if it says so.
 */
map: string | null, 
/**
 * In seconds.
 */
duration: number, };

export type SearchInCutsceneView = { view: number, what: SearchedCutscenes, search: CutsceneSearch, };

export type SearchedCutscenes = "Cutscenes" | "Properties";

export type SelectCutsceneCut = { view: number, cut: number, };

export type SelectCutsceneEvent = { view: number, event: number | null, };

export type SelectCutsceneKey = { view: number, 
/**
 * Of a key of the camera whose event is selected.
 */
frame: number | null, };

export type SelectCutscenePlacement = { view: number, 
/**
 * The resource of the animation that is placed.
 */
animation: number | null, };

export type SetCameraCurve = { view: number, camera: number, frame: number, curve: CameraKeyCurve, };

export type SetCameraFormat = { view: number, camera: number, format: CameraClipFormat, };

export type SetCameraMode = { view: number, 
/**
 * The id of its resource, here and below.
 */
camera: number, mode: CameraKeysMode, };

export type ShownCut = { id: number, place: number, name: string, 
/**
 * It plays the frames 0 to one less.
 */
frames: number, framerate: number, 
/**
 * The one after it.
 */
next: number | null, first: number, };

export type ShownCutscene = { doc: DocId, 
/**
 * Its row in `cutscene/files`.
 */
id: number, name: string, 
/**
 * `cutscene/view/read` reads it, and what its cut needs.
 */
needsRead: boolean, isRead: boolean, isUnsaved: boolean, error: AppError | null, 
/**
 * The map behind it.
 */
map: string | null, impliedMap: string | null, };

export type SuggestCutsceneName = { naming: CutsceneNaming, cutscene: DocId, cut: number | null, };

/**
 * What the dialog begins with.
 */
export type SuggestedName = { 
/**
 * What the name is for.
 */
about: string, name: string, };

export type TimelineOfRow = { id: number, 
/**
 * Its number in the cut.
 */
place: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'cutscene/view/open': 'edit',
  'cutscene/view/close': 'edit',
  'cutscene/view/activate': 'edit',
  'cutscene/view/search': 'edit',
  'cutscene/view/select-cut': 'edit',
  'cutscene/view/select-event': 'edit',
  'cutscene/view/select-placement': 'edit',
  'cutscene/view/select-key': 'edit',
  'cutscene/view/deselect': 'edit',
  'cutscene/view/map': 'edit',
  'cutscene/view/read': 'task',
  'cutscene/templates/read': 'task',
  'cutscene/views': 'query',
  'cutscene/view': 'query',
  'cutscene/maps': 'query',
  'cutscene/files/status-version': 'query',
  'cutscene/files/menu': 'query',
  'cutscene/files/copy': 'edit',
  'cutscene/files/delete': 'task',
  'cutscene/cuts/copy': 'edit',
  'cutscene/cuts/delete': 'edit',
  'cutscene/name/suggest': 'query',
  'cutscene/name/check': 'query',
  'cutscene/starters': 'query',
  'cutscene/name/apply': 'task',
  'cutscene/timeline': 'query',
  'cutscene/timeline/pick': 'edit',
  'cutscene/timeline/drag': 'edit',
  'cutscene/templates': 'query',
  'cutscene/events/add': 'edit',
  'cutscene/events/duplicate': 'edit',
  'cutscene/events/delete': 'edit',
  'cutscene/length/preview': 'query',
  'cutscene/length/change': 'task',
  'cutscene/view/log': 'edit',
  'cutscene/overview': 'query',
  'cutscene/event/keys/add': 'edit',
  'cutscene/event/keys/delete': 'edit',
  'cutscene/camera': 'query',
  'cutscene/camera/mode': 'edit',
  'cutscene/camera/format': 'edit',
  'cutscene/camera/convert': 'edit',
  'cutscene/camera/keys/add': 'edit',
  'cutscene/camera/keys/delete': 'edit',
  'cutscene/camera/keys/move': 'edit',
  'cutscene/camera/keys/curve': 'edit',
  'cutscene/camera/clips': 'task',
  'cutscene/camera/clips/apply': 'task',
  'cutscene/placement': 'query',
  'cutscene/placement/move': 'edit',
  'cutscene/placement/add-offsets': 'edit',
  'cutscene/map/objects': 'task',
  'cutscene/actors': 'query',
  'cutscene/actors/remove': 'edit',
  'cutscene/actors/equip': 'edit',
  'cutscene/characters': 'query',
  'cutscene/param-rows': 'query',
  'cutscene/actors/name': 'query',
  'cutscene/character/read': 'task',
  'cutscene/actors/add': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'cutscene/view/open': { args: null; result: number }
    'cutscene/view/close': { args: OfCutsceneView; result: null }
    'cutscene/view/activate': { args: OfCutsceneView; result: null }
    'cutscene/view/search': { args: SearchInCutsceneView; result: null }
    'cutscene/view/select-cut': { args: SelectCutsceneCut; result: null }
    'cutscene/view/select-event': { args: SelectCutsceneEvent; result: null }
    'cutscene/view/select-placement': { args: SelectCutscenePlacement; result: null }
    'cutscene/view/select-key': { args: SelectCutsceneKey; result: null }
    'cutscene/view/deselect': { args: DeselectInCutscene; result: null }
    'cutscene/view/map': { args: ChooseCutsceneMap; result: null }
    'cutscene/views': { args: null; result: OpenCutsceneViews }
    'cutscene/view': { args: OfCutsceneView; result: CutscenePanel }
    'cutscene/maps': { args: null; result: Array<string> }
    'cutscene/files/status-version': { args: null; result: number }
    'cutscene/files/menu': { args: OfCutscene; result: CutsceneMenu }
    'cutscene/files/copy': { args: OfCutscene; result: null }
    'cutscene/cuts/copy': { args: OfCutsceneCut; result: null }
    'cutscene/cuts/delete': { args: OfCutsceneCut; result: Changes | null }
    'cutscene/name/suggest': { args: SuggestCutsceneName; result: SuggestedName }
    'cutscene/name/check': { args: CheckCutsceneName; result: CheckedCutsceneName }
    'cutscene/starters': { args: OfCutsceneView; result: CutsceneStarters }
    'cutscene/timeline': { args: OfCutsceneView; result: CutsceneTimeline }
    'cutscene/timeline/pick': { args: PickCutsceneEvent; result: null }
    'cutscene/timeline/drag': { args: DragCutsceneEvent; result: Changes | null }
    'cutscene/templates': { args: null; result: EventTemplates }
    'cutscene/events/add': { args: AddCutsceneEvent; result: Changes | null }
    'cutscene/events/duplicate': { args: DuplicateCutsceneEvent; result: Changes | null }
    'cutscene/events/delete': { args: OfCutsceneEvent; result: Changes | null }
    'cutscene/length/preview': { args: ChangeCutLength; result: CutLengthPreview }
    'cutscene/view/log': { args: OfCutsceneView; result: null }
    'cutscene/overview': { args: CutsceneAtFrame; result: CutsceneOverview }
    'cutscene/event/keys/add': { args: AddCutsceneKey; result: Changes | null }
    'cutscene/event/keys/delete': { args: DeleteCutsceneKey; result: Changes | null }
    'cutscene/camera': { args: OfCutsceneView; result: CutsceneCamera | null }
    'cutscene/camera/mode': { args: SetCameraMode; result: Changes | null }
    'cutscene/camera/format': { args: SetCameraFormat; result: Changes | null }
    'cutscene/camera/convert': { args: ConvertCamera; result: Changes | null }
    'cutscene/camera/keys/add': { args: CameraKeyAt; result: Changes | null }
    'cutscene/camera/keys/delete': { args: CameraKeyAt; result: Changes | null }
    'cutscene/camera/keys/move': { args: MoveCameraKey; result: Changes | null }
    'cutscene/camera/keys/curve': { args: SetCameraCurve; result: Changes | null }
    'cutscene/placement': { args: OfCutsceneView; result: CutPlacement }
    'cutscene/placement/move': { args: MoveCutTo; result: Changes | null }
    'cutscene/placement/add-offsets': { args: OfCutsceneView; result: Changes | null }
    'cutscene/actors': { args: OfCutsceneView; result: CutActors }
    'cutscene/actors/remove': { args: OfCutsceneActor; result: Changes | null }
    'cutscene/actors/equip': { args: EquipCutsceneActor; result: Changes | null }
    'cutscene/characters': { args: null; result: Array<CutsceneCharacter> }
    'cutscene/param-rows': { args: OfCutsceneParam; result: CutsceneParamRows }
    'cutscene/actors/name': { args: NameNewActor; result: NewActorName }
  }
  interface ProjectTasks {
    'cutscene/view/read': { args: OfCutsceneView; result: null }
    'cutscene/templates/read': { args: null; result: null }
    'cutscene/files/delete': { args: OfCutscene; result: Changes }
    'cutscene/name/apply': { args: MakeNamedCutscene; result: null }
    'cutscene/length/change': { args: ChangeCutLength; result: null }
    'cutscene/camera/clips': { args: null; result: Array<RecordedCameraClip> }
    'cutscene/camera/clips/apply': { args: ApplyCameraClip; result: string }
    'cutscene/map/objects': { args: OfCutsceneMap; result: MapObjects }
    'cutscene/character/read': { args: OfCutsceneCharacter; result: Array<string> }
    'cutscene/actors/add': { args: AddCutActor; result: string }
  }
}
