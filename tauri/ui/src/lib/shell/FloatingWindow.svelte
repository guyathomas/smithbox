<!-- A window over the editors that isn't modal: the user goes on working beside it. It is moved by its title and resized at
     its right and lower edge, and doesn't take the focus when it opens. For an overlay of the shell. -->
<script module lang="ts">
  /** In pixels of the page. */
  export interface Place {
    left: number
    top: number
    width: number
    height: number
  }

  let highest = 0
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import { drag, IconButton, look, t, type DragMove } from '$lib/kit'
  import { shell } from './state.svelte'

  interface Props {
    title: string
    /** Undefined until the user moves or resizes it: in the middle. */
    place?: Place
    onclose: () => void
    children: Snippet
  }

  let { title, place = $bindable(), onclose, children }: Props = $props()

  const id = $props.id()
  let box: HTMLElement
  let order = $state(++highest)

  /** Puts it over the other floating windows. */
  export function toFront() {
    if (order !== highest) order = ++highest
  }

  export const hasFocus = () => box.contains(document.activeElement)

  export function focus() {
    box.focus({ preventScroll: true })
  }

  /** Closes it. If the focus was in it, the editor gets it back. */
  export function close() {
    if (hasFocus()) shell.dock?.focus()
    onclose()
  }

  function change(cursor: string | undefined, to: (start: Place, move: DragMove) => Partial<Place>) {
    let start: Place
    return drag({
      threshold: 1,
      cursor,
      // From where it is shown: the style sheet keeps it on the screen
      start: () => {
        const { left, top, width, height } = box.getBoundingClientRect()
        start = { left, top, width, height }
      },
      move: (move) => (place = { ...start, ...to(start, move) }),
      cancel: () => (place = start),
    })
  }

  const moving = change(undefined, ({ left, top }, { dx, dy }) => ({ left: left + dx, top: top + dy }))
  const edges = [
    { side: 'right', dragging: change('ew-resize', ({ width }, { dx }) => ({ width: width + dx })) },
    { side: 'bottom', dragging: change('ns-resize', ({ height }, { dy }) => ({ height: height + dy })) },
    {
      side: 'corner',
      dragging: change('nwse-resize', ({ width, height }, { dx, dy }) => ({ width: width + dx, height: height + dy })),
    },
  ]
  const px = (value: number | undefined) => (value === undefined ? undefined : `${value}px`)
</script>

<div
  bind:this={box}
  class="window"
  role="dialog"
  aria-labelledby={id}
  tabindex="-1"
  data-focus-home
  style:z-index={order}
  style:--left={px(place?.left)}
  style:--top={px(place?.top)}
  style:--width={px(place?.width)}
  style:--height={px(place?.height)}
  onpointerdowncapture={toFront}
>
  <header {@attach look.Interface_Allow_Window_Movement ? moving : undefined}>
    <h2 {id} class="kit-cut">{title}</h2>
    <IconButton plain icon="Times" label={t('KIT_Close')} onclick={close} />
  </header>
  <div class="content">{@render children()}</div>
  {#each edges as { side, dragging } (side)}<div class="edge {side}" {@attach dragging}></div>{/each}
</div>

<style>
  .window {
    /* As the C# window: 900 by 500 at the normal size of text */
    --width: 64rem;
    --height: 36rem;
    --left: max(0px, 50vw - 32rem);
    --top: max(0px, 50vh - 18rem);
    display: flex;
    position: absolute;
    /* Enough of the title stays on the screen to move it back */
    left: clamp(6rem - var(--width), var(--left), 100vw - 6rem);
    top: clamp(0px, var(--top), 100vh - 2rem);
    flex-direction: column;
    width: var(--width);
    min-width: 22rem;
    max-width: 100vw;
    height: var(--height);
    min-height: 14rem;
    max-height: 100vh;
    border: 1px solid var(--kit-line);
    outline: none;
    background: var(--ImGui_MainBg);
    box-shadow: var(--kit-shadow);
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    padding: 0.2rem 0.2rem 0.2rem 0.8rem;
    background: var(--Imgui_Moveable_TitleBg);
    touch-action: none;
  }

  .window:focus-within header {
    background: var(--Imgui_Moveable_TitleBg_Active);
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: inherit;
  }

  .content {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    padding: 0.8rem;
    overflow: auto;
  }

  .edge {
    position: absolute;
    right: 0;
    bottom: 0;
    touch-action: none;
  }

  .right {
    top: 0;
    width: 5px;
    margin-right: -2px;
    cursor: ew-resize;
  }

  .bottom {
    left: 0;
    height: 5px;
    margin-bottom: -2px;
    cursor: ns-resize;
  }

  .corner {
    width: 0.9rem;
    height: 0.9rem;
    margin: 0 -2px -2px 0;
    cursor: nwse-resize;
  }
</style>
