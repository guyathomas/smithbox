/** The panels of one editor for one project, and where they are. dockview does the docking. */
import { createDockview, type AddPanelOptions, type DockviewApi, type SerializedDockview } from 'dockview-core'
import { mount, unmount, untrack } from 'svelte'
import type { HistoryId, ProjectApi } from '$lib/api'
import { finishEdits } from '$lib/kit'
import { panels, panelsOf, views as viewsOf, type Context, type Panel } from './define'
import { layoutOf, saveLayout, type EditorLayout } from './layout'
import PanelFrame from './PanelFrame.svelte'
import PanelTab from './PanelTab.svelte'
import { report } from './report'

export interface DockView {
  /** Its place in the saved layout: 0 for the first. The number of the view is new in each run. */
  slot: number
  view: number
  /** What it shows, for its tabs. */
  text: string
}

type Side = NonNullable<Panel['dock']>
const ACROSS: Record<Side, 'left' | 'right' | 'below'> = { left: 'left', center: 'right', right: 'right', bottom: 'below' }

/** `param/rows@1` is the panel in slot 1. A shared one has no slot. */
const keyOf = (id: string, slot: number) => (panels.get(id)?.shared ? id : `${id}@${slot}`)
const idOf = (key: string) => key.split('@')[0]!
const slotOf = (key: string) => (key.includes('@') ? Number(key.split('@')[1]) : undefined)

export class EditorDock {
  readonly editor: string
  readonly api: ProjectApi | undefined

  views = $state<DockView[]>([])
  /** The slot of the active view. */
  slot = $state(0)
  /** The panel that had the focus last. */
  panel = $state<string>()
  error = $state.raw<unknown>()
  ready = $state(false)
  /** The keys of the open panels. */
  open = $state.raw<ReadonlySet<string>>(new Set())

  #dock: DockviewApi | undefined
  #box: HTMLElement | undefined
  /** While panels are put in or taken out by the program. */
  #quiet = 0
  #known: string[] = []
  /** What a panel was with when it was closed, so that it comes back there. */
  #companions = new Map<string, string[]>()
  /** Views that are being opened from here: their event says nothing new. */
  #opening = 0
  #waiting: (() => void)[] = []
  #gone = false

  constructor(editor: string, api: ProjectApi | undefined) {
    this.editor = editor
    this.api = api
  }

  get view(): number {
    return this.views.find((view) => view.slot === this.slot)?.view ?? 0
  }

  get history(): HistoryId {
    return { editor: this.editor, view: this.view }
  }

  get context(): Context {
    return { api: this.api, editor: this.editor, view: this.view, history: this.history }
  }

  /** Puts the panels into `box`. */
  async start(box: HTMLElement) {
    this.#box = box
    this.error = undefined
    try {
      const saved = layoutOf(this.editor)
      const views = await this.#openViews(saved)
      if (this.#gone) return
      this.views = views
      this.slot = views[0]!.slot
      this.#build(box, saved)
      this.ready = true
      this.#waiting.splice(0).forEach((run) => run())
    } catch (error) {
      this.error = error
    }
  }

  async #openViews(saved: EditorLayout | undefined): Promise<DockView[]> {
    const how = viewsOf.get(this.editor)
    if (!how || !this.api) return [{ slot: 0, view: 0, text: '' }]
    const there = (await how.list?.(this.api)) ?? []
    const slots = saved?.slots?.length ? saved.slots : [0]
    // More are open than the layout has: the page was loaded again before it was saved
    for (let slot = 0; slots.length < there.length; slot++) if (!slots.includes(slot)) slots.push(slot)
    const views: DockView[] = []
    for (const [at, slot] of slots.entries()) {
      views.push({ slot, view: there[at] ?? (await how.open(this.api)), text: '' })
    }
    return views
  }

  #build(box: HTMLElement, saved: EditorLayout | undefined) {
    const dock = createDockview(box, {
      // HTML5 drag and drop doesn't reach the page on Windows
      dndStrategy: 'pointer',
      theme: { name: 'smithbox', className: 'dock', tabAnimation: 'default', dndPanelOverlay: 'group' },
      // A panel behind another tab keeps its state and its place in lists
      defaultRenderer: 'always',
      disableFloatingGroups: true,
      announcements: false,
      createComponent: ({ id }) => this.#content(id),
      createTabComponent: ({ id }) => this.#tab(id),
    })
    this.#dock = dock
    this.#quietly(() => {
      if (!this.#restore(saved)) this.#arrange()
    })
    this.#seen()
    dock.onDidLayoutChange(() => {
      this.#seen()
      if (!this.#quiet && !this.#gone) this.#save()
    })
    dock.onDidActivePanelChange(({ panel }) => {
      if (this.#quiet || !panel) return
      this.panel = idOf(panel.id)
      this.activate(slotOf(panel.id))
    })
  }

  /** False when there is none or it can't be used. */
  #restore(saved: EditorLayout | undefined): boolean {
    if (!saved?.grid) return false
    const dock = this.#dock!
    try {
      dock.fromJSON(saved.grid as SerializedDockview)
    } catch (error) {
      console.warn(`The layout of ${this.editor} can't be used`, error)
      dock.clear()
      return false
    }
    for (const panel of [...dock.panels]) {
      const slot = slotOf(panel.id)
      const shared = panels.get(idOf(panel.id))?.shared
      const fits = shared !== undefined ? shared : false
      const known = panels.has(idOf(panel.id)) && (slot === undefined) === fits
      if (!known || (slot !== undefined && !this.views.some((view) => view.slot === slot))) dock.removePanel(panel)
    }
    this.#known = saved.known ?? []
    // What came with a newer version
    for (const [id, panel] of panelsOf(this.editor)) {
      if (this.#known.includes(id) || panel.open === false) continue
      for (const view of panel.shared ? this.views.slice(0, 1) : this.views) this.#add(id, view.slot, true)
    }
    if (!dock.panels.length) return false
    this.panel = dock.activePanel && idOf(dock.activePanel.id)
    return true
  }

  /** The layout an editor begins with. */
  #arrange() {
    for (const view of this.views) this.#arrangeView(view.slot)
    const first = this.#dock!.panels.find((panel) => slotOf(panel.id) === this.slot) ?? this.#dock!.panels[0]
    first?.api.setActive()
    this.panel = first && idOf(first.id)
  }

  #arrangeView(slot: number) {
    const mine = panelsOf(this.editor).filter(([id, panel]) => panel.open !== false && !this.#has(keyOf(id, slot)))
    const on = (side: Side) => mine.filter(([, panel]) => (panel.dock ?? 'center') === side && !panel.behind)
    // From the middle to the outside, so that each takes its share from what is there
    for (const [id] of on('center')) this.#add(id, slot, true)
    for (const [id] of on('bottom')) this.#add(id, slot, true)
    for (const [id] of on('left').reverse()) this.#add(id, slot, true)
    for (const [id] of on('right')) this.#add(id, slot, true)
    for (const [id, panel] of mine) if (panel.behind) this.#add(id, slot, true)
  }

  #has = (key: string) => this.#dock?.getPanel(key) !== undefined

  #add(id: string, slot: number, inactive: boolean) {
    const dock = this.#dock!
    const panel = panels.get(id)
    const key = keyOf(id, slot)
    if (!panel || dock.getPanel(key)) return
    const options: AddPanelOptions = { id: key, component: 'panel', tabComponent: 'tab', inactive }

    const companion = [...(this.#companions.get(key) ?? []), panel.behind && keyOf(panel.behind, slot)].find(
      (other) => other && this.#has(other),
    )
    if (companion) {
      dock.addPanel({ ...options, floating: false, position: { referencePanel: companion } })
      return
    }

    const side = panel.dock ?? 'center'
    const own = dock.panels.filter((other) => slotOf(other.id) === slot || slotOf(other.id) === undefined)
    // The next one on its side, of those defined before it
    const order = panelsOf(this.editor)
      .filter(([, other]) => (other.dock ?? 'center') === side)
      .map(([other]) => keyOf(other, slot))
    const place = order.indexOf(key)
    const near = order.slice(0, place).reverse().find(this.#has)
    const after = order.slice(place + 1).find(this.#has)
    const across = side === 'bottom' ? 'right' : undefined
    const width = this.#box!.clientWidth / Math.max(1, this.views.length)
    const size =
      side === 'bottom'
        ? { initialHeight: this.#box!.clientHeight * (panel.size ?? 0.3) }
        : side === 'center' && panel.size === undefined
          ? {}
          : { initialWidth: width * (panel.size ?? 0.2) }

    if (near) {
      dock.addPanel({
        ...options,
        ...size,
        floating: false,
        position: { referencePanel: near, direction: across ?? 'right' },
      })
    } else if (after) {
      dock.addPanel({ ...options, ...size, floating: false, position: { referencePanel: after, direction: 'left' } })
    } else if (own.length && this.views.length === 1) {
      dock.addPanel({ ...options, ...size, floating: false, position: { direction: ACROSS[side] } })
    } else if (own.length) {
      // With several views it stays with its own
      const center = own.find((other) => (panels.get(idOf(other.id))?.dock ?? 'center') === 'center') ?? own[0]!
      dock.addPanel({
        ...options,
        ...size,
        floating: false,
        position: { referencePanel: center.id, direction: ACROSS[side] },
      })
    } else {
      dock.addPanel({ ...options, initialWidth: width, floating: false, position: { direction: 'right' } })
    }
  }

  #content(key: string) {
    const element = document.createElement('div')
    element.className = 'dock-content'
    let shown: ReturnType<typeof mount> | undefined
    return {
      element,
      init: () => {
        shown = untrack(() =>
          mount(PanelFrame, { target: element, props: { dock: this, id: idOf(key), slot: slotOf(key) } }),
        )
      },
      dispose: () => void (shown && unmount(shown)),
    }
  }

  #tab(key: string) {
    const element = document.createElement('div')
    element.className = 'dock-tab'
    let shown: ReturnType<typeof mount> | undefined
    return {
      element,
      init: () => {
        shown = untrack(() =>
          mount(PanelTab, { target: element, props: { dock: this, id: idOf(key), slot: slotOf(key) } }),
        )
      },
      dispose: () => void (shown && unmount(shown)),
    }
  }

  #seen() {
    const dock = this.#dock
    if (!dock || this.#gone) return
    this.open = new Set(dock.panels.map((panel) => panel.id))
    // One panel alone needs no tab
    const alone = panelsOf(this.editor).length === 1
    for (const group of dock.groups) {
      if (group.model.header.hidden !== alone) group.model.header.hidden = alone
      const others = group.panels.map((panel) => panel.id)
      for (const key of others) this.#companions.set(
        key,
        others.filter((other) => other !== key),
      )
    }
  }

  #save() {
    const known = new Set([...this.#known, ...panelsOf(this.editor).map(([id]) => id)])
    saveLayout(this.editor, {
      grid: this.#dock!.toJSON(),
      slots: this.views.map((view) => view.slot),
      known: [...known],
    })
  }

  #quietly(change: () => void) {
    this.#quiet++
    try {
      change()
    } finally {
      this.#quiet--
    }
  }

  isOpen(id: string, slot = this.slot): boolean {
    return this.open.has(keyOf(id, slot))
  }

  /** Opens a panel or brings it to the front, and gives it the focus. */
  show(id: string, slot = this.slot, focus = true) {
    if (!this.ready) {
      this.#waiting.push(() => this.show(id, slot, focus))
      return
    }
    this.#add(id, slot, false)
    const key = keyOf(id, slot)
    this.#dock!.getPanel(key)?.api.setActive()
    if (focus) this.focus(key)
  }

  focus(key = keyOf(this.panel ?? '', this.slot)) {
    const frame = this.#box?.querySelector<HTMLElement>(`[data-panel="${CSS.escape(key)}"]`)
    if (frame && !frame.contains(document.activeElement)) frame.focus({ preventScroll: true })
  }

  close(id: string, slot = this.slot) {
    const panel = this.#dock?.getPanel(keyOf(id, slot))
    if (!panel || panels.get(id)?.closable === false) return
    finishEdits()
    this.#dock!.removePanel(panel)
  }

  toggle(id: string, slot = this.slot) {
    if (this.isOpen(id, slot)) this.close(id, slot)
    else this.show(id, slot)
  }

  /** The layout the editor begins with, for the views that are open. */
  reset() {
    if (!this.#dock) return
    finishEdits()
    this.#companions.clear()
    this.#quietly(() => {
      this.#dock!.clear()
      this.#arrange()
    })
    this.#seen()
    this.#save()
  }

  activate(slot: number | undefined) {
    if (slot === undefined || slot === this.slot) return
    const view = this.views.find((view) => view.slot === slot)
    if (!view) return
    this.slot = slot
    if (this.api) void Promise.resolve(viewsOf.get(this.editor)?.onactive?.(this.api, view.view)).catch(report)
  }

  get canAddView(): boolean {
    return this.ready && this.api !== undefined && viewsOf.has(this.editor)
  }

  async addView() {
    if (!this.canAddView) return
    this.#opening++
    try {
      this.#viewOpened(await viewsOf.get(this.editor)!.open(this.api!))
    } finally {
      this.#opening--
    }
  }

  async closeView(slot = this.slot) {
    const view = this.views.find((view) => view.slot === slot)
    if (!view || this.views.length < 2) return
    finishEdits()
    await viewsOf.get(this.editor)!.close(this.api!, view.view)
    this.#viewClosed(view.view)
  }

  /** `view-changed` of this editor: a link may open a view too. */
  viewChanged(view: number, change: string) {
    if (!this.ready || !viewsOf.has(this.editor)) return
    if (change === 'Opened' && !this.#opening) this.#viewOpened(view)
    else if (change === 'Closed') this.#viewClosed(view)
  }

  #viewOpened(view: number) {
    if (this.#gone || this.views.some((one) => one.view === view)) return
    let slot = 0
    while (this.views.some((one) => one.slot === slot)) slot++
    this.views.push({ slot, view, text: '' })
    this.#quietly(() => this.#arrangeView(slot))
    this.#seen()
    this.activate(slot)
    const first = this.#dock!.panels.find((panel) => slotOf(panel.id) === slot)
    first?.api.setActive()
    this.#save()
  }

  #viewClosed(view: number) {
    const gone = this.views.find((one) => one.view === view)
    if (!gone || this.views.length < 2) return
    this.views = this.views.filter((one) => one !== gone)
    this.#quietly(() => {
      for (const panel of [...this.#dock!.panels]) if (slotOf(panel.id) === gone.slot) this.#dock!.removePanel(panel)
    })
    this.#seen()
    if (this.slot === gone.slot) this.activate(this.views.at(-1)!.slot)
    this.#save()
  }

  dispose() {
    this.#gone = true
    this.#dock?.dispose()
    this.#dock = undefined
  }
}
