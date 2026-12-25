<!-- Chooses one of several, with a box that filters them. Only the rows on screen exist, so a thousand choices are fine.
     Without the box it is a Select. -->
<script lang="ts" generics="T = undefined">
  import { onDestroy, tick } from 'svelte'
  import { ApiError, type Choice } from '$lib/api'
  import { t } from './backend.svelte'
  import Button from './Button.svelte'
  import { newId } from './focus'
  import Icon from './Icon.svelte'
  import Popup from './Popup.svelte'
  import Rows from './Rows.svelte'
  import type { Tone } from './types'

  interface Props {
    value: string
    /** A function is asked each time the list opens. */
    options: Choice[] | (() => Promise<Choice[]>)
    /** What the value belongs to; `onselect` gets the one from when the list was opened. */
    target?: T
    /** Not called when the value that is there is chosen again. A promise that fails puts its message under the field. */
    onselect?: (value: string, target: T) => unknown
    /** Shown when no option has the value, and before the label of an option that a function gave: that one may have another
        name since. The value itself when left out. */
    text?: string
    label?: string
    filter?: boolean
    /** What the text in the filter is a value for itself. It is offered over the options that match. */
    typed?: (query: string) => Choice
    /** Said under the options. */
    note?: string
    placeholder?: string
    error?: string
    disabled?: boolean | string
    tone?: Tone
    mixed?: boolean
    tip?: string
  }

  let {
    value,
    options,
    target,
    onselect,
    text,
    label,
    filter = true,
    typed: own,
    note,
    placeholder = '',
    error,
    disabled = false,
    tone,
    mixed = false,
    tip,
  }: Props = $props()

  const id = newId('combo')
  let open = $state(false)
  let button = $state<HTMLButtonElement>()
  let search = $state<HTMLInputElement>()
  let box = $state<HTMLDivElement>()
  let rows = $state<ReturnType<typeof Rows>>()
  let query = $state('')
  let at = $state(0)
  /** What the function gave, and for which target. */
  let fetched = $state.raw<{ about: string; options: Choice[] }>()
  let loading = $state(false)
  let problem = $state<string>()
  let held: T
  let round = 0
  let gone = false
  onDestroy(() => (gone = true))

  const about = $derived(JSON.stringify(target))
  const all = $derived(Array.isArray(options) ? options : loading ? [] : (fetched?.options ?? []))
  const matching = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean)
    if (!words.length) return all
    return all.filter((option) => {
      const text = `${option.label} ${option.value}`.toLowerCase()
      return words.every((word) => text.includes(word))
    })
  })
  const found = $derived(own && query.trim() ? [own(query.trim()), ...matching] : matching)
  const known = $derived(Array.isArray(options) ? options : fetched && fetched.about === about ? fetched.options : [])
  const chosen = $derived(known.find((option) => option.value === value))
  /** The last pick, and the text from before it: until there is a new one, that belongs to another value. */
  let picked = $state.raw<{ option: Choice; text: string | undefined }>()
  const name = $derived.by(() => {
    if (Array.isArray(options)) return chosen?.label ?? text
    if (picked?.option.value === value && picked.text === text) return picked.option.label
    return text ?? chosen?.label
  })
  const shown = $derived(mixed ? t('KIT_Multiple_Values') : (name ?? value) || placeholder)
  const longest = $derived(all.reduce((most, option) => Math.max(most, option.label.length), 0))

  // To run only when one is new, not each time the parent gives the same ones
  const given = $derived(JSON.stringify([text, about]))
  $effect(() => {
    void given
    picked = undefined
  })

  $effect(() => {
    // It belongs to the value and the object it was about
    void [value, about]
    problem = undefined
  })

  async function show(first = '') {
    if (disabled || open) return
    held = $state.snapshot(target) as T
    query = filter ? first : ''
    open = true
    if (typeof options === 'function') {
      const mine = ++round
      const asked = about
      loading = true
      try {
        const answer = await options()
        if (mine !== round) return
        fetched = { about: asked, options: answer }
      } catch (error) {
        if (mine !== round) return
        loading = open = false
        problem = ApiError.from(error).message
        return
      }
      loading = false
      if (!open) return
    }
    at = Math.max(
      0,
      found.findIndex((option) => option.value === value),
    )
    await tick()
    ;(search ?? box)?.focus()
    // After the rows were measured
    requestAnimationFrame(() => rows?.scrollTo(at))
    if (!filter && first) letter(first)
  }

  async function pick(option: Choice | undefined) {
    if (!option) return
    open = false
    problem = undefined
    if (option.value === value && !mixed) return
    const [before, asked] = [value, JSON.stringify(held)]
    picked = { option, text }
    try {
      await onselect?.(option.value, held)
    } catch (error) {
      // It shows something else by now, so the failure goes to the window's unhandledrejection
      if (gone || value !== before || about !== asked) throw error
      problem = ApiError.from(error).message
    }
  }

  function move(to: number) {
    at = Math.max(0, Math.min(to, found.length - 1))
    rows?.scrollTo(at)
  }

  let typed = ''
  let typedAt = 0
  function letter(key: string) {
    const now = performance.now()
    typed = now - typedAt < 800 && typed !== key ? typed + key : key
    typedAt = now
    const from = typed.length === 1 ? at + 1 : at
    const order = [...found.keys()].map((step) => (from + step) % found.length)
    const next = order.find((index) => found[index]!.label.toLowerCase().startsWith(typed.toLowerCase()))
    if (next !== undefined) move(next)
  }

  function key(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) return
    const page = rows?.pageSize() ?? 1
    if (event.key === 'ArrowDown') move(at + 1)
    else if (event.key === 'ArrowUp') move(at - 1)
    else if (event.key === 'PageDown') move(at + page)
    else if (event.key === 'PageUp') move(at - page)
    else if (event.key === 'Home' && !filter) move(0)
    else if (event.key === 'End' && !filter) move(found.length - 1)
    else if (event.key === 'Enter' || (event.key === ' ' && !filter)) void pick(found[at])
    else if (event.key === 'Tab') return void (open = false)
    else if (!filter && event.key.length === 1 && !event.ctrlKey && !event.altKey && !event.metaKey) letter(event.key)
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  function buttonKey(event: KeyboardEvent) {
    if (open) return
    const letter = event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.altKey && !event.metaKey
    if (!letter && event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    event.preventDefault()
    event.stopPropagation()
    void show(letter ? event.key : '')
  }
</script>

{#snippet option(index: number)}
  {const option = $derived(found[index])}
  {#if option}
    <!-- The keys are handled where the focus is -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      id="{id}-{index}"
      class={['option', { at: index === at }]}
      role="option"
      aria-selected={option.value === value && !mixed}
      aria-setsize={found.length}
      aria-posinset={index + 1}
      onpointermove={() => (at = index)}
      onclick={() => void pick(option)}
    >
      <span class="tick">
        {#if option.value === value && !mixed}<Icon name="Check" />{/if}
      </span>
      <span class="kit-cut">{option.label}</span>
    </div>
  {/if}
{/snippet}

<span class="combo">
  <Button
    bind:element={button}
    class="kit-combo"
    {disabled}
    {tip}
    role="combobox"
    aria-label={label && `${label}: ${shown}`}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={open ? id : undefined}
    aria-invalid={(problem ?? error) ? 'true' : undefined}
    data-tone={tone}
    onclick={() => (open ? (open = false) : void show())}
    onkeydown={buttonKey}
  >
    <span class="shown">
      <span class={['kit-cut', { none: mixed || !shown }]}>{shown}</span><Icon name="CaretDown" />
    </span>
  </Button>
  {#if problem ?? error}<span class="kit-message" role="alert">{problem ?? error}</span>{/if}
</span>

<Popup bind:open anchor={button} match>
  <div
    class="box"
    style:width="min(40rem, max(100%, {longest * 0.95}ch + 4rem))"
    bind:this={box}
    tabindex="-1"
    onkeydown={key}
    role="presentation"
  >
    {#if filter}
      <input
        type="text"
        class="kit-input"
        autocomplete="off"
        spellcheck="false"
        role="combobox"
        aria-expanded="true"
        aria-controls={id}
        aria-activedescendant={found.length ? `${id}-${at}` : undefined}
        aria-label={t('KIT_Search')}
        placeholder={t('KIT_Search')}
        bind:this={search}
        value={query}
        oninput={(event) => {
          query = event.currentTarget.value
          // Enter takes an option before the text itself
          at = found.length > matching.length && matching.length ? 1 : 0
          rows?.scrollToTop()
        }}
      />
    {/if}
    {#if found.length}
      <div class="rows" style:height="calc({Math.min(found.length, 14)} * var(--kit-row))">
        <Rows bind:this={rows} {id} count={found.length} row={option} role="listbox" aria-label={label} />
      </div>
    {:else}
      <div class="nothing">{!loading ? t('KIT_No_Matches') : t('KIT_Loading')}</div>
    {/if}
    {#if note}<div class="nothing">{note}</div>{/if}
  </div>
</Popup>

<style>
  .combo {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .combo :global(.kit-combo) {
    width: 100%;
    padding: 0 0.3rem 0 0.4rem;
    background: var(--ImGui_Input_Background);
  }

  .combo :global(.kit-combo:hover) {
    background: var(--ImGui_Input_Background_Hover);
  }

  .combo :global(.kit-combo[data-tone='conflict']) {
    background: var(--ImGui_Input_Conflict_Background);
  }
  .combo :global(.kit-combo[data-tone='vanilla']) {
    background: var(--ImGui_Input_Vanilla_Background);
  }
  .combo :global(.kit-combo[data-tone='default']) {
    background: var(--ImGui_Input_Default_Background);
  }
  .combo :global(.kit-combo[data-tone='aux-vanilla']) {
    background: var(--ImGui_Input_AuxVanilla_Background);
  }
  .combo :global(.kit-combo[data-tone='compare']) {
    background: var(--ImGui_Input_DiffCompare_Background);
  }
  .combo :global(.kit-combo[data-tone='multiple']) {
    background: linear-gradient(var(--ImGui_MultipleInput_Background) 0 0), var(--ImGui_Input_Background);
  }

  .combo :global(.kit-combo > .kit-cut) {
    flex: 1;
  }

  .shown {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    text-align: start;
  }

  .none {
    color: var(--kit-muted);
  }

  .box {
    display: flex;
    flex-direction: column;
    outline: none;
  }

  .rows {
    display: grid;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    height: 100%;
    padding: 0 0.5rem 0 0.3rem;
  }

  .tick {
    flex: none;
    width: 1.1rem;
  }

  .at {
    background: var(--ImGui_Selection);
  }

  .nothing {
    padding: 0.4rem 0.6rem;
    color: var(--kit-muted);
  }
</style>
