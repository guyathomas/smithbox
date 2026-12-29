<script lang="ts">
  import { Button, Checkbox, ContextMenu, NumberField, TextField, t, tooltip, type MenuItem } from '$lib/kit'
  import type { Change, ListPage, Revision, Row } from '../../../bindings/ed-maptools/lists'
  import { copyText, run, useMaps } from '../../map/ui/shared.svelte'
  import { integer, l, select } from './actions'
  let {
    data,
    map,
    filtered,
    target,
    change,
  }: {
    data: ListPage
    map: string | null
    filtered: boolean
    target: Revision
    change: (at: Revision, change: Change) => Promise<void>
  } = $props()
  const { api } = useMaps()
  type Load = Extract<Row, { kind: 'Load' }>
  type Thread = Extract<Row, { kind: 'Threads' }>
  function line(item: Load, at: Revision, fields: Partial<Load>) {
    return change(at, { Line: { row: item.row, path: item.path, comment: item.comment, ...fields } })
  }
  async function thread(item: Thread, at: Revision, index: string, slot?: number) {
    const slots: [number, number, number] = [item.slots[0], item.slots[1], item.slots[2]]
    if (slot !== undefined) slots[slot] = integer(index, 0, [4, 5, 11][slot])
    return change(at, {
      Thread: { row: item.row, index: slot === undefined ? integer(index, 0, 1048575) : item.index, slots },
    })
  }

  function menu(item: Row): MenuItem[] {
    if (item.kind === 'Threads') return []
    // The file or map can refresh while the menu is open. Use the row and version that were clicked.
    const revision = target
    const row = item.row
    const owner = map
    const entries: MenuItem[] = []
    function action(key: string, edit: Change, disabled = false, danger = false) {
      entries.push({ label: t('MAPLST_' + key), disabled, danger, onselect: () => run(change(revision, edit)) })
    }
    if (item.kind === 'Entry') {
      entries.push({ label: t('MAPLST_Copy_Path'), onselect: () => copyText(item.path) })
    } else {
      if (item.kind === 'Load') {
        const path = data.default_path ?? ''
        action('Insert_Above', { AddLine: { at: row, value: path } }, filtered)
        action('Insert_Below', { AddLine: { at: row + 1, value: path } }, filtered)
        action('Insert_Comment_Below', { AddLine: { at: row + 1, value: '#' } }, filtered)
        action('Insert_Blank_Below', { AddLine: { at: row + 1, value: '' } }, filtered)
      } else if (owner) {
        action('Insert_Above', { AddToken: { at: row, map: owner, id: 0 } }, filtered)
        action('Insert_Below', { AddToken: { at: row + 1, map: owner, id: 0 } }, filtered)
      }
      entries.push('-')
      action('Duplicate', { Duplicate: { row, map: owner } })
      action('Move_Up', { Move: { row, map: owner, to: row - 1 } }, filtered || !row)
      action('Move_Down', { Move: { row, map: owner, to: row + 1 } }, filtered || row + 1 >= data.total)
      entries.push('-')
    }
    action('Delete', { Remove: { row, map: owner } }, false, true)
    return entries
  }
</script>

{#each data.rows as item (item.row)}
  <ContextMenu items={() => menu(item)} label={String(item.row)}>
    <div class="row">
      <div class="bar">
        <small>#{item.row}</small>
        {#if item.kind === 'Load' && item.enabled !== null}
          <Checkbox
            checked={item.enabled}
            onchange={(enabled) => run(change(target, { Enable: { row: item.row, enabled } }))}
          >
            {l('Enabled')}
          </Checkbox>
        {/if}
        {#if item.kind === 'Tokens' && map}
          <Button
            disabled={filtered}
            onclick={() => map && run(change(target, { AddToken: { at: item.row, map, id: 0 } }))}
          >
            {l('Above')}
          </Button>
          <Button
            disabled={filtered}
            onclick={() => map && run(change(target, { AddToken: { at: item.row + 1, map, id: 0 } }))}
          >
            {l('Below')}
          </Button>
        {/if}
        {#if item.kind === 'Load' || item.kind === 'Tokens'}
          {#if item.kind === 'Load'}
            <Button
              disabled={filtered}
              onclick={() => run(change(target, { AddLine: { at: item.row, value: data.default_path ?? '' } }))}
            >
              {l('Above')}
            </Button>
            <Button
              disabled={filtered}
              onclick={() => run(change(target, { AddLine: { at: item.row + 1, value: data.default_path ?? '' } }))}
            >
              {l('Below')}
            </Button>
          {/if}
          <Button
            tip={l('Up')}
            disabled={!item.row || filtered}
            onclick={() => run(change(target, { Move: { row: item.row, to: item.row - 1, map } }))}
          >
            ↑
          </Button>
          <Button
            tip={l('Down')}
            disabled={item.row + 1 >= data.total || filtered}
            onclick={() => run(change(target, { Move: { row: item.row, to: item.row + 1, map } }))}
          >
            ↓
          </Button>
          <Button onclick={() => run(change(target, { Duplicate: { row: item.row, map } }))}>{l('Duplicate')}</Button>
        {/if}
        {#if item.kind !== 'Threads'}
          <Button onclick={() => run(change(target, { Remove: { row: item.row, map } }))}>{l('Remove')}</Button>
        {:else}<small>{item.map}</small>{/if}
      </div>
      {#if item.kind === 'Load'}
        {#if item.enabled === false}
          <TextField label={l('Path')} value="" placeholder={item.comment} disabled />
        {:else}
          {#if item.enabled || !item.comment}
            <TextField
              label={l('Path')}
              value={item.path}
              placeholder={l('Path')}
              target={{ item, at: target }}
              oncommit={(path, t) => line(t.item, t.at, { path })}
            />
          {/if}
          <TextField
            label={l('Note')}
            value={item.comment}
            placeholder={l('Note')}
            target={{ item, at: target }}
            oncommit={(comment, t) => line(t.item, t.at, { comment })}
          />
        {/if}
      {:else if item.kind === 'Entry'}
        {const bits = $derived(BigInt.asUintN(64, BigInt(item.value)).toString(16).toUpperCase().padStart(16, '0'))}
        <code>{item.path}</code>
        <div class="bar">
          <small {@attach tooltip(t('MAPLST_Hash_TT', bits))}>
            {t('MAPLST_Column_Hash')} <code>{bits.slice(-8)}</code>
          </small>
          <small>{item.value === '0' ? l('EmptyHash') : item.value}</small>
        </div>
        {#if item.source}<small>{l('Copied', item.source)}</small>
        {:else if item.blank}<small>{l('BlankAdded')}</small>{/if}
      {:else if item.kind === 'Tokens' && map}
        <small>{item.name ?? l(item.param_loaded ? 'NoRow' : 'NoParam')}</small>
        <NumberField
          label={l('Token')}
          value={String(item.id)}
          target={{ row: item.row, map, at: target }}
          oncommit={async (v, t) => change(t.at, { Token: { row: t.row, map: t.map, id: integer(v) } })}
        />
        {#if item.expected !== null && item.expected !== item.id}<small>{l('Expected', item.expected)}</small>{/if}
      {:else if item.kind === 'Threads'}
        <div class="slots">
          <label>
            {l('Index')}<NumberField
              label={l('Index')}
              value={String(item.index)}
              target={{ item, at: target }}
              oncommit={(v, t) => thread(t.item, t.at, v)}
            />
          </label>
          {#each [5, 6, 12] as n, i (n)}
            <label>
              {l('Slot', n)}<NumberField
                label={l('Slot', n)}
                value={String(item.slots[i])}
                target={{ item, at: target, i }}
                oncommit={(v, t) => thread(t.item, t.at, v, t.i)}
              />
            </label>
          {/each}
        </div>
      {/if}
      {#if (item.kind === 'Tokens' || item.kind === 'Threads') && item.enemy}
        <Button onclick={() => item.enemy && run(select(api, item.enemy))}>{item.enemy.name}</Button>
      {:else if item.kind === 'Tokens' && data.maps.find((m) => m.map === map)?.loaded != null}
        <small class="warning" {@attach tooltip(t('MAPLST_No_Enemy_TT'))}>{t('MAPLST_No_Enemy')}</small>
      {/if}
    </div>
  </ContextMenu>
{/each}

<style>
  .row {
    display: grid;
    gap: 4px;
    min-width: 0;
    border-top: 1px solid var(--kit-line);
    padding: 6px 1px;
  }
  .bar {
    display: flex;
    gap: 3px;
    flex-wrap: wrap;
    align-items: center;
  }
  .warning {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
  .slots {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(4.5rem, 1fr));
    gap: 3px;
  }
  small,
  label {
    color: var(--kit-muted);
  }
  label {
    display: grid;
    gap: 3px;
  }
  code,
  small {
    overflow-wrap: anywhere;
  }
</style>
