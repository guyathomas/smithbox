<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { Checkbox } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { Page } from '../../../bindings/ed-maptools/display'
  import { has, l, labels, painted, type Send } from './actions'
  let { page, send, edit, busy }: { page: Page; send: Send; edit: boolean; busy: boolean } = $props()
  const settings = settingsOf(['MapEditor_DisplayGroups_Show_Unused'])
  const unused = $derived(settings.values.MapEditor_DisplayGroups_Show_Unused)
  const keys = $derived(labels(page))
  const rows = $derived(
    page.drawn.map((draw, i) => ({
      i,
      draw,
      ground: page.ground[i]!,
      selected: edit && page.columns.some((c) => c.bits[i]),
    })),
  )
  const used = $derived(rows.filter((r) => r.draw || r.ground).length)
  const visible = $derived(unused ? rows : rows.filter((r) => r.draw || r.ground || r.selected))
  const changes = new SvelteSet<number>()
  let stroke = $state.raw<{ column: number; enabled: boolean; page: Page }>()
  function checked(i: number, column: number): boolean | 'mixed' {
    if (stroke?.column === column && changes.has(i)) return stroke.enabled
    if (column === -1) return has(page.shown, i)
    const col = page.columns[column]!
    const n = col.bits[i]!
    return n === 0 ? false : n === col.total ? true : 'mixed'
  }
  function cancel() {
    changes.clear()
    stroke = undefined
  }
  function start(i: number, column: number) {
    if (busy) return
    cancel()
    stroke = { column, enabled: checked(i, column) !== true, page }
    changes.add(i)
  }
  function finish() {
    if (!stroke) return
    const { column, enabled, page: before } = stroke
    const bits = [...changes]
    cancel()
    if (before !== page || !bits.length) return
    if (column === -1) void send({ kind: 'Show', groups: painted(page.shown, bits, enabled) })
    else void send({ kind: 'Set', bits, column, enabled })
  }
</script>

<svelte:window onpointerup={finish} onpointercancel={cancel} onblur={cancel} />

{#snippet tick(i: number, column: number, name: string)}
  {const value = $derived(checked(i, column))}
  <button
    type="button"
    role="checkbox"
    aria-checked={value}
    aria-label={name + ' ' + i}
    class="tick"
    disabled={busy || (column >= 0 && !page.columns[column]!.total)}
    onpointerdown={(e) => {
      if (e.button === 0) start(i, column)
    }}
    onpointerenter={(e) => {
      if (stroke?.column === column && e.buttons === 1) changes.add(i)
    }}
    onclick={(e) => {
      if (!e.detail) {
        start(i, column)
        finish()
      }
    }}
  >
    {value === 'mixed' ? '−' : value ? '✓' : ''}
  </button>
{/snippet}
<div class="bar">
  <Checkbox
    checked={unused ?? false}
    disabled={unused === undefined}
    tip={l('Show_Unused_TT')}
    onchange={(v) => settings.set({ MapEditor_DisplayGroups_Show_Unused: v })}
  >
    {l('Show_Unused')}
  </Checkbox>
</div>
<p>{l('Status', used, rows.length, page.hidden, page.total, page.always)}</p>
{#if !visible.length}
  <p>{l(page.total ? 'Empty_No_Groups' : 'Empty_No_Maps')}</p>
{/if}
<div class="scroll" hidden={!visible.length}>
  <table>
    <thead>
      <tr>
        <th>{l('Column_Group')}</th><th>{l('Column_Shown')}</th><th>{l('Column_Drawn')}</th><th>
          {l('Column_Shown_By')}
        </th>
        {#if edit}{#each keys as key (key)}<th>{key}</th>{/each}{/if}
      </tr>
    </thead>
    <tbody>
      {#each visible as r (r.i)}
        <tr class={{ selected: !!r.selected }}>
          <th scope="row">{r.i}</th>
          <td>{@render tick(r.i, -1, l('Column_Shown'))}</td>
          <td>
            <button
              type="button"
              disabled={!r.draw || busy}
              aria-label={l('Column_Drawn') + ' ' + r.i}
              onclick={() => send({ kind: 'Members', bit: r.i, display: false })}
            >
              {r.draw || '–'}
            </button>
          </td>
          <td>
            <button
              type="button"
              disabled={!r.ground || busy}
              aria-label={l('Column_Shown_By') + ' ' + r.i}
              onclick={() => send({ kind: 'Members', bit: r.i, display: true })}
            >
              {r.ground || '–'}
            </button>
          </td>
          {#if edit}{#each keys as key, column (key)}<td>{@render tick(r.i, column, key)}</td>{/each}{/if}
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .bar {
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  p {
    margin: 0.4rem 0;
    color: var(--kit-muted);
  }
  .scroll {
    overflow: auto;
    max-height: 34rem;
    user-select: none;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    text-align: center;
    padding: 0.14rem 0.25rem;
    font-size: 0.92em;
  }
  thead {
    position: sticky;
    top: 0;
    background: var(--kit-bg, Canvas);
    z-index: 1;
  }
  tbody th {
    font-weight: 400;
  }
  tr:nth-child(2n) {
    background: color-mix(in srgb, currentColor 4%, transparent);
  }
  tr:hover,
  tr.selected {
    background: color-mix(in srgb, var(--kit-accent) 13%, transparent);
  }
  button {
    font: inherit;
    border: 0;
    cursor: pointer;
    color: var(--kit-accent);
    background: transparent;
    min-width: 1.4rem;
  }
  button:disabled {
    color: inherit;
    opacity: 0.45;
    cursor: default;
  }
  button:not(:disabled):hover {
    text-decoration: underline;
  }
  .tick {
    border: 1px solid var(--kit-muted);
    border-radius: 0.2rem;
    width: 1.2rem;
    min-width: 0;
    line-height: 1;
    height: 1.2rem;
    padding: 0;
    vertical-align: middle;
    color: inherit;
  }
  .tick[aria-checked='true'],
  .tick[aria-checked='mixed'] {
    background: color-mix(in srgb, var(--kit-accent) 38%, transparent);
    border-color: var(--kit-accent);
  }
</style>
