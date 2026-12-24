import type { MenuItem } from '$lib/kit'

/** What an editor has of its own in the menu of its viewport. The lists are asked whenever the menu is drawn. */
export interface EditorMenus {
  /** Before all others: what the editor does in the viewport, such as playing */
  first?: () => MenuItem[]
  /** Before Rendering: which kinds of objects are shown, and more of that sort */
  filters?: () => MenuItem[]
  /** In Settings, before those that are the same for all */
  settings?: () => MenuItem[]
}

/** `GizmosMode`, `GizmosSpace` and `GizmosOrigin` by their numbers. */
export const MODES = ['Translate', 'Rotate', 'Scale'] as const
export const SPACES = ['Local', 'World'] as const
export const ORIGINS = ['World', 'Bounding_Box'] as const

/** `ViewportRenderMode` and `ViewportTexturingMode` by their numbers. */
export const RENDER_MODES = ['Editor', 'Game'] as const
export const TEXTURE_MODES = ['Diffuse', 'Normal'] as const
