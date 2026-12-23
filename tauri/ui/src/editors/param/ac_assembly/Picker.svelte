<!-- Picks a row of a list that Rust keeps, of which there can be thousands. Like a Combo it opens below the field, with a
     box that searches the list. -->
<script lang="ts" generics="T">
  import { tick } from 'svelte'
  import { ApiError, type ListRow } from '$lib/api'
  import { afterSelecting, Button, Icon, Popup, SearchField, t, VirtualList } from '$lib/kit'

  interface Props {
    /** What is chosen. */
    text: string
    label: string
    tip: string
    /** What is chosen isn't there. */
    isMissing?: boolean
    source: string
    /** The arguments of the list beside `search` and `current`. */
    args?: Record<string, unknown>
    /** The row that is chosen. */
    current: number | undefined
    searchLabel: string
    /** A choice above the list, for no row. */
    none?: { text: string; isChosen: boolean }
    /** What the choice is for. `onpick` gets the one from when the list was opened. */
    target: T
    /** A promise that fails puts its message under the field. */
    onpick: (row: ListRow | undefined, target: T) => unknown
    /** A press with the middle button. */
    onjump?: () => void
  }

  let {
    text,
    label,
    tip,
    isMissing = false,
    source,
    args = {},
    current,
    searchLabel,
    none,
    target,
    onpick,
    onjump,
  }: Props = $props()

  let open = $state(false)
  let search = $state('')
  let button = $state<HTMLButtonElement>()
  let field = $state<SearchField>()
  let list = $state<VirtualList>()
  let held: T
  /** Why the last choice was refused, as long as what it was for is shown. */
  let refused = $state.raw<{ about: string; message: string }>()
  const about = $derived(JSON.stringify([target, text]))
  const problem = $derived(refused?.about === about ? refused.message : undefined)

  async function toggle() {
    if (open) return void (open = false)
    held = $state.snapshot(target) as T
    search = ''
    open = true
    await tick()
    field?.focus()
  }

  async function pick(row: ListRow | undefined) {
    open = false
    refused = undefined
    const asked = about
    try {
      await onpick(row, held)
    } catch (error) {
      refused = { about: asked, message: ApiError.from(error).message }
    }
  }

  /** What the keys below do, one after another. */
  let keys: Promise<unknown> = Promise.resolve()

  /**
   * Down and Enter go from the search to the first row that it found, and Enter takes it. The list would take a row of before
   * the search, and forget a step when the next one comes early: so each key waits here until the one before is done.
   */
  function key(event: KeyboardEvent) {
    const { key, target } = event
    const isSearch = target instanceof HTMLInputElement
    if ((key !== 'Enter' && key !== 'ArrowDown') || target instanceof HTMLButtonElement) return
    if (!event.isTrusted || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    event.stopPropagation()
    // The search field sends its text when it is left, and the list hears of it a tick later
    list?.focus()
    keys = keys.then(tick)
    const element = document.activeElement
    const press = (key: string) => {
      const send = async () => open && element?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }))
      keys = keys.then(() => afterSelecting(send))
    }
    if (isSearch && (search || (key === 'ArrowDown' && current === undefined))) press('Home')
    if (!isSearch || key === 'Enter') press(key)
  }

  const isMiddle = (event: MouseEvent) => event.button === 1
</script>

<span class="picker">
  <Button
    bind:element={button}
    {tip}
    aria-label="{label}: {text}"
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-invalid={problem ? 'true' : undefined}
    onclick={toggle}
    onmousedown={(event) => isMiddle(event) && event.preventDefault()}
    onauxclick={(event) => isMiddle(event) && onjump?.()}
  >
    <span class="shown">
      <span class={['kit-cut', { missing: isMissing }]}>{text}</span><Icon name="CaretDown" />
    </span>
  </Button>
  {#if problem}<span class="kit-message" role="alert">{problem}</span>{/if}
</span>

<Popup bind:open anchor={button} match role="dialog" aria-label={label}>
  <div class="box" role="presentation" onkeydowncapture={key}>
    <div class="search">
      <SearchField
        bind:this={field}
        value={search}
        onfilter={(text) => void (search = text)}
        label={searchLabel}
        placeholder={t('PARAM_AcAssembly_Filter_Hint')}
        tip={searchLabel}
      />
    </div>
    {#if none}
      <button type="button" class={['choice', { chosen: none.isChosen }]} onclick={() => void pick(undefined)}>
        {none.text}
      </button>
    {/if}
    <div class="list">
      <VirtualList
        bind:this={list}
        {source}
        args={{ ...args, search, current: current ?? null }}
        {label}
        active={current}
        selectable={false}
        onactivate={pick}
      >
        {#snippet row(row)}
          <button type="button" class="row" tabindex="-1" onclick={() => void pick(row)}>
            <span class="id">{row.cells[0]}</span><span class="kit-cut">{row.cells[1]}</span>
          </button>
        {/snippet}
        {#snippet empty()}<p>{t('KIT_No_Matches')}</p>{/snippet}
      </VirtualList>
    </div>
  </div>
</Popup>

<style>
  .picker {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .picker :global(button) {
    width: 100%;
    padding: 0 0.3rem 0 0.4rem;
    background: var(--ImGui_Input_Background);
  }

  .picker :global(button:hover) {
    background: var(--ImGui_Input_Background_Hover);
  }

  .picker :global(button > .kit-cut) {
    flex: 1;
  }

  .shown {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }

  .missing {
    color: var(--kit-error);
  }

  .box {
    display: flex;
    flex-direction: column;
    width: min(26rem, 90vw);
    height: min(24rem, 60vh);
  }

  .search {
    padding: 0.3rem;
  }

  .list {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .choice,
  .row {
    margin: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  .choice {
    flex: none;
    height: var(--kit-row);
    padding: 0 0.4rem;
  }

  .choice:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .chosen {
    background: var(--ImGui_Selection);
  }

  /* All of the row takes the click */
  .row {
    display: flex;
    position: absolute;
    inset: 0;
    align-items: center;
    gap: 0.6rem;
    padding: 0 0.4rem;
  }

  .id {
    flex: none;
    min-width: 5.5rem;
    color: var(--kit-muted);
    font-variant-numeric: tabular-nums;
  }

  p {
    margin: 0;
    padding: 0.4rem;
    color: var(--kit-muted);
  }
</style>
