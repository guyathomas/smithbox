<!-- A value that can't be edited: of a column to compare with, or a field that is only for reading. -->
<script lang="ts">
  import type { Cell, PropertyRow } from '$lib/api'
  import { t } from '$lib/kit'
  import type { GridEdits } from './grid.svelte'

  let { row, cell, source, grid }: { row: PropertyRow; cell: Cell; source: string; grid: GridEdits } = $props()

  const widget = $derived(row.widget)
  const options = $derived(widget.kind === 'Enum' ? widget.options : undefined)
  const name = $derived(options && 'Named' in options ? options.Named : undefined)
  $effect(() => {
    if (name) grid.want(source, name)
  })
  const text = $derived.by(() => {
    if (cell.mixed) return t('KIT_Multiple_Values')
    const text = cell.text.join(', ')
    const choices = options && 'Inline' in options ? options.Inline : name && grid.named(source, name)
    const label = choices ? choices.find(({ value }) => value === text)?.label : undefined
    // The number stays, unless the label has it
    return label === undefined ? text : label.includes(text) ? label : `${text} ${label}`
  })
  const color = $derived.by(() => {
    if (widget.kind !== 'Color' || !cell.text.length) return undefined
    const part = (at: number) => (Number(cell.text[at] ?? widget.max) / widget.max) * 100 || 0
    return `rgb(${part(0)}% ${part(1)}% ${part(2)}% / ${part(3)}%)`
  })
</script>

{#if cell.text.length}
  {#if color}<span class="color" style:background={color}></span>{/if}
  <span class={['shown', { muted: cell.mixed, bytes: widget.kind === 'Bytes' }]}>{text}</span>
{/if}

<style>
  .shown {
    flex: 1;
    min-width: 0;
    /* An empty text has no line */
    min-height: var(--kit-control);
    max-height: 9rem;
    padding: 0.15rem 0.4rem;
    border: 1px solid var(--kit-line);
    background: var(--props-back);
    overflow: hidden auto;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }

  .muted {
    color: var(--kit-muted);
  }

  .bytes {
    font-family: var(--kit-mono);
  }

  .color {
    flex: none;
    width: 1.2rem;
    height: var(--kit-control);
    border: 1px solid var(--kit-line);
  }
</style>
