// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Action = { "kind": "Display", display: Display, } | { "kind": "Pick", hit: Hit | null, } | { "kind": "ClearFace" } | { "kind": "ClearModel" } | { "kind": "ClearNode" } | { "kind": "Select", entry: number, frame: boolean, } | { "kind": "Choose", entry: number, } | { "kind": "Inspect", face: Face, frame: boolean, } | { "kind": "Stroke", faces: Array<Face>, last: Hit | null, } | { "kind": "Paint", faces: Array<Face>, op: PaintOp, value: number, } | { "kind": "Edge", index: number, blocked: boolean | null, value: number | null, } | { "kind": "Model", edit: ModelAction, } | { "kind": "Nvm", edit: NvmAction, } | { "kind": "Ngp", edit: NgpAction, } | { "kind": "LegacyModel", edit: LegacyModel, } | { "kind": "Generate", edit: GenerationEdit, } | { "kind": "Gate", edit: GateAction, } | { "kind": "Brush", stroke: BrushStroke, } | { "kind": "CommitBrush" } | { "kind": "DiscardBrush" } | { "kind": "Topology", edit: Topology, } | { "kind": "CancelLink" } | { "kind": "RemoveLink", index: number, } | { "kind": "FindStitch", search: Search, } | { "kind": "ApplyStitch", apply: Apply, } | { "kind": "Check" } | { "kind": "GoTo", issue: number, } | { "kind": "Redraw" };

export type Apply = { search: Search, removeBroken: boolean, addNew: boolean, updateGates: boolean, join: number, };

export type BrushMode = "Raise" | "Lower" | "Drag" | "Smooth";

export type BrushOptions = { mode: BrushMode, step: number, radius: number, interval: number, strength: number, neighbours: boolean, otherSet: boolean, linkDistance: number, opacity: number, snap: number, };

export type BrushStroke = { samples: Array<Hit>, offsets: Array<[number, number, number]>, };

export type ColourBy = "Flags" | "Type" | "Level" | "Attributes";

export type Connection = { id: number, entry: number | null, face: number, map: string | null, };

export type Destination = { "kind": "Add", id: number, } | { "kind": "Slot", n: number, } | { "kind": "Replace", n: number, };

export type Display = { shown: boolean, mode: Mode, oSet: boolean, opacity: number, layers: Array<string>, only: number | null, paintOp: PaintOp, paintValue: number, colourBy: ColourBy, link: LinkOptions, brush: BrushOptions, };

export type Edge = { index: number, user: boolean, blocked: boolean, flags: number, cost: number, data: number | null, from: number, to: number, target: number | null, opposite: number, connection: Connection | null, };

export type Face = { entry: number, face: number, };

export type FaceCorner = { vertex: number | null, position: [number, number, number], };

export type Game = "Havok" | "Nvm" | "Ngp" | "Unsupported";

export type GateAction = { "kind": "Choose", selection: GateSelection, } | { "kind": "Rebuild", all: boolean, join: number, } | { "kind": "Recompute" } | { "kind": "Add", target: number, } | { "kind": "Remove", gate: number, } | { "kind": "Move", position: [number, number, number], } | { "kind": "Cost", a: number, b: number, metres: number | null, };

export type GateRow = { position: [number, number, number], status: string, target: number, partner: number, costs: Array<number | null>, };

export type GateSelection = { entry: number, gate: number | null, };

export type Gates = { selection: GateSelection | null, unpaired: number, broken: number, neighbours: Array<number>, rows: Array<GateRow>, };

export type GenerateOptions = { n: Parameters, o: Parameters, showBlockers: boolean, bakeRuntimeCuts: boolean, nameAfterCollision: boolean, high: boolean, seedFromCurrent: boolean, keepModels: boolean, keepFaceData: boolean, deriveFaceData: boolean, skipRuntimeCuts: boolean, stitchNeighbours: boolean, regenLinksN: boolean, regenLinksO: boolean, keepLinks: boolean, relatedTiles: boolean, snapBorders: boolean, currentFaceHeight: number, ladders: boolean, seedNew: boolean, markSteep: boolean, steepSlope: number, };

export type GenerationEdit = { "kind": "Configure", options: GenerateOptions, } | { "kind": "Tag", id: number, blocker: boolean, } | { "kind": "Clear" } | { "kind": "SelectUnder", n: number, } | { "kind": "Model", target: Destination, selection: Array<number>, } | { "kind": "Regenerate", selection: Array<number>, } | { "kind": "Legacy", replace: number | null, selection: Array<number>, tolerance: number | null, };

export type GraphEdge = { index: number, other: number, room: number, name: string | null, map: number, cost: number | null, distance: number | null, };

export type GraphNode = { index: number, position: [number, number, number], unknowns: [number, number], edges: Array<GraphEdge>, gates: Array<[number, number]>, };

export type Hit = { face: Face, point: [number, number, number], };

export type Hover = { entry: number, face: number | null, vertex: number | null, position: [number, number, number], vertices: number, meshes: number, };

export type Inspector = { pick: Hit, data: number | null, corners: Array<[number, number, number]>, edges: Array<Edge>, cluster: number | null, obstacles: number | null, neighbours: Array<number>, indices: Array<number>, entities: Array<number>, slope: number | null, };

export type Issue = { error: boolean, inherited: boolean, code: string, file: string, args: Array<string>, map: string | null, entry: number | null, face: number | null, gate: number | null, };

export type Item = { object: number | null, entry: number, file: string | null, label: string, model: number | null, legacyModel: string | null, entities: number, nameId: number | null, binderId: number | null, oSet: boolean, quarter: number | null, vertices: number, faces: number, gates: number, };

export type LadderInfo = { name: string, model: string, height: number, ladder: boolean, };

export type LayerOption = { key: string, colour: [number, number, number], };

export type LegacyModel = { "kind": "Duplicate", entry: number, offset: [number, number, number], tolerance: number, } | { "kind": "Remove", entry: number, };

export type Legend = { value: number, faces: number, colour: [number, number, number], };

export type LinkOptions = { both: boolean, data: number, clearance: number, };

export type Load = { view: number, map: number, };

export type MapItem = { id: number, name: string, active: boolean, available: boolean, pending: boolean, files: boolean, view: number, };

export type Maps = { game: Game, maps: Array<MapItem>, overlay: boolean, selected: number | null, version: number | null, stale: boolean, loading: boolean, };

export type Mode = "Off" | "Pick" | "Entity" | "NgpGate" | "Node" | "Connect" | "Paint" | "Links" | "Gates" | "Brush" | "FaceAdd" | "FaceRemove";

export type Model = { id: number, n: number, o: number | null, quarters: Array<number>, placeholder: boolean, slot: boolean, removable: boolean, };

export type ModelAction = { "kind": "Remove", n: number, } | { "kind": "Duplicate", n: number, target: Destination, offset: [number, number, number], };

export type NgpAction = { "kind": "Gate", gate: number | null, frame: boolean, } | { "kind": "Rebuild", picked: boolean, } | { "kind": "Steep", picked: boolean, slope: number, } | { "kind": "Under", selection: Array<number>, margin: number, } | { "kind": "Ladders", selection: Array<number>, } | { "kind": "Drop", run: number, highest: number, };

export type NgpGate = { id: number, a: number, b: number, edges: number, links: number, };

export type NgpInfo = { gates: Array<NgpGate>, selected: number | null, links: Array<[number, number]>, selection: Array<number>, bounds: number, ladders: Array<LadderInfo>, ledge: [number, number, number, number] | null, };

export type NvmAction = { "kind": "ChooseEntity", entity: number | null, } | { "kind": "AddEntity", id: number, } | { "kind": "SetEntity", id: number, } | { "kind": "Membership", remove: boolean, } | { "kind": "DeleteEntity" } | { "kind": "Node", node: number, frame: boolean, } | { "kind": "AddNode" } | { "kind": "DeleteNode" } | { "kind": "MoveNode", position: [number, number, number], } | { "kind": "Connect", node: number, } | { "kind": "Highlight", edge: number | null, } | { "kind": "Cost", edge: number, cost: number, } | { "kind": "DeleteEdge", edge: number, } | { "kind": "Refresh" } | { "kind": "LinkRoom" } | { "kind": "MarkGates", room: number, tolerance: number, };

export type NvmInfo = { entities: Array<[number, number]>, entity: number | null, remove: boolean, node: GraphNode | null, edge: number | null, room: RoomBox | null, graph: boolean, };

export type Page = { version: number, map: number, name: string, game: Game, summary: Summary, items: Array<Item>, hasOSet: boolean, roster: Roster | null, layers: Array<LayerOption>, faceBits: Array<[number, string]>, edgeBits: Array<[number, string]>, ngpTypes: Array<string>, display: Display, generation: GenerateOptions, defaults: GenerateOptions, legend: Array<Legend>, unplacedLinks: number, selected: number | null, inspector: Inspector | null, linkStart: Hit | null, setups: Array<Setup>, stitch: Stitch | null, gates: Gates | null, nvm: NvmInfo | null, ngp: NgpInfo | null, pending: Array<Pending>, triangle: Triangle | null, report: Report | null, message: string | null, error: string | null, };

export type PaintOp = "Set" | "AddBits" | "RemoveBits" | "Level" | "Type" | "AddAttributes" | "RemoveAttributes";

export type Parameters = { cellSize: number, cellHeight: number, maxSlope: number, agentHeight: number, agentRadius: number, maxClimb: number, minRegionArea: number, mergeRegionArea: number, maxEdgeLength: number, maxEdgeError: number, maxVerticesPerFace: number, faceSize: number, triangleEdge: number, contourError: number, contourMinEdge: number, simplifyError: number, spill: number, jumpHeight: number, fallHeight: number, linkReach: number, snapToCollision: boolean, triangular: boolean, simplify: boolean, trianglesOnly: boolean, links: boolean, };

export type Pending = { name: string, moved: number, };

export type Report = { errors: number, warnings: number, inherited: number, stale: boolean, baselineError: string | null, issues: Array<Issue>, };

export type Request = { view: number, version: number, action: Action, };

export type RoomBox = { index: number, min: [number, number, number], max: [number, number, number], connections: Array<string>, };

export type Roster = { game: string, canAddError: string | null, models: Array<Model>, hasNvc: boolean, meshLinks: boolean, costs: boolean, maxGates: number, };

export type Scope = "All" | "Picked" | "Model";

export type Search = { scope: Scope, neighbours: boolean, createNvcs: boolean, openOnly: boolean, separation: number, step: number, overlap: number, };

export type Setup = { both: boolean, distance: number, drop: number, world: boolean, };

export type Show = { view: number, shown: boolean, };

export type SourcePart = { id: number, map: string, name: string, model: string, asset: boolean, blocker: boolean, flag: number, sets: number, };

export type Sources = { selection: Array<number>, selected: Array<SourcePart>, blockers: Array<SourcePart>, preferred: number | null, small: boolean, };

export type Stitch = { search: Search, checked: number, broken: number, added: number, inMap: number, reverse: number, cross: number, neighbours: Array<string>, created: Array<string>, list: Array<string>, more: boolean, };

export type Summary = { entries: number, models: number, files: number, placeholders: number, quartered: number, nFaces: number, oFaces: number, connectors: number, inMap: number, connections: number, crossMap: number, uid: number | null, nameBase: string, gates: number, nodes: number, edges: number, unbound: number, entities: number, mcpRooms: number | null, hereRooms: number, hereEdges: number | null, ngpVersion: number, ngpIndex: number, vertices: number, };

export type Topology = { "kind": "Place", entry: number, corner: FaceCorner, } | { "kind": "Back" } | { "kind": "Clear" } | { "kind": "Remove", face: Face, };

export type Triangle = { entry: number, corners: Array<FaceCorner>, };

export type View = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/navigation/maps': 'query',
  'map/navigation/page': 'query',
  'map/navigation/sources': 'query',
  'map/navigation/hover': 'query',
  'map/navigation/load': 'task',
  'map/navigation/show': 'task',
  'map/navigation/action': 'task',
  'map/navigation/leave': 'edit',
  'map/navigation/hide': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/navigation/maps': { args: View; result: Maps }
    'map/navigation/page': { args: View; result: Page | null }
    'map/navigation/sources': { args: View; result: Sources | null }
    'map/navigation/hover': { args: View; result: Hover | null }
    'map/navigation/leave': { args: View; result: null }
    'map/navigation/hide': { args: View; result: null }
  }
  interface ProjectTasks {
    'map/navigation/load': { args: Load; result: null }
    'map/navigation/show': { args: Show; result: null }
    'map/navigation/action': { args: Request; result: null }
  }
}
