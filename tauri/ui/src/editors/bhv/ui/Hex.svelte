<!-- The bytes of a record, 16 in a row or 8 where there is no space for that, and the ones at the cursor as numbers (`BhvDisplay.HexView`). Known fields have a colour,
     zeros are grey. The arrow keys move the cursor. -->
<script lang="ts" module>
  /** Where the cursor was in each kind of record, so that the same byte can be compared in several. */
  const cursors = new Map<string, number>()
</script>

<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { untrack } from 'svelte'
  import { t, TextField, tooltip } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import type { BhvHexKind } from '../../../bindings/ed-havok/bhv_ui'
  import type { HexData } from './shared.svelte'

  const { data }: PartProps = $props()
  const api = useProject()
  const { object, record, bytes, fields } = $derived(data as HexData)
  const all = $derived(bytes.match(/../g) ?? [])
  let width = $state(0)
  const columns = $derived(width < 440 ? 8 : 16)
  const rows = $derived(Array.from({ length: Math.ceil(all.length / columns) }, (_, row) => row * columns))
  const owners = $derived.by(() => {
    const owners: number[] = []
    fields.forEach(({ offset, size }, field) => {
      for (let at = offset; at < offset + size; at++) owners[at] = field
    })
    return owners
  })
  const hex = (at: number, digits = 2) => at.toString(16).toUpperCase().padStart(digits, '0')
  const tipOf = (at: number) => {
    const field = fields[owners[at] ?? -1]
    return field ? `0x${hex(at)}: ${field.label} (${field.type})` : `0x${hex(at)}`
  }

  let chosen = $state<number | undefined>(untrack(() => cursors.get(record)))
  const cursor = $derived(chosen !== undefined && chosen < all.length ? chosen : undefined)
  let table = $state<HTMLElement>()

  function choose(at: number | undefined) {
    chosen = at
    if (at === undefined) cursors.delete(record)
    else cursors.set(record, at)
  }
  const steps: Record<string, number> = $derived({
    ArrowLeft: -1,
    ArrowRight: 1,
    ArrowUp: -columns,
    ArrowDown: columns,
  })
  function key(event: KeyboardEvent) {
    const step = steps[event.key]
    if (step === undefined || event.ctrlKey || event.altKey || event.metaKey) return
    event.preventDefault()
    event.stopPropagation()
    const to = (cursor ?? -step) + step
    if (to < 0 || to >= all.length) return
    choose(to)
    table?.querySelector<HTMLElement>(`[data-at="${to}"]`)?.focus()
  }

  const values = resource(async () => {
    void bytes
    return cursor === undefined ? undefined : await api.call('bhv/hex', { object, record, offset: cursor })
  })
  const set = async (
    text: string,
    { kind, offset, ...of }: { object: number; record: HexData['record']; offset: number; kind: BhvHexKind },
  ) => {
    await api.call('bhv/hex/set', { at: { ...of, offset }, kind, text })
  }
  const names: Record<BhvHexKind, string> = { U8: 'u8', S8: 's8', S16: 's16', S32: 's32', F32: 'f32', Bytes: '' }
</script>

{#if !all.length}
  <span class="none">{t('BHV_Label_Empty_Blob')}</span>
{:else}
  <div class="hex" bind:clientWidth={width}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="rows" bind:this={table} onkeydown={key}>
      {#each rows as row (row)}
        <div class="row">
          <span class="offset">{hex(row, 4)}</span>
          {#each all.slice(row, row + columns) as byte, column (column)}
            {const at = $derived(row + column)}
            {const owner = $derived(owners[at])}
            <button
              type="button"
              data-at={at}
              tabindex={at === (cursor ?? 0) ? 0 : -1}
              class={[
                owner !== undefined ? (owner % 2 ? 'odd' : 'even') : byte === '00' && 'zero',
                column % 4 === 0 && 'gap',
              ]}
              aria-pressed={at === cursor}
              aria-label={`${tipOf(at)}: ${byte}`}
              onclick={() => choose(at === cursor ? undefined : at)}
              {@attach tooltip(tipOf(at))}
            >
              {byte}
            </button>
          {/each}
        </div>
      {/each}
    </div>
    {#if cursor === undefined}
      <span class="none">{t('BHV_Hex_Click_To_Edit')}</span>
    {:else if values.value}
      <div class="values">
        <span>{t('BHV_Hex_Offset')}</span>
        <span>{`0x${hex(cursor)} / 0x${hex(all.length)}`}</span>
        {#each values.value as { kind, text } (kind)}
          <span {@attach tooltip(kind === 'Bytes' ? t('BHV_Hex_Bytes_TT') : undefined)}>
            {names[kind] || t('BHV_Hex_Bytes')}
          </span>
          <TextField
            value={text}
            target={{ object, record, offset: cursor, kind }}
            oncommit={set}
            label={names[kind] || t('BHV_Hex_Bytes')}
          />
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .hex {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    width: 100%;
    min-width: 0;
    padding: 0.2rem 0;
  }

  .none,
  .offset {
    color: var(--kit-muted);
  }

  .rows {
    overflow-x: auto;
    font-family: var(--kit-mono);
  }

  .row {
    display: flex;
    width: max-content;
  }

  .offset {
    margin-right: 0.2rem;
  }

  button {
    padding: 0 0.12rem;
    border: 1px solid transparent;
    background: none;
    color: inherit;
    cursor: pointer;
    font: inherit;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  button[aria-pressed='true'] {
    border-color: currentcolor;
  }

  .gap {
    margin-left: 0.4rem;
  }

  .zero {
    color: var(--kit-faint);
  }

  /* As in C#: two colours by turns, so that neighbours differ */
  .even {
    color: #ffd959;
  }

  .odd {
    color: #73d9ff;
  }

  .values {
    display: grid;
    grid-template-columns: max-content minmax(0, 24rem);
    gap: 0.2rem 0.6rem;
    align-items: center;
  }
</style>
