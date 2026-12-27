// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * For these objects, or without them those that the view has selected
 */
export type FrameModelObjects = { viewport: ViewportId, objects?: Array<number> | null, };

/**
 * The name of a bone or the number of a dummy, at its place
 */
export type ModelLabel = { object: number, isDummy: boolean, isSelected: boolean, text: string, 
/**
 * In the space of the viewport
 */
at: [number, number, number], };

/**
 * What a viewport of the Model Editor shows. Bones, dummies and their labels are settings.
 */
export type ModelViewportState = { meshes: boolean, collision: boolean, };

export type OfModelViewport = { viewport: ViewportId, };

export type OpenModelViewport = { 
/**
 * Of the Model Editor
 */
view: number, };

export type ShowInModelViewport = { viewport: ViewportId, shown: ModelViewportState, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/viewport/open': 'task',
  'model/viewport/close': 'task',
  'model/viewport/state': 'query',
  'model/viewport/show': 'query',
  'model/viewport/refresh': 'query',
  'model/viewport/frame': 'query',
  'model/viewport/pull': 'edit',
  'model/viewport/labels': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/viewport/state': { args: OfModelViewport; result: ModelViewportState }
    'model/viewport/show': { args: ShowInModelViewport; result: null }
    'model/viewport/refresh': { args: OfModelViewport; result: null }
    'model/viewport/frame': { args: FrameModelObjects; result: null }
    'model/viewport/pull': { args: OfModelViewport; result: Changes | null }
    'model/viewport/labels': { args: OpenModelViewport; result: Array<ModelLabel> }
  }
  interface ProjectTasks {
    'model/viewport/open': { args: OpenModelViewport; result: ViewportId }
    'model/viewport/close': { args: OfModelViewport; result: null }
  }
}
