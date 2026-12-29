import { SvelteSet } from 'svelte/reactivity'
import {
  ApiError,
  onEvent,
  platform,
  resource,
  useProject,
  type Event,
  type ProjectApi,
  type ProjectId,
} from '$lib/api'
import { t, type Outdated } from '$lib/kit'
import { Job, report, settingsOf, useView } from '$lib/shell'
import type { TextureContainerState, TextureEntry, TpfInfo } from '../../../bindings/ed-texture/bank'
import type { TextureViewState } from '../../../bindings/ed-texture/edit'
import type { TextureCategory } from '../../../bindings/ed-texture/lists'
import type { CellGrid, CellRect } from '../../../bindings/ed-texture/layouts'
import { MovieImages } from '../movie/pictures.svelte'
import { MovieLook } from '../movie/look.svelte'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))
/** For what isn't done, and why. */
export const refuse = (message: string) => report(new ApiError({ code: 'Refused', message, details: null }))

export const settingKeys = [
  'TextureViewer_File_List_Display_Low_Detail_Entries',
  'TextureViewer_File_List_Display_Character_Aliases',
  'TextureViewer_File_List_Display_Asset_Aliases',
  'TextureViewer_File_List_Display_Part_Aliases',
  'TextureViewer_File_List_Truncate_Aliases',
  'TextureViewerImport_Format',
  'TextureViewerImport_MipMode',
  'TextureViewerImport_MatchSize',
  'TextureViewerImport_CellSizeMode',
  'TextureViewerImport_GrowSheet',
  'TextureViewerLayout_ShowCells',
  'TextureViewerLayout_ShowNames',
  'TextureViewerLayout_Snap',
  'TextureViewerTwin_ScaleMode',
  'TextureViewerToolbar_ExportTextureLocation',
  'TextureViewerToolbar_ExportTexture_IncludeFolder',
  'TextureViewerToolbar_ExportTexture_DisplayConfirm',
  'TextureViewerToolbar_ExportTextureType',
] as const
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type TextureSettings = ReturnType<typeof useSettings>

export const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'texture' &&
  event.view === view &&
  event.change !== 'Closed'

export const isChanged = (event: Event, project: number, docs: readonly number[]) =>
  event.kind === 'doc-changed' && event.project === project && event.docs.some((doc) => docs.includes(doc))

/** Containers were written: the project has them now, and maybe new ones. */
export const isWritten = (event: Event, project: number) => event.kind === 'textures-saved' && event.project === project

/** For the containers. A search can be for how they compare with the game's. */
export const filesOutdated =
  (project: number, view: () => number) =>
  (event: Event): Outdated | undefined => {
    if (event.kind === 'settings-changed' || event.kind === 'locale-changed' || isWritten(event, project)) return 'list'
    // The mark of what isn't saved
    return isOf(event, project, view()) || (event.kind === 'files-changed' && event.project === project)
      ? 'rows'
      : undefined
  }

/** For the TPFs and textures of what a view shows. */
export const partsOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    // Which TPF is selected decides which textures there are
    if (isOf(event, project, view()) || isChanged(event, project, docs) || isWritten(event, project)) return 'list'
    return event.kind === 'files-changed' && event.project === project ? 'rows' : undefined
  }

/** How a view shows its texture. */
export class Look {
  zoom = $state(1)
  /** Undefined takes the mip level that fits the zoom. */
  level = $state<number>()
  slice = $state(0)
  /** Dragging on the sheet makes a cell. */
  drawing = $state(false)
  /** What of the texture to scroll to. The viewer takes it away. */
  reveal = $state.raw<CellRect>()
}

export const newGrid = (): CellGrid => ({
  x: 0,
  y: 0,
  columns: 4,
  rows: 1,
  width: 64,
  height: 64,
  spacing: 0,
  prefix: 'MENU_ItemIcon_',
  digits: 5,
  suffix: '.png',
  start: 0,
  skipOccupied: true,
})

/** What a project keeps while no panel shows it. */
export class Shared {
  readonly looks = new Map<number, Look>()
  readonly categories = new Map<number, TextureCategory>()
  /** Opens the container of a view. */
  readonly reading = new Map<number, Job<null>>()
  /** The containers that were compared with the game's, or are being. */
  readonly compared = new SvelteSet<string>()
  readonly importing = new Job<unknown>()
  readonly exporting = new Job<unknown>()
  readonly movies = new Map<number, MovieLook>()
  /** Opens the movie of a view. */
  readonly readingMovies = new Map<number, Job<null>>()
  readonly movieImages = new MovieImages()
  /** What the grid generator is set to. */
  grid = $state.raw(newGrid())
  /** How the last import or export went. */
  result = $state.raw<{ message: string; failed: string[]; folder?: string }>()

  lookOf(view: number): Look {
    const known = this.looks.get(view) ?? new Look()
    this.looks.set(view, known)
    return known
  }

  movieLookOf(view: number): MovieLook {
    const known = this.movies.get(view) ?? new MovieLook()
    this.movies.set(view, known)
    return known
  }

  readingMovieOf(view: number): Job<null> {
    const known = this.readingMovies.get(view) ?? new Job<null>()
    this.readingMovies.set(view, known)
    return known
  }

  readingOf(view: number): Job<null> {
    const known = this.reading.get(view) ?? new Job<null>()
    this.reading.set(view, known)
    return known
  }
}

const shared = new Map<ProjectId, Shared>()
let isWatched = false

export function sharedOf(project: ProjectId): Shared {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const id of [...shared.keys()]) if (!open.some((project) => project.id === id)) shared.delete(id)
    })
    onEvent('doc-changed', ({ project }) => {
      for (const look of shared.get(project)?.movies.values() ?? []) look.outdated()
    })
    onEvent('textures-saved', ({ project, files }) => {
      for (const file of files) shared.get(project)?.compared.delete(file)
    })
  }
  const known = shared.get(project) ?? new Shared()
  shared.set(project, known)
  return known
}

export interface TexturePanel {
  view: TextureViewState
  /** Null when it isn't open yet. */
  container: TextureContainerState | null
  tpf: TpfInfo | null
  /** Of the TPF. */
  textures: TextureEntry[]
  texture: TextureEntry | null
}

async function panelOf(api: ProjectApi, number: number): Promise<TexturePanel> {
  const view = await api.call('texture/view/state', { view: number })
  const container = view.doc === null ? null : await api.call('texture/container/state', { path: view.container! })
  const tpf = container?.tpfs.find((tpf) => tpf.id === view.tpf) ?? null
  // It can be gone by now, and then there is an event on its way
  const answer =
    tpf && !tpf.unreadable ? await api.call('texture/tpf/textures', { tpf: tpf.id }).catch(() => null) : null
  const textures = answer?.textures ?? []
  return { view, container, tpf, textures, texture: textures.find((texture) => texture.id === view.texture) ?? null }
}

/** Why the textures of the selected TPF can't be changed. False when they can. */
export function noTextureEdit(panel: TexturePanel | undefined): string | false {
  if (!panel?.tpf) return t('TEXVIEW_TexImport_No_TPF')
  if (panel.tpf.unreadable) return t('TEXVIEW_Tpf_Unreadable_TT')
  return panel.tpf.editable ? false : t('TEXVIEW_TexImport_Read_Only_Platform', panel.tpf.platform ?? '')
}

/** Why the container can't get or lose TPFs. False when it can. */
export function noTpfEdit(panel: TexturePanel | undefined): string | false {
  const container = panel?.container
  if (!container) return t('TEXVIEW_Tpfs_No_Container')
  if (container.kind === 'Loose') return t('TEXVIEW_Tpfs_Loose')
  const console = container.tpfs.find((tpf) => !tpf.editable && !tpf.unreadable)
  return console ? t('TEXVIEW_TexImport_Read_Only_Platform', console.platform ?? '') : false
}

/** What each panel and tool needs. Call it while the component is made. */
export function useTextures() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => panelOf(api, view.view), {
    outdated: (event, value) =>
      isOf(event, api.id, view.view) ||
      isWritten(event, api.id) ||
      (event.kind === 'doc-changed' &&
        event.project === api.id &&
        (value?.container ? event.docs.includes(value.container.doc) : true)),
  })
  return {
    api,
    view,
    answer,
    shared: sharedOf(api.id),
    get panel(): TexturePanel | undefined {
      return answer.value
    },
    filesOutdated: filesOutdated(api.id, () => view.view),
    partsOutdated: partsOutdated(api.id, () => view.view),
  }
}
export type Textures = ReturnType<typeof useTextures>
