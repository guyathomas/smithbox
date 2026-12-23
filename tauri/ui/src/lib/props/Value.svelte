<!-- The field for one value, by its widget. Each keeps the `place` it had when an edit began. -->
<script lang="ts">
  import type { Cell, PropertyRow } from '$lib/api'
  import {
    Checkbox,
    ColorField,
    Combo,
    IconButton,
    NumberField,
    Popup,
    TextArea,
    TextField,
    t,
    type Color,
    type Tone,
  } from '$lib/kit'
  import type { GridEdits, Texts } from './grid.svelte'
  import Part from './Part.svelte'
  import type { Place } from './parts'

  interface Props {
    row: PropertyRow
    cell: Cell
    place: Place
    grid: GridEdits
  }

  let { row, cell, place, grid }: Props = $props()

  const widget = $derived(row.widget)
  const text = $derived(cell.mixed ? cell.text.map(() => '') : cell.text)
  const one = $derived(text[0] ?? '')
  const problem = $derived(grid.problems[row.path])
  const tone: Tone | undefined = $derived(place.target.objects.length > 1 ? 'multiple' : undefined)
  const source = $derived(place.target.source)

  const set = (text: string, place: Place) => grid.edit([text], place)
  const only = (at: number, text: string, count: number): Texts =>
    Array.from({ length: count }, (_, index) => (index === at ? text : null))

  const options = $derived(widget.kind === 'Enum' || widget.kind === 'Flags' ? widget.options : undefined)
  const name = $derived(options && 'Named' in options ? options.Named : undefined)
  const choices = $derived(
    options && 'Inline' in options ? options.Inline : name ? grid.named(source, name) : undefined,
  )
  $effect(() => {
    if (name) grid.want(source, name)
  })

  const NUMBER = /^-?\d+$/
  /** A number that has names may also have none, so it can be typed too. An option that isn't a number says nothing: one that
      was just added has no value yet. */
  const isNumber = $derived.by(() => {
    const value = cell.text[0]?.trim()
    return value ? Number.isFinite(Number(value)) : !!choices?.some(({ value }) => NUMBER.test(value))
  })

  // Flags. Several quick clicks add up, whatever Rust has answered by then
  let open = $state(false)
  let button = $state<HTMLButtonElement>()
  let sent = $state.raw<{ value: string; path: string }>()
  const flags = $derived(sent?.path === JSON.stringify(place) ? sent.value : one)
  const bits = $derived(NUMBER.test(flags) ? BigInt(flags) : undefined)

  async function flip(mask: string, on: boolean) {
    if (bits === undefined) return
    const value = String(on ? bits | BigInt(mask) : bits & ~BigInt(mask))
    const mine = (sent = { value, path: JSON.stringify(place) })
    const worked = await grid.attempt(place, () => set(value, place))
    if (worked) await new Promise((resolve) => setTimeout(resolve, 300))
    if (sent === mine) sent = undefined
  }

  // Colours. The swatch has parts from 0 to 1. A part that wasn't changed isn't sent, or it would be rounded
  type ColorPlace = Place & { start: string[] }
  const max = $derived(widget.kind === 'Color' ? widget.max : 1)
  const color = $derived.by((): Color => {
    const part = (at: number) => Number(cell.text[at] ?? max) / max || 0
    return { r: part(0), g: part(1), b: part(2), a: part(3) }
  })
  function colorTexts({ r, g, b, a }: Color, start: string[]): Texts {
    const print = (part: number) => (max > 1 ? String(Math.round(part * max)) : String(Number((part * max).toFixed(4))))
    return [r, g, b, a].slice(0, start.length).map((part, at) => {
      const before = Number(start[at])
      return !cell.mixed && print(part) === print(before / max) ? null : print(part)
    })
  }
  const labels = $derived(
    widget.kind === 'Vector'
      ? widget.labels
      : widget.kind === 'Color'
        ? ['R', 'G', 'B', 'A'].slice(0, text.length)
        : [],
  )
</script>

{#snippet parts(step: boolean)}
  {#each text as part, at (at)}
    <label class="part">
      <span class="axis">{labels[at] ?? at}</span>
      <NumberField
        value={part}
        target={{ ...place, count: text.length }}
        label="{row.label} {labels[at] ?? at}"
        mixed={cell.mixed}
        {tone}
        error={at === 0 ? problem : undefined}
        oncommit={(text, place) => grid.edit(only(at, text, place.count), place)}
        onstep={step ? (steps, place, phase) => grid.step(steps, place, at, phase) : undefined}
      />
    </label>
  {/each}
{/snippet}

{#if widget.kind === 'Text'}
  {#if widget.multiline}
    <TextArea
      value={one}
      target={place}
      label={row.label}
      mixed={cell.mixed}
      {tone}
      error={problem}
      rows={Math.min(8, Math.max(2, one.split('\n').length))}
      oncommit={set}
    />
  {:else}
    <TextField value={one} target={place} label={row.label} mixed={cell.mixed} {tone} error={problem} oncommit={set} />
  {/if}
{:else if widget.kind === 'Number'}
  <NumberField
    value={one}
    target={place}
    label={row.label}
    mixed={cell.mixed}
    {tone}
    error={problem}
    oncommit={set}
    onstep={widget.step === null ? undefined : (steps, place, phase) => grid.step(steps, place, 0, phase)}
  />
{:else if widget.kind === 'Bool'}
  <span class="column">
    <Checkbox
      checked={one.toLowerCase() === 'true'}
      mixed={cell.mixed}
      target={place}
      label={row.label}
      onchange={(checked, place) => grid.attempt(place, () => set(checked ? 'True' : 'False', place))}
    />
    {#if problem}<span class="kit-message" role="alert">{problem}</span>{/if}
  </span>
{:else if widget.kind === 'Enum'}
  {#if isNumber}
    <span class="typed">
      <NumberField
        value={one}
        target={place}
        label={row.label}
        mixed={cell.mixed}
        {tone}
        error={problem}
        oncommit={set}
      />
    </span>
  {/if}
  <Combo
    value={cell.text[0] ?? ''}
    options={name ? () => grid.fetch(source, name) : (choices ?? [])}
    text={choices?.find(({ value }) => value === cell.text[0])?.label ?? (isNumber ? ' ' : undefined)}
    target={place}
    label={row.label}
    mixed={cell.mixed}
    {tone}
    error={isNumber ? undefined : problem}
    onselect={set}
  />
{:else if widget.kind === 'Flags'}
  <NumberField
    value={flags}
    target={place}
    label={row.label}
    mixed={cell.mixed}
    {tone}
    error={problem}
    oncommit={set}
  />
  <IconButton
    icon="List"
    label={t('PROPS_Flags')}
    bind:element={button}
    disabled={cell.mixed ? t('PROPS_Flags_Mixed') : bits === undefined}
    aria-expanded={open}
    onclick={() => {
      if (name) grid.fetch(source, name).catch(() => {})
      open = !open
    }}
  />
  <Popup bind:open anchor={button} role="dialog" aria-label={row.label}>
    <div class="flags">
      {#each choices ?? [] as { value, label } (value)}
        {const mask = $derived(NUMBER.test(value) ? BigInt(value) : 0n)}
        {const some = $derived((bits ?? 0n) & mask)}
        <Checkbox
          checked={mask !== 0n && some === mask}
          mixed={some !== 0n && some !== mask}
          disabled={mask === 0n || bits === undefined}
          onchange={(checked) => flip(value, checked)}
        >
          {label}
        </Checkbox>
      {/each}
    </div>
  </Popup>
{:else if widget.kind === 'Vector'}
  <span class="parts">{@render parts(widget.step !== null)}</span>
{:else if widget.kind === 'Color'}
  <span class="parts">
    <ColorField
      value={color}
      alpha={widget.alpha}
      target={{ ...place, start: cell.text } as ColorPlace}
      label={row.label}
      oncommit={(color, place) => grid.attempt(place, () => grid.edit(colorTexts(color, place.start), place))}
      onlive={(color, place) => grid.attempt(place, () => grid.live(colorTexts(color, place.start), place))}
      oncancel={(place) => void grid.attempt(place, () => grid.cancel(place))}
    />
    {@render parts(false)}
  </span>
{:else if widget.kind === 'Bytes'}
  <TextField
    value={one}
    target={place}
    label={row.label}
    mixed={cell.mixed}
    {tone}
    error={problem}
    oncommit={set}
    style="font-family: var(--kit-mono)"
  />
{:else if widget.kind === 'Custom'}
  <Part name={widget.name} data={widget.data} {row} {cell} {place} {grid} />
{/if}

<style>
  .parts {
    display: flex;
    flex: 1;
    gap: 0.3rem;
    min-width: 0;
  }

  .part {
    display: flex;
    flex: 1 1 3rem;
    gap: 0.2rem;
    min-width: 0;
  }

  .axis {
    flex: none;
    line-height: var(--kit-control);
    color: var(--kit-muted);
    font-size: var(--kit-small);
  }

  .column {
    display: flex;
    flex-direction: column;
  }

  .typed {
    display: flex;
    flex: 0 0 30%;
    min-width: 0;
  }

  .flags {
    display: flex;
    flex-direction: column;
    max-height: 60vh;
    padding: 0.4rem 0.6rem;
    overflow: auto;
  }
</style>
