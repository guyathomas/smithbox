<!-- A box with a search and the values that a link can have: rows of a param, aliases, or the options of an enum. The property
     grid opens it from the menu of a field; make it anew for each field. -->
<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { ApiError, useProject } from '$lib/api'
  import { Popup, Rows, SearchField, t, tooltip, type Anchor } from '$lib/kit'
  import type { Choices, Link, PickChoice } from '../../bindings/sb-core/reference_helpers'

  interface Props {
    /** What the values are for. Or `read`. */
    link?: Link
    /** Asks for values that no link names. Their search has no toggle. */
    read?: (search: string, first: number, count: number) => Promise<Choices>
    label: string
    anchor: HTMLElement | Anchor
    onpick: (value: string) => void
    onclose: () => void
  }

  let { link, read: readChoices, label, anchor, onpick, onclose }: Props = $props()

  /** So many are asked for at a time: some games have more than 5000 event flags with a name. */
  const PART = 200

  const api = useProject()
  const id = $props.id()
  const isRows = $derived(!link || link.kind === 'Param')

  let open = $state(true)
  let search = $state('')
  let exact = $state(false)
  /** Undefined until the first answer. */
  let count = $state<number>()
  /** With holes where nobody has looked yet. */
  let found = $state.raw<PickChoice[]>([])
  let problem = $state<string>()
  let at = $state(0)
  let field = $state<ReturnType<typeof SearchField>>()
  let rows = $state<ReturnType<typeof Rows>>()
  let list = $state<HTMLDivElement>()
  /** The parts of this search that were asked for. */
  let parts = new Set<number>()
  let running: Promise<void> | undefined

  const read = (search: string, exact: boolean, part: number) =>
    link
      ? api.call('references/choices', { link, search, exact, first: part * PART, count: PART })
      : readChoices!(search, part * PART, PART)

  function ask(text: string, isExact: boolean): Promise<void> {
    const mine: Promise<void> = read(text, isExact, 0)
      .then(async (answer) => {
        if (mine !== running) return
        const isInList = !!list?.contains(document.activeElement)
        problem = undefined
        search = text
        exact = isExact
        count = answer.count
        found = answer.choices
        parts = new Set([0])
        at = 0
        rows?.scrollToTop()
        await tick()
        if (isInList && !list) field?.focus()
      })
      .finally(() => {
        if (mine === running) running = undefined
      })
    running = mine
    return mine
  }

  /** Reads what is scrolled to. */
  async function show(first: number, last: number) {
    const mine = parts
    for (let part = Math.floor(first / PART); part * PART < last; part++) {
      if (mine.has(part)) continue
      mine.add(part)
      try {
        const answer = await read(search, exact, part)
        if (mine !== parts) return
        const all = found.slice()
        answer.choices.forEach((choice, index) => (all[part * PART + index] = choice))
        found = all
      } catch (error) {
        mine.delete(part)
        if (mine === parts) problem = ApiError.from(error).message
      }
    }
  }

  onMount(() => {
    // After the popup is shown; before, nothing in it can have the focus
    void tick().then(() => field?.focus())
    ask('', false).catch((error: unknown) => (problem = ApiError.from(error).message))
  })

  /** From the search to the list, once it is the one that was searched for: Enter there takes a value. */
  async function leave() {
    try {
      await running
    } catch {
      // The field says why
      return
    }
    if (!running) list?.focus()
  }

  function pick(choice: PickChoice | undefined) {
    if (!choice) return
    onpick(choice.value)
    open = false
    onclose()
  }

  function move(to: number) {
    at = Math.max(0, Math.min(to, (count ?? 0) - 1))
    rows?.scrollTo(at)
  }

  function key(event: KeyboardEvent) {
    const page = rows?.pageSize() ?? 1
    if (event.key === 'ArrowDown') move(at + 1)
    else if (event.key === 'ArrowUp') {
      if (at === 0) field?.focus()
      else move(at - 1)
    } else if (event.key === 'PageDown') move(at + page)
    else if (event.key === 'PageUp') move(at - page)
    else if (event.key === 'Home') move(0)
    else if (event.key === 'End') move((count ?? 0) - 1)
    else if (event.key === 'Enter' || event.key === ' ') {
      // The list is about to be another one
      if (!running) pick(found[at])
    } else return
    event.preventDefault()
    event.stopPropagation()
  }
</script>

{#snippet row(index: number)}
  {const choice = $derived(found[index])}
  {#if choice}
    <!-- The keys are handled where the focus is -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      class={['choice', { at: index === at }]}
      role="option"
      id="{id}-{index}"
      aria-selected={index === at}
      aria-setsize={count}
      aria-posinset={index + 1}
      onpointermove={() => (at = index)}
      onclick={() => pick(choice)}
      {@attach tooltip(choice.help ? { text: choice.help, wide: true } : undefined)}
    >
      <span class="kit-cut">{choice.label}</span>
    </div>
  {/if}
{/snippet}

<Popup bind:open {anchor} {onclose} role="dialog" aria-label={label}>
  <div class="box">
    <SearchField
      bind:this={field}
      value={search}
      exact={isRows ? undefined : exact}
      onfilter={ask}
      error={problem}
      placeholder={isRows ? t('PARAM_FieldDecorator_ParamRef_EntrySearch_Hint') : undefined}
      tip={isRows ? t('PARAM_FieldDecorator_ParamRef_EntrySearch_TT') : undefined}
      onleave={() => void leave()}
    />
    {#if count}
      <div class="rows" style:height="calc({Math.min(count, 14)} * var(--kit-row))">
        <Rows
          bind:this={rows}
          bind:element={list}
          {count}
          {row}
          onrange={(first, last) => void show(first, last)}
          role="listbox"
          tabindex={0}
          aria-label={label}
          aria-activedescendant="{id}-{at}"
          onkeydown={key}
        />
      </div>
    {:else if count === 0 && (search || !isRows)}
      <div class="nothing">{t('KIT_No_Matches')}</div>
    {/if}
  </div>
</Popup>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 24rem;
    padding: 0.3rem;
  }

  .rows {
    display: grid;
  }

  .choice {
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 0.5rem;
  }

  .at {
    background: var(--ImGui_Selection);
  }

  .nothing {
    padding: 0.2rem 0.4rem;
    color: var(--kit-muted);
  }
</style>
