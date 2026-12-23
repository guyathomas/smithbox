<!-- A time axis with rows of bars and marks, a playhead, and everything the pointer and the keys do with them: zoom, select,
     drag. It has no data of its own: it says what the user wants (`onpick`, `oncommit`, `onseek`), and shows what comes back.

     Keys: Space plays, Left and Right step or move what is selected, Comma and Period step, Home and End go to the ends; only
     those that `actions` and `nudge` have something for. All others are left to shortcuts. -->
<script lang="ts" module>
  const NONE: readonly never[] = []
  /** Those of the Time Act Editor. */
  const STEPS = [1, 5, 10, 30, 60, 150, 300, 600]
  /** Until a tooltip is shown, as in the kit. */
  const DELAY = 400
  /** For how long after the release what was asked for is shown, until it comes back. */
  const SETTLE = 300
  /** What a notch of the wheel is in pixels. A trackpad sends many small parts of it. */
  const NOTCH = 100
  const ZOOM = 1.25
</script>

<script lang="ts" generics="Target">
  import { onDestroy, tick, untrack } from 'svelte'
  import { ContextMenu, Icon, type MenuItem } from '$lib/kit'
  import { askedOf } from './asked.svelte'
  import { axisOf, clamp, fit as fitAll, fitTo, pan, reveal as revealed, tickStep, type Span } from './axis'
  import { intoFrozen, joined, type Frozen } from './freeze'
  import {
    abort,
    boxed,
    draggedBy,
    nudge as nudged,
    press,
    release,
    runOn,
    update,
    type Gesture,
    type Message,
    type Point,
    type Scene,
    type Step,
  } from './gestures'
  import Hint from './Hint.svelte'
  import { hitTest, onArrow, type Layout } from './hit'
  import { lookOf } from './look.svelte'
  import { paintRows, paintRuler } from './paint'
  import PanBar from './PanBar.svelte'
  import { draggedOf, pickedOf, reachOf, wanted } from './preview'
  import { EDGE_RUN, FOLD, INDENT, LABELS, LINES, MARGIN, RULER } from './sizes'
  import Surface from './Surface.svelte'
  import type { Band, Before, Hit, Modifiers, TimelineProps, TimelineWindow } from './types'
  import { viewsOf } from './views.svelte'

  let {
    target,
    label,
    rows,
    bars = NONE,
    marks = NONE,
    bands = NONE,
    pins = NONE,
    range,
    extent,
    seekable,
    playhead,
    playing = false,
    viewKey = '',
    frameWidth,
    tickLabel = String,
    tickSteps = STEPS,
    gutter = 12,
    rowHeight = 1.5,
    wheel = 'rows',
    snapSeek = true,
    boxBy = 'touch',
    gesture: means,
    limit,
    onpick,
    onclick,
    ondrag,
    oncommit,
    oncancel,
    onseek,
    onrange,
    onpin,
    onlabel,
    onfold,
    onwindow,
    actions,
    nudge,
    menu,
    oncontext,
    tip,
    readout,
    below,
  }: TimelineProps<Target> = $props()

  let root: HTMLDivElement
  let frame: HTMLDivElement
  let scroller: HTMLDivElement
  let probe = $state<HTMLElement>()

  // Sizes, in pixels

  /** Without the scrollbar. */
  let wide = $state(0)
  let high = $state(0)
  let top = $state(0)
  const look = $derived(probe && lookOf(probe))
  const rem = $derived(look?.rem ?? 14)
  const names = $derived(Math.round(gutter * rem))
  const margin = $derived(Math.round(MARGIN * rem))
  const left = $derived(names + margin)
  const ruler = $derived(Math.round(RULER * rem))
  const line = $derived(Math.max(Math.round(rowHeight * rem), 1))
  const width = $derived(wide && Math.max(wide - left - margin, 40))

  // What is shown

  let gesture = $state.raw<Gesture>()
  /** The middle button is down: where, and where the view began then. */
  let panning = $state.raw<{ x: number; start: number }>()
  let frozen = $state.raw<Frozen>()
  const still = $derived.by(() => (gesture || asked.holding ? frozen : undefined))
  // An editor that hands on an object of props gives all of them anew for each frame of playback. These stop at what is new
  const rowsNow = $derived(rows)
  const barsNow = $derived(bars)
  const marksNow = $derived(marks)
  const lanes = $derived(still?.rows ?? rowsNow)
  const room = $derived(still ? joined(still.extent, extent) : extent)
  const given = $derived.by(() => {
    const now = { bars: barsNow, marks: marksNow }
    return still ? intoFrozen(still, now, rowsNow) : now
  })

  const asked = askedOf({ items: () => given, extent: () => room })

  const items = $derived.by(() => {
    let now = asked.shown
    if (gesture?.kind === 'box') {
      const pick = boxed(gesture, { line, rows: lanes, boxBy })
      if (pick) now = pickedOf(now, wanted(pick, now))
    }
    // With `ondrag` they come moved from Rust
    if ((gesture?.kind === 'items' || gesture?.kind === 'nudge') && !ondrag) {
      now = draggedOf(now, gesture.drag, room, (item) => !!item.selected)
    }
    return now
  })

  const views = viewsOf({
    key: () => viewKey,
    extent: () => room,
    width: () => width,
    frameWidth: () => frameWidth && frameWidth * rem,
  })
  const axis = $derived(axisOf(views.now, width))

  /** Where the playhead was dragged to, until it is there. */
  let sought = $state<number>()
  let forget: ReturnType<typeof setTimeout> | undefined
  const head = $derived(sought ?? playhead)
  $effect(() => {
    if (gesture?.kind === 'seek' || sought === undefined || playhead === undefined) return
    if (Math.abs(playhead - sought) < 1e-3) sought = undefined
  })

  /** The range that was drawn, until `range` is another one than it was. */
  let drawn = $state.raw<{ range: Span | undefined; before: Span | undefined }>()
  const shownRange = $derived.by(() => {
    if (gesture?.kind === 'range') return gesture.range
    return drawn && drawn.before === range ? drawn.range : range
  })

  const tints = $derived<readonly Band[]>(
    shownRange
      ? [
          ...bands,
          {
            from: shownRange.start,
            to: shownRange.end,
            color: 'var(--timeline-range)',
            edge: 'var(--timeline-range-edge)',
          },
        ]
      : bands,
  )
  const ground = $derived(
    look && {
      look,
      axis,
      extent: room,
      margin,
      bands: tints,
      labels: tickStep(axis, tickSteps, LABELS * rem),
      lines: tickStep(axis, tickSteps, LINES * rem),
    },
  )
  const rulerScene = $derived(ground && { ...ground, tickLabel })
  const rowsScene = $derived(ground && { ...ground, rows: lanes, ...items, line, top })

  const seen = $derived.by(() => {
    const first = Math.floor(top / line)
    const last = Math.min(Math.ceil((top + high) / line), lanes.length)
    return Array.from({ length: Math.max(last - first, 0) }, (_, at) => first + at)
  })
  const folds = $derived(lanes.some((row) => row.open !== undefined))

  /** For the elements over the canvas. */
  const xOf = (at: number) => Math.round((margin + axis.toX(at)) * devicePixelRatio) / devicePixelRatio

  // What is asked of it from outside

  /** What has to know the size waits until there is one. */
  const waiting: (() => void)[] = []
  const measured = (work: () => void) => void (wide ? work() : waiting.push(work))
  $effect(() => {
    if (wide) untrack(() => waiting.splice(0).forEach((work) => work()))
  })

  /** Shows all of a time span, with `margin` frames on both sides, or everything. */
  export function fit(span?: Span, margin = 0) {
    measured(() => views.set(span ? fitTo(span, margin, room) : fitAll(room)))
  }

  /** Above 1 comes closer. */
  export function zoom(factor: number) {
    measured(() => views.zoom(views.now.start + views.now.span / 2, 1 / factor))
  }

  /** Scrolls no further than it has to. For what was selected or gone to from elsewhere. */
  export function reveal({ row, from, to }: { row?: number; from: number; to: number }) {
    measured(() => {
      const next = revealed(views.now, { start: from, end: to }, room)
      if (next !== views.now) views.set(next)
      // The row may have come just now
      if (row !== undefined) void tick().then(() => scroller && scrollTo(row))
    })
  }

  function scrollTo(row: number) {
    const start = row * line
    const { scrollTop, clientHeight } = scroller
    if (start >= scrollTop && start + line <= scrollTop + clientHeight) return
    const near = start + 2 * line >= scrollTop && start <= scrollTop + clientHeight + line
    if (!near) scroller.scrollTop = start - (clientHeight - line) / 2
    else scroller.scrollTop = start < scrollTop ? start : start + line - clientHeight
  }

  /** Breaks off a drag, as Escape does. */
  export function cancel() {
    stop()
  }

  export function focus() {
    root.focus({ preventScroll: true })
  }

  // Following

  const runs = $derived(playing)
  $effect(() => {
    if (runs) untrack(views.attend)
  })
  $effect(() => {
    if (!playing || gesture || panning || playhead === undefined) return
    const at = playhead
    untrack(() => views.follow(at))
  })

  const place = $derived(viewKey)
  $effect(() => {
    void place
    untrack(() => {
      scroller.scrollTop = views.top
      top = scroller.scrollTop
    })
  })

  function scrolled(event: Event) {
    // It comes later, when the timeline may be gone
    top = views.top = (event.currentTarget as HTMLElement).scrollTop
    offer(undefined)
    again()
  }

  let loaded: (TimelineWindow & { about: string }) | undefined
  let loading = $state(false)
  $effect(() => {
    if (!onwindow || !wide || !high || loading) return
    const { start, span } = views.now
    const [first, last] = [Math.floor(top / line), Math.min(Math.ceil((top + high) / line), lanes.length)]
    const { perPixel } = axis
    if (
      loaded?.about === about &&
      first >= loaded.firstRow &&
      last <= loaded.lastRow &&
      start >= loaded.from &&
      start + span <= loaded.to &&
      // Closer than this, what was joined can be told apart
      perPixel * 2 > loaded.perPixel
    ) {
      return
    }
    const more = Math.ceil((last - first) / 2)
    const next = {
      firstRow: Math.max(first - more, 0),
      lastRow: Math.min(last + more, lanes.length),
      from: start - span / 2,
      to: start + span * 1.5,
      perPixel,
    }
    loaded = { ...next, about }
    const result = untrack(() => onwindow(next))
    if (!(result instanceof Promise)) return
    loading = true
    // A failure goes on to the window's unhandledrejection
    void result.finally(() => (loading = false))
  })

  // Gestures

  /** Of the press. Its place on the screen stays the same: a field that is left may show an error and move everything. */
  let pointer: { id: number; button: number; x: number; y: number; pressed: Point; box: DOMRect } | undefined
  /** What was shown when it began. */
  let began: Target
  let before: Before | undefined
  let letGo = () => {}
  /** The right button went down during a drag, so its menu doesn't open when it comes up. */
  let muted = false
  let cursor = $state('')

  const layout = (): Layout => ({
    axis,
    extent: room,
    rem,
    gutter: names,
    left,
    right: wide,
    ruler,
    line,
    height: high,
    top,
    rows: lanes,
    ...items,
    pins,
  })

  const scene = (): Scene => ({
    axis,
    seekable,
    playhead,
    rows: lanes,
    line,
    pins,
    snapSeek,
    boxBy,
    gesture: means,
    limit: limit && ((drag) => limit(drag, (before ??= { selected: reachOf(asked.shown, drag.kind), extent }))),
    can: { edit: !!oncommit, seek: !!onseek, range: !!onrange, pin: !!onpin },
  })

  const keysOf = (event: MouseEvent | KeyboardEvent): Modifiers => ({
    shift: event.shiftKey,
    ctrl: event.ctrlKey || event.metaKey,
    alt: event.altKey,
  })

  /** A row as the editor knows it: its rows may be newer than those shown. */
  function rowNow(row: number): number {
    const at = still ? rows.findIndex(({ id }) => id === lanes[row]?.id) : row
    return at < 0 ? row : at
  }
  const told = (hit: Hit): Hit => ('row' in hit && still ? { ...hit, row: rowNow(hit.row) } : hit)

  function send(messages: Message[]) {
    for (const message of messages) {
      switch (message.say) {
        case 'pick': {
          const { pick } = message
          const said =
            pick.kind === 'box' ? { ...pick, rows: [rowNow(pick.rows[0]), rowNow(pick.rows[1])] as const } : pick
          if (onpick) asked.pick(pick, () => onpick(said as typeof pick, began))
          break
        }
        case 'click':
          onclick?.(told(message.hit))
          break
        case 'drag':
          ondrag?.(message.drag, began)
          break
        case 'commit':
          asked.drop(message.drag, !!ondrag, () => oncommit?.(message.drag, began))
          break
        case 'cancel':
          oncancel?.()
          break
        case 'seek':
          sought = message.at
          clearTimeout(forget)
          if (message.done) forget = setTimeout(() => (sought = undefined), SETTLE)
          onseek?.(message.at, message.done)
          break
        case 'range': {
          const mine = { range: message.range, before: range }
          drawn = mine
          setTimeout(() => drawn === mine && (drawn = undefined), SETTLE)
          onrange?.(message.range)
          break
        }
        case 'pin':
          onpin?.(message.pin, message.at, began)
          break
      }
    }
  }

  function step([next, messages]: Step) {
    gesture = next
    send(messages)
  }

  function start() {
    began = $state.snapshot(target) as Target
    frozen = { rows, items: { bars, marks }, extent }
    before = undefined
    letGo = views.hold()
    offer(undefined)
    addEventListener('pointermove', move, true)
    addEventListener('pointerup', up, true)
    addEventListener('pointercancel', broken, true)
    addEventListener('keydown', keyDuring, true)
    addEventListener('keyup', keyDuring, true)
    addEventListener('blur', stop)
  }

  function finish(messages: Message[]) {
    removeEventListener('pointermove', move, true)
    removeEventListener('pointerup', up, true)
    removeEventListener('pointercancel', broken, true)
    removeEventListener('keydown', keyDuring, true)
    removeEventListener('keyup', keyDuring, true)
    removeEventListener('blur', stop)
    cancelAnimationFrame(running)
    running = 0
    pointer = undefined
    held.clear()
    cursor = ''
    try {
      // While the rows are still those of the drag
      send(messages)
    } finally {
      gesture = panning = undefined
      letGo()
    }
  }

  /** Not once it is over and the editor is told, which may take the focus away or the timeline down. */
  const busy = () => !!pointer || held.size > 0

  function stop() {
    if (busy()) finish(gesture ? abort(gesture) : [])
  }

  function pointOf({ x, y, box }: NonNullable<typeof pointer>): Point {
    return { x: x - box.left - left, y: y - box.top - ruler + scroller.scrollTop }
  }

  function down(event: PointerEvent) {
    if (busy() || !event.isPrimary || event.button > 2) return
    muted = false
    rested = undefined
    const { button, clientX: x, clientY: y, pointerId: id } = event
    const box = frame.getBoundingClientRect()
    const hit = hitTest(layout(), x - box.left, y - box.top)
    // First, so that a field that is left by this has sent its text
    if (button !== 1) focus()
    offer(undefined)
    if (button === 2 || (!hit && button === 0) || x - box.left >= wide) return
    if (hit?.on === 'label' && button === 0) {
      const row = lanes[hit.row]!
      if (onfold && onArrow({ rem }, row, x - box.left)) onfold(rowNow(hit.row), !row.open)
      else onlabel?.(rowNow(hit.row), keysOf(event))
      return
    }
    try {
      frame.setPointerCapture(id)
    } catch {
      // An event that a test has made up has no pointer
    }
    pointer = { id, button, x, y, pressed: { x, y }, box }
    start()
    if (button === 1) {
      panning = { x, start: views.now.start }
      cursor = 'grabbing'
    } else if (hit) step(press(hit, pointOf(pointer), keysOf(event), scene()))
  }

  function move(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return
    if (event.buttons & 2) muted = true
    if (!(event.buttons & (pointer.button === 1 ? 4 : 1))) {
      // With another button down there is no event of its own for the release. Without any, nobody saw it
      if (event.buttons) up(event)
      else stop()
      return
    }
    pointer.x = event.clientX
    pointer.y = event.clientY
    if (panning) {
      views.set(pan({ start: panning.start, span: views.now.span }, (panning.x - pointer.x) * axis.perPixel, room))
    } else refresh(keysOf(event))
  }

  function up(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return
    if (gesture && gesture.kind !== 'press') {
      // The end of a drag is no click
      const click = (event: Event) => event.stopPropagation()
      addEventListener('click', click, true)
      setTimeout(() => removeEventListener('click', click, true))
    }
    finish(gesture ? release(gesture, scene()) : [])
  }

  const broken = (event: PointerEvent) => event.pointerId === pointer?.id && stop()

  /** The pointer, a modifier or the view has changed. */
  function refresh(keys: Modifiers) {
    if (!gesture || !pointer) return
    step(update(gesture, pointOf(pointer), keys, scene()))
    dragged = { x: pointer.x, y: pointer.y }
    if (gesture.kind !== 'press') {
      const { hit } = gesture as Extract<Gesture, { hit: Hit }>
      if (hit.on === 'bar' && hit.part !== 'middle') cursor = 'ew-resize'
      running ||= requestAnimationFrame(run)
    }
  }

  const again = () => gesture && 'keys' in gesture && refresh(gesture.keys)

  let running = 0
  let ranAt = 0
  /** Near an edge the view moves along. */
  function run(now: number) {
    const time = Math.min((now - ranAt) / 16.7, 3)
    ranAt = now
    running = 0
    if (!pointer || !gesture || gesture.kind === 'press') return
    const { box, pressed } = pointer
    const edge = EDGE_RUN * rem
    const across = runOn(pointer.x - box.left - left, pressed.x - box.left - left, width, edge)
    const along =
      gesture.kind === 'box' ? runOn(pointer.y - box.top - ruler, pressed.y - box.top - ruler, high, edge) : 0
    if (!across && !along) return
    const next = pan(views.now, across * time * axis.perPixel, room)
    if (next.start !== views.now.start) {
      views.set(next)
      again()
    }
    // This comes back through `scrolled`
    if (along) scroller.scrollTop += along * time
    running ||= requestAnimationFrame(run)
  }

  // Something else is shown: nothing of what was going on belongs to it
  const about = $derived(JSON.stringify([target, viewKey]))
  let shownAbout = untrack(() => about)
  $effect.pre(() => {
    if (about === shownAbout) return
    shownAbout = about
    untrack(() => {
      if (busy()) finish(gesture ? abort(gesture, true) : [])
      asked.clear()
      sought = drawn = undefined
      offer(undefined)
    })
  })

  // What is dragged was deleted. With `onwindow` it may only be out of sight
  $effect.pre(() => {
    if (gesture?.kind !== 'items' || onwindow) return
    const { hit } = gesture
    const id = hit.on === 'bar' ? hit.bar.id : hit.on === 'mark' ? hit.mark.id : undefined
    if (![...given.bars, ...given.marks].some((item) => item.id === id)) untrack(stop)
  })

  onDestroy(() => {
    clearTimeout(timer)
    clearTimeout(forget)
    if (busy()) finish(gesture ? abort(gesture, true) : [])
  })

  // Keys

  /** The arrow keys that are down for a nudge. */
  const held = new Set<string>()
  const ARROWS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 }
  const COMMAS: Record<string, number> = { Comma: -1, Period: 1 }
  const far = (event: KeyboardEvent) => (event.shiftKey ? 10 : 1)

  function keyDuring(event: KeyboardEvent) {
    // On Windows, Alt alone goes to the menu of the window
    event.preventDefault()
    const down = event.type === 'keydown'
    // No shortcut acts during a drag. What was held before it may come up
    if (down) event.stopImmediatePropagation()
    if (down && event.key === 'Escape') return stop()
    if (gesture?.kind !== 'nudge') return refresh(keysOf(event))
    if (!(event.key in ARROWS)) return
    if (down) {
      held.add(event.key)
      const { id } = gesture.drag
      step(nudged(gesture, id, ARROWS[event.key]! * far(event), scene()))
    } else if (held.delete(event.key) && !held.size) finish(release(gesture, scene()))
  }

  function key(event: KeyboardEvent) {
    // Not what is typed in the pane below
    if ((event.target !== root && event.target !== scroller) || event.isComposing) return
    offer(undefined)
    if (event.ctrlKey || event.metaKey || !act(event)) return
    event.preventDefault()
    event.stopPropagation()
  }

  function act(event: KeyboardEvent): boolean {
    const arrow = ARROWS[event.key]
    const id = arrow && oncommit ? nudge?.(keysOf(event)) : undefined
    if (arrow && id !== undefined) {
      held.add(event.key)
      start()
      step(nudged(undefined, id, arrow * far(event), scene()))
      return true
    }
    if (event.altKey) return false
    const by = arrow ?? COMMAS[event.code]
    if (by) {
      actions?.step?.(by * far(event))
      return !!actions?.step
    }
    const once = { ' ': actions?.play, Home: actions?.start, End: actions?.end }[event.key]
    if (!event.repeat) once?.()
    return !!once
  }

  // The wheel

  function wheeled(event: WheelEvent) {
    offer(undefined)
    const { deltaX, deltaY } = event
    const ctrl = event.ctrlKey || event.metaKey
    const sideways = Math.abs(deltaX) > Math.abs(deltaY)
    if (event.shiftKey || sideways) views.pan((sideways ? deltaX : deltaY) * axis.perPixel)
    else if (ctrl === (wheel === 'rows')) {
      const x = event.clientX - frame.getBoundingClientRect().left - left
      views.zoom(axis.toTime(clamp(x, 0, width)), ZOOM ** (deltaY / NOTCH))
    } else {
      // Over the rows the browser does it, and smoothly
      if (!ctrl && scroller.contains(event.target as Node)) return
      scroller.scrollTop += deltaY
    }
    event.preventDefault()
    again()
  }

  // Tooltips and menus

  let dragged = $state.raw({ x: 0, y: 0 })
  /** Asked again when new items have come: with `ondrag` the editor reads the text from them. */
  const spoken = $derived.by(() => {
    const drag = draggedBy(gesture)
    return drag && readout?.(drag)
  })

  let hint = $state.raw<{ text: string; x: number; y: number }>()
  let offered: string | undefined
  /** Where the pointer rests, if nothing has been pressed there. */
  let rested: { x: number; y: number } | undefined
  let timer: ReturnType<typeof setTimeout> | undefined

  /** Shown once the pointer has rested on what it is about. */
  function offer(text: string | undefined) {
    if (text === offered) return
    offered = text
    hint = undefined
    clearTimeout(timer)
    if (text) timer = setTimeout(() => rested && (hint = { text, ...rested }), DELAY)
  }

  function hover() {
    if (busy() || !rested) return
    const { x, y } = rested
    const box = frame.getBoundingClientRect()
    const hit = hitTest(layout(), x - box.left, y - box.top)
    const pull = (hit?.on === 'bar' && hit.part !== 'middle' && oncommit) || (hit?.on === 'ruler' && hit.pin && onpin)
    cursor = pull ? 'ew-resize' : ''
    offer(hit && tip?.(told(hit)))
  }

  // Something else may come under the pointer without its moving
  $effect(() => {
    void [items, axis, top]
    untrack(hover)
  })

  /** From the keyboard the menu belongs to what is selected. */
  function chosen(): Hit | undefined {
    const bar = items.bars.find((bar) => bar.primary) ?? items.bars.find((bar) => bar.selected)
    if (bar) return { on: 'bar', bar, row: bar.row, at: bar.start, part: 'middle', selected: true }
    const mark = items.marks.find((mark) => mark.selected === true)
    return mark && { on: 'mark', mark, row: mark.row, at: mark.at, selected: true }
  }

  function entries(event: MouseEvent): MenuItem[] {
    offer(undefined)
    if (busy() || muted) return []
    const { clientX: x, clientY: y } = event
    const box = frame.getBoundingClientRect()
    const hit = event.button === 2 ? hitTest(layout(), x - box.left, y - box.top) : chosen()
    if (!hit) return []
    if ((hit.on === 'bar' && !hit.bar.locked && !hit.selected) || (hit.on === 'mark' && !hit.selected)) {
      began = $state.snapshot(target) as Target
      send([{ say: 'pick', pick: { kind: 'only', id: hit.on === 'bar' ? hit.bar.id : hit.mark.id } }])
    }
    if (oncontext?.(told(hit), { x, y })) return []
    return menu?.(told(hit)) ?? []
  }
</script>

<ContextMenu items={entries} {label}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class={['timeline', below && 'shared']}
    role="application"
    tabindex="0"
    aria-label={label}
    data-focus-home
    bind:this={root}
    onkeydown={key}
    onwheel={wheeled}
    onfocusout={(event) => !root.contains(event.relatedTarget as Node | null) && stop()}
  >
    <span class="probe" hidden bind:this={probe}></span>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="frame"
      style:--ruler="{ruler}px"
      style:--rows="{lanes.length * line}px"
      style:cursor
      bind:this={frame}
      onpointerdown={down}
      onpointermove={({ clientX: x, clientY: y }) => ((rested = { x, y }), hover())}
      onpointerleave={() => ((rested = undefined), offer(undefined))}
      onmousedown={(event) => event.preventDefault()}
    >
      <div class="ruler">
        <div class="canvas" style:left="{names}px" style:width="{wide - names}px">
          {#if rulerScene && wide}<Surface scene={rulerScene} paint={paintRuler} />{/if}
        </div>
      </div>
      <div class="stage">
        <div class="canvas" style:left="{names}px" style:width="{wide - names}px">
          {#if rowsScene && wide}<Surface scene={rowsScene} paint={paintRows} />{/if}
          {#if gesture?.kind === 'box'}
            {const { span, top: from, bottom } = $derived(gesture.box)}
            <div
              class="box"
              style:left="{xOf(span.start)}px"
              style:width="{xOf(span.end) - xOf(span.start)}px"
              style:top="{from - top}px"
              style:height="{bottom - from}px"
            ></div>
          {/if}
        </div>
        {#if names}
          <div class="names" style:width="{names}px">
            <div style:transform="translateY({-top}px)">
              {#each seen as index (index)}
                {const row = $derived(lanes[index])}
                {#if row}
                  <div
                    class={['name', row.tone]}
                    style:top="{index * line}px"
                    style:height="{line}px"
                    style:padding-left="calc(4px + {(row.depth ?? 0) * INDENT}rem)"
                  >
                    {#if folds}
                      <span class="arrow" style:width="{FOLD}rem">
                        {#if row.open !== undefined}<Icon name={row.open ? 'CaretDown' : 'CaretRight'} />{/if}
                      </span>
                    {/if}
                    <span class="kit-cut">{row.label}</span>
                  </div>
                {/if}
              {/each}
            </div>
          </div>
        {/if}
        <!-- Nothing is in it: it has the scrollbar and takes the pointer -->
        <div
          class="scroller"
          tabindex="-1"
          bind:this={scroller}
          bind:clientWidth={wide}
          bind:clientHeight={high}
          onscroll={scrolled}
        >
          <div style:height="{lanes.length * line}px"></div>
        </div>
      </div>
    </div>
    {#if below && wide}<div class="below">{@render below(axis, left)}</div>{/if}
    <!-- Elements, so that a playhead that moves sixty times a second paints nothing again -->
    <div class="over" style:left="{names}px" style:width="{wide - names}px">
      {#each pins as pin (pin.id)}
        <div class="pin" style:height="{ruler}px" style:transform="translateX({xOf(pin.at)}px)"></div>
      {/each}
      {#if gesture?.kind === 'pin'}
        <div class="line" style:transform="translateX({clamp(xOf(gesture.at), margin, margin + width)}px)"></div>
      {/if}
      {#if head !== undefined}
        <div class="line playhead" style:transform="translateX({xOf(head)}px)"></div>
      {/if}
    </div>
    <div class="pan" style:padding-left="{left}px" style:width="{wide - margin}px">
      <PanBar
        view={views.now}
        extent={room}
        onpan={(start) => views.set(pan(views.now, start - views.now.start, room))}
      />
    </div>
  </div>
</ContextMenu>
{#if spoken}<Hint text={spoken} {...dragged} />{:else if hint}<Hint {...hint} />{/if}

<style>
  .timeline {
    display: flex;
    position: relative;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    outline: none;
    background: var(--ImGui_TitleBarBg);
  }

  .timeline:focus-visible::after {
    position: absolute;
    inset: 0;
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
    content: '';
    pointer-events: none;
  }

  .probe {
    font-size: var(--kit-size);
  }

  .frame {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: calc(var(--ruler) + 2rem);
    touch-action: none;
  }

  /* The rows take what they need, and the pane below the rest */
  .shared > .frame {
    flex: 0 1 calc(var(--ruler) + var(--rows));
  }

  .below {
    position: relative;
    flex: 1 1 0;
    min-height: 8.6rem;
    overflow: hidden;
    border-top: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  .ruler {
    position: relative;
    flex: none;
    height: var(--ruler);
  }

  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    background: var(--ImGui_ChildBg);
  }

  .canvas {
    position: absolute;
    top: 0;
    bottom: 0;
    overflow: hidden;
  }

  .names {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    overflow: hidden;
    border-right: 1px solid var(--kit-line);
    background: var(--ImGui_TitleBarBg);
  }

  .name {
    display: flex;
    position: absolute;
    left: 0;
    right: 0;
    align-items: center;
    padding-right: 4px;
    white-space: pre;
  }

  .dull {
    color: var(--kit-muted);
  }

  .active {
    background: var(--ImGui_Input_Background_Hover);
    color: var(--ImGui_Input_CheckMark);
  }

  .arrow {
    flex: none;
    color: var(--kit-muted);
    text-align: center;
  }

  .scroller {
    position: absolute;
    inset: 0;
    overflow: hidden auto;
    outline: none;
  }

  .box {
    position: absolute;
    border: 1px solid var(--ImGui_Input_CheckMark);
    background: color-mix(in srgb, var(--ImGui_Input_CheckMark) 15%, transparent);
  }

  .over {
    position: absolute;
    top: 0;
    bottom: 0.8rem;
    overflow: hidden;
    pointer-events: none;
  }

  .line {
    position: absolute;
    top: 0;
    bottom: 0;
    left: calc(-1 * var(--wide) / 2);
    --wide: 0.143rem;
    width: var(--wide);
    background: var(--kit-text);
  }

  .playhead {
    background: var(--timeline-playhead);
  }

  /* A triangle that ends where the pin is */
  .pin {
    position: absolute;
    top: 0;
    left: -0.6rem;
    width: 0.6rem;
    background: var(--kit-text);
    clip-path: polygon(0 1px, 100% 1px, 100% calc(100% - 1px));
  }

  .pan {
    flex: none;
    height: 0.8rem;
  }
</style>
