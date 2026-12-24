<!-- A short list that is in the page as a whole, under headings that can be folded. The arrow keys select as they go. -->
<script lang="ts" module>
  export interface Section<T> {
    key: string
    /** Null for rows without a heading. */
    title: string | null
    tip?: string
    /** Over this section and those after it. */
    heading?: string
    /** Until the user folds it. */
    open: boolean
    rows: T[]
  }
</script>

<script lang="ts" generics="T extends { selected: boolean }">
  import { tick, type Snippet } from 'svelte'
  import { ContextMenu, Icon, tooltip, type MenuItem } from '$lib/kit'

  interface Props {
    label: string
    sections: Section<T>[]
    id: (row: T) => number
    /** For typing the first letters. */
    name: (row: T) => string
    row: Snippet<[T]>
    onselect: (row: T) => Promise<unknown>
    menu: (row: T) => MenuItem[]
    /** Shown when there are no rows. */
    empty: Snippet
  }

  let { label, sections, id, name, row, onselect, menu, empty }: Props = $props()

  const uid = $props.id()
  let box = $state<HTMLDivElement>()
  /** What the user folded or unfolded. */
  let folded = $state<Record<string, boolean>>({})
  const isOpen = (section: Section<T>) => section.title === null || !(folded[section.key] ?? !section.open)

  /** Shown until Rust says so too. */
  let wanted = $state<number>()
  const chosen = $derived(sections.flatMap((section) => section.rows).find((row) => row.selected))
  const selected = $derived(wanted ?? (chosen && id(chosen)))
  const shown = $derived(sections.filter(isOpen).flatMap((section) => section.rows))

  const scroll = async () => {
    await tick()
    box?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }

  // A link can lead into a section that is folded
  let last: number | undefined
  $effect(() => {
    const now = chosen && id(chosen)
    if (now === last) return
    last = now
    const section = sections.find((section) => section.rows.some((row) => row.selected))
    if (section && !isOpen(section)) folded[section.key] = false
    void scroll()
  })

  let round = 0
  async function choose(row: T) {
    const mine = ++round
    wanted = id(row)
    void scroll()
    try {
      await onselect(row)
    } finally {
      if (mine === round) wanted = undefined
    }
  }

  let typed = ''
  let typedAt = 0
  function find(letter: string) {
    const now = performance.now()
    typed = now - typedAt < 800 ? typed + letter : letter
    typedAt = now
    const at = shown.findIndex((row) => id(row) === selected)
    // The same letter again goes on to the next one
    const from = typed.length > 1 ? Math.max(at, 0) : at + 1
    const begins = (row: T) => name(row).toLowerCase().startsWith(typed.toLowerCase())
    return shown.slice(from).find(begins) ?? shown.find(begins)
  }

  function key(event: KeyboardEvent) {
    if (event.target !== box || event.ctrlKey || event.altKey || event.metaKey) return
    const at = shown.findIndex((row) => id(row) === selected)
    const end = shown.length - 1
    const steps: Record<string, number> = {
      ArrowDown: Math.min(at + 1, end),
      ArrowUp: Math.max(at - 1, 0),
      PageDown: Math.min(at + 10, end),
      PageUp: Math.max(at - 10, 0),
      Home: 0,
      End: end,
    }
    const isLetter = event.key.length === 1 && event.key !== ' '
    const next = event.key in steps ? shown[steps[event.key]!] : isLetter ? find(event.key) : undefined
    if (event.key in steps || next) event.preventDefault()
    if (next && id(next) !== selected) void choose(next)
  }

  export function focus() {
    box?.focus({ preventScroll: true })
    if (selected === undefined && shown[0]) void choose(shown[0])
  }

  let clicked = $state.raw<T>()
</script>

<ContextMenu {label} items={() => (clicked ? menu(clicked) : [])}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="box"
    role="listbox"
    tabindex="0"
    aria-label={label}
    aria-activedescendant={selected !== undefined && shown.some((row) => id(row) === selected)
      ? `${uid}-${selected}`
      : undefined}
    bind:this={box}
    onkeydown={key}
    oncontextmenucapture={(event) => {
      const at = (event.target as Element).closest<HTMLElement>('[data-row]')?.dataset.row
      // By a key it is for the selected one
      const of = at === undefined ? (event.button === 2 ? undefined : selected) : Number(at)
      clicked = shown.find((row) => id(row) === of)
      if (clicked && id(clicked) !== selected) void choose(clicked)
    }}
  >
    {#each sections as section (section.key)}
      {#if section.heading}<h3>{section.heading}</h3>{/if}
      <div role="group" aria-label={section.title ?? undefined}>
        {#if section.title !== null}
          <button
            class="title"
            tabindex="-1"
            aria-expanded={isOpen(section)}
            onclick={() => (folded[section.key] = isOpen(section))}
            {@attach tooltip(section.tip)}
          >
            <Icon name={isOpen(section) ? 'CaretDown' : 'CaretRight'} />
            <span class="kit-cut">{section.title}</span>
          </button>
        {/if}
        {#if isOpen(section)}
          {#each section.rows as one (id(one))}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class={['row', section.title !== null && 'inner']}
              id={`${uid}-${id(one)}`}
              role="option"
              tabindex="-1"
              aria-selected={id(one) === selected}
              data-row={id(one)}
              onclick={() => {
                box?.focus({ preventScroll: true })
                void choose(one)
              }}
            >
              {@render row(one)}
            </div>
          {/each}
        {/if}
      </div>
    {:else}
      {@render empty()}
    {/each}
  </div>
</ContextMenu>

<style>
  .box {
    flex: 1;
    min-height: 0;
    overflow: auto;
    outline-offset: -1px;
  }

  h3 {
    margin: 0;
    padding: 0.3rem 0.6rem;
    color: var(--kit-muted);
    font-size: inherit;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    width: 100%;
    height: var(--kit-row);
    padding: 0 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .row {
    display: flex;
    align-items: center;
    height: var(--kit-row);
    padding: 0 0.6rem;
    white-space: nowrap;
    cursor: default;
    outline: none;
  }

  .inner {
    padding-left: 1.4rem;
  }

  .row:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .row[aria-selected='true'] {
    background: var(--ImGui_Selection);
  }
</style>
