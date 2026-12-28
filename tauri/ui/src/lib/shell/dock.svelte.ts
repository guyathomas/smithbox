/** The panels of one editor for one project, and where they are. dockview does the docking. */
import {
  createDockview,
  type AddPanelOptions,
  type DockviewApi,
  type DockviewGroupPanel,
  type SerializedDockview,
} from 'dockview-core'
import { mount, unmount, untrack } from 'svelte'
import type { HistoryId, ProjectApi } from '$lib/api'
import { finishEdits, look } from '$lib/kit'
import { histories, panels, panelsOf, views as viewsOf, type Context, type Panel } from './define'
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
const ACROSS: Record<Side, 'left' | 'right' | 'below'> = {
  left: 'left',
  center: 'right',
  right: 'right',
  bottom: 'below',
}

/** `param/rows@1` is the panel in slot 1. A shared one has no slot. */
const keyOf = (id: string, slot: number) => (panels.get(id)?.shared ? id : `${id}@${slot}`)
const idOf = (key: string) => key.split('@')[0]!
const slotOf = (key: string) => (key.includes('@') ? Number(key.split('@')[1]) : undefined)

export class EditorDock {
  readonly editor: string
  /** The name that its panels, views and layout have: that of the editor, or another one for some games. */
  readonly pages: string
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

  constructor(editor: string, api: ProjectApi | undefined, pages = editor) {
    this.editor = editor
    this.pages = pages
    this.api = api
  }

  get view(): number {
    return this.views.find((view) => view.slot === this.slot)?.view ?? 0
  }

  get history(): HistoryId {
    return this.historyOf(this.view)
  }

  historyOf(view: number): HistoryId {
    const other = histories.get(this.editor)
    return other ?? { editor: this.editor, view: viewsOf.get(this.pages)?.sharedHistory ? 0 : view }
  }

  get context(): Context {
    return { api: this.api, editor: this.editor, view: this.view, history: this.history }
  }

  /** Puts the panels into `box`. */
  async start(box: HTMLElement) {
    this.#box = box
    this.error = undefined
    // What a first try has left
    this.#dock?.dispose()
    this.#dock = undefined
    box.replaceChildren()
    try {
      const saved = layoutOf(this.pages)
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
    const how = viewsOf.get(this.pages)
    if (!how || !this.api) return [{ slot: 0, view: 0, text: '' }]
    const there = (await how.list?.(this.api)) ?? []
    const slots = saved?.slots?.length ? saved.slots : [0]
    // More are open than the layout has: the page was loaded again before it was saved
    for (let slot = 0; slots.length < there.length; slot++) if (!slots.includes(slot)) slots.push(slot)
    const views: DockView[] = []
    for (const [at, slot] of slots.entries()) {
      const open = at > 0 && how.restore ? how.restore : how.open
      views.push({ slot, view: there[at] ?? (await open(this.api)), text: '' })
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
    // It would learn its size later, and the sizes of the panels would be lost
    dock.layout(box.clientWidth, box.clientHeight)
    this.#quietly(() => {
      if (!this.#restore(saved)) this.#arrange()
    })
    this.#seen()
    dock.onDidLayoutChange(() => {
      this.#seen()
      if (!this.#quiet && !this.#gone) this.#save()
    })
    // The movement preference leaves splitters and opening, closing and selecting tabs alone.
    const guard = ({ nativeEvent }: { nativeEvent: Event }) => {
      if (!look.Interface_Allow_Window_Movement) nativeEvent.preventDefault()
    }
    dock.onWillDragGroup(guard)
    dock.onWillDragPanel(guard)
    dock.onWillShowOverlay((event) => {
      if (!look.Interface_Allow_Window_Movement) event.preventDefault()
    })
    dock.onWillDrop((event) => {
      if (!look.Interface_Allow_Window_Movement) return event.preventDefault()
      const before = this.#widths()
      // A group that is moved gets its width from its new place
      const moved = event.getData()
      const group = dock.groups.find((group) => group.id === moved?.groupId)
      if (group && (moved?.panelId === null || group.panels.length === 1)) before.delete(group)
      queueMicrotask(() => !this.#gone && this.#size(before))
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
    const fresh = panelsOf(this.pages).filter(([id, panel]) => !this.#known.includes(id) && panel.open !== false)
    for (const [id, panel] of fresh) {
      for (const view of panel.shared ? this.views.slice(0, 1) : this.views) {
        this.#place(() => this.#add(id, view.slot, true))
      }
    }
    if (!dock.panels.length) return false
    this.panel = dock.activePanel && idOf(dock.activePanel.id)
    return true
  }

  /** The layout an editor begins with. */
  #arrange() {
    this.#place(() => {
      for (const view of this.views) this.#arrangeView(view.slot)
    })
    const first = this.#dock!.panels.find((panel) => slotOf(panel.id) === this.slot) ?? this.#dock!.panels[0]
    first?.api.setActive()
    this.panel = first && idOf(first.id)
  }

  #arrangeView(slot: number) {
    const mine = panelsOf(this.pages).filter(([id, panel]) => panel.open !== false && !this.#has(keyOf(id, slot)))
    const on = (side: Side) =>
      mine.filter(([, panel]) => (panel.dock ?? 'center') === side && !panel.behind && !panel.below)
    // From the middle to the outside, so that each takes its share from what is there
    for (const [id] of on('center')) this.#add(id, slot, true)
    for (const [id] of on('bottom')) this.#add(id, slot, true)
    for (const [id] of on('left').reverse()) this.#add(id, slot, true)
    for (const [id] of on('right')) this.#add(id, slot, true)
    for (const [id, panel] of mine) if (panel.below) this.#add(id, slot, true)
    for (const [id, panel] of mine) if (panel.behind) this.#add(id, slot, true)
  }

  /**
   * Puts panels in or takes them out, and then sets the sizes: dockview makes all of them the same, or forgets the size of
   * a new one. `wholeView`: those of the other views share what it takes or leaves.
   */
  #place(change: () => void, wholeView = false) {
    const before = this.#widths()
    change()
    const groups = this.#dock!.groups
    if (groups.length !== before.size || groups.some((group) => !before.has(group))) this.#size(before, wholeView)
  }

  #widths = () => new Map(this.#dock!.groups.map((group) => [group, group.api.width]))

  #size(before: ReadonlyMap<DockviewGroupPanel, number>, wholeView = false) {
    const dock = this.#dock!

    const first = (group: DockviewGroupPanel) => panels.get(idOf(group.panels[0]?.id ?? ''))
    const side = (group: DockviewGroupPanel) => first(group)?.dock ?? 'center'
    const shared = (group: DockviewGroupPanel) => first(group)?.shared === true
    const lefts = new Map(dock.groups.map((group) => [group, group.element.getBoundingClientRect().left]))
    /** Groups above each other count once. */
    const total = (groups: DockviewGroupPanel[], width: (group: DockviewGroupPanel) => number) => {
      const columns = new Map<number, number>()
      for (const group of groups) {
        const left = lefts.get(group)!
        columns.set(left, Math.min(columns.get(left) ?? Infinity, width(group)))
      }
      return [...columns.values()].reduce((sum, one) => sum + one, 0)
    }

    const box = this.#box!
    const columns = dock.groups.filter((group) => side(group) !== 'bottom')
    const old = columns.filter((group) => before.has(group))
    const isUnder = (group: DockviewGroupPanel) => {
      const below = first(group)?.below
      return (
        below !== undefined &&
        dock.groups.some(
          (other) => lefts.get(other) === lefts.get(group) && other.panels.some(({ id }) => idOf(id) === below),
        )
      )
    }
    // One above or below an older one has its width
    const taken = new Set(old.map((group) => lefts.get(group)))
    const added = columns.filter((group) => !before.has(group) && !taken.has(lefts.get(group)) && !isUnder(group))
    if (!columns.length || !box.clientWidth) return
    const wanted = new Map(old.map((group) => [group, before.get(group)!]))
    const share = (group: DockviewGroupPanel) => first(group)?.size ?? (side(group) === 'center' ? undefined : 0.2)

    for (const group of added) if (shared(group)) wanted.set(group, box.clientWidth * (share(group) ?? 0.2))
    const common = total(
      columns.filter((group) => shared(group) && wanted.has(group)),
      (group) => wanted.get(group)!,
    )
    const each = (box.clientWidth - common) / this.views.length
    for (const { slot } of this.views) {
      const mine = added.filter((group) => !shared(group) && slotOf(group.panels[0]!.id) === slot)
      const sized = mine.filter((group) => share(group) !== undefined)
      for (const group of sized) wanted.set(group, each * share(group)!)
      const open = mine.filter((group) => share(group) === undefined)
      // Beside older ones of the same view it takes a part, alone it takes the rest
      const beside = old.some((group) => slotOf(group.panels[0]!.id) === slot)
      const rest = beside
        ? each * 0.3 * open.length
        : Math.max(each * 0.2, each - total(sized, (one) => wanted.get(one)!))
      for (const group of open) wanted.set(group, rest / open.length)
    }

    // The older ones make room: all of them for a view, else what is in the middle if it can
    const width = (group: DockviewGroupPanel) => wanted.get(group)!
    const room = box.clientWidth - total(added, width)
    const middle = old.filter((group) => side(group) === 'center' && !shared(group))
    const fixed = total(old, width) - total(middle, width)
    const makesRoom = room - fixed >= 200 * middle.length && middle.length > 0 && !wholeView
    const shrinks = makesRoom ? middle : wholeView ? old.filter((group) => !shared(group)) : old
    const kept = total(old, width) - total(shrinks, width)
    const factor = (room - kept) / total(shrinks, width)
    for (const group of shrinks) wanted.set(group, width(group) * factor)

    // Each takes from those after it
    for (const [group, width] of [...wanted].sort(([a], [b]) => lefts.get(a)! - lefts.get(b)!)) {
      group.api.setSize({ width })
    }
    for (const group of dock.groups) {
      if (side(group) === 'bottom' && !before.has(group)) {
        group.api.setSize({ height: box.clientHeight * (first(group)?.size ?? 0.3) })
      }
    }
    // From the lowest: each takes from those above it
    for (const group of dock.groups.toReversed()) {
      if (isUnder(group) && !before.has(group)) {
        group.api.setSize({ height: box.clientHeight * (first(group)?.size ?? 0.5) })
      }
    }
    // Not reported by dockview
    if (!this.#quiet) this.#save()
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

    const above = panel.below && keyOf(panel.below, slot)
    if (above && this.#has(above)) {
      dock.addPanel({ ...options, floating: false, position: { referencePanel: above, direction: 'below' } })
      return
    }

    const side = panel.dock ?? 'center'
    const several = this.views.length > 1
    const own = dock.panels.filter(({ id }) => slotOf(id) === slot || (!several && slotOf(id) === undefined))
    // The next one on its side, of those defined before it
    const order = panelsOf(this.pages)
      .filter(([other, { dock = 'center', below }]) => dock === side && (other === id || !below))
      .map(([other]) => keyOf(other, slot))
    const place = order.indexOf(key)
    const near = order.slice(0, place).reverse().find(this.#has)
    const after = order.slice(place + 1).find(this.#has)
    const across = side === 'bottom' ? 'right' : undefined
    if (near) {
      dock.addPanel({
        ...options,
        floating: false,
        position: { referencePanel: near, direction: across ?? 'right' },
      })
    } else if (after) {
      dock.addPanel({ ...options, floating: false, position: { referencePanel: after, direction: 'left' } })
    } else if (panel.shared || (own.length && !several)) {
      dock.addPanel({ ...options, floating: false, position: { direction: ACROSS[side] } })
    } else if (own.length) {
      // With several views it stays with its own
      const center = own.find((other) => (panels.get(idOf(other.id))?.dock ?? 'center') === 'center') ?? own[0]!
      dock.addPanel({
        ...options,
        floating: false,
        position: { referencePanel: center.id, direction: ACROSS[side] },
      })
    } else {
      // Another view goes before what all of them share at the right
      const shared = dock.panels.find(
        (other) => slotOf(other.id) === undefined && panels.get(idOf(other.id))?.dock === 'right',
      )
      dock.addPanel({
        ...options,
        floating: false,
        position: shared ? { referencePanel: shared.id, direction: 'left' } : { direction: 'right' },
      })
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
    const alone = panelsOf(this.pages).length === 1
    for (const group of dock.groups) {
      if (group.model.header.hidden !== alone) group.model.header.hidden = alone
      const others = group.panels.map((panel) => panel.id)
      for (const key of others)
        this.#companions.set(
          key,
          others.filter((other) => other !== key),
        )
    }
  }

  #save() {
    const known = new Set([...this.#known, ...panelsOf(this.pages).map(([id]) => id)])
    saveLayout(this.pages, {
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
    this.#place(() => this.#add(id, slot, false))
    const key = keyOf(id, slot)
    this.#dock!.getPanel(key)?.api.setActive()
    if (focus) this.focus(key)
  }

  focus(key = keyOf(this.panel ?? '', this.slot)) {
    const frame = this.#box?.querySelector<HTMLElement>(`[data-panel="${CSS.escape(key)}"]`)
    if (frame && !frame.contains(document.activeElement)) frame.focus({ preventScroll: true })
  }

  /** The focus came into a panel. dockview only sees a press of the mouse. */
  entered(key: string) {
    const panel = this.#dock?.getPanel(key)
    if (panel && this.#dock?.activePanel !== panel) panel.api.setActive()
  }

  close(id: string, slot = this.slot) {
    const panel = this.#dock?.getPanel(keyOf(id, slot))
    if (!panel || panels.get(id)?.closable === false) return
    finishEdits()
    this.#place(() => this.#dock!.removePanel(panel))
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
    if (this.api) void Promise.resolve(viewsOf.get(this.pages)?.onactive?.(this.api, view.view)).catch(report)
  }

  get canAddView(): boolean {
    return this.ready && this.api !== undefined && viewsOf.has(this.pages)
  }

  async addView() {
    if (!this.canAddView) return
    this.#opening++
    try {
      this.#viewOpened(await viewsOf.get(this.pages)!.open(this.api!))
    } finally {
      this.#opening--
    }
  }

  async closeView(slot = this.slot) {
    const view = this.views.find((view) => view.slot === slot)
    if (!view || this.views.length < 2) return
    finishEdits()
    await viewsOf.get(this.pages)!.close(this.api!, view.view)
    this.#viewClosed(view.view)
  }

  /** `view-changed` of this editor: a link may open a view too. */
  viewChanged(view: number, change: string) {
    if (!this.ready || !viewsOf.has(this.pages)) return
    if (change === 'Opened' && !this.#opening) this.#viewOpened(view)
    else if (change === 'Closed') this.#viewClosed(view)
  }

  #viewOpened(view: number) {
    if (this.#gone || this.views.some((one) => one.view === view)) return
    let slot = 0
    while (this.views.some((one) => one.slot === slot)) slot++
    this.views.push({ slot, view, text: '' })
    this.#quietly(() => {
      this.#place(() => this.#arrangeView(slot), true)
    })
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
      this.#place(() => {
        for (const panel of [...this.#dock!.panels]) if (slotOf(panel.id) === gone.slot) this.#dock!.removePanel(panel)
      }, true)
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
