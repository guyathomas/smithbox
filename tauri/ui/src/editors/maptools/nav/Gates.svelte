<script lang="ts">
  import { Button, Checkbox, Combo, RangeField, Section, TextField } from '$lib/kit'
  import type { GateAction } from '../../../bindings/ed-maptools/nav'
  import { c, tip, point, type Panel } from './state.svelte'
  import { parseCost } from './values'

  const { page, send, update }: Panel = $props()
  const gates = $derived(page.gates!)
  const selection = $derived(gates.selection)
  const entry = $derived(selection?.entry)
  const item = $derived(entry === undefined ? null : page.items[entry])
  const rows = $derived(gates.rows)
  const limit = $derived(page.roster && Number.isSafeInteger(page.roster.maxGates) ? page.roster.maxGates : '-')
  let join = $state(5)
  let target = $state<number>()
  let showList = $state(true)
  let showCosts = $state(true)
  const add = $derived(gates.neighbours.find((n) => n === target) ?? gates.neighbours[0])
  const eligible = $derived(
    page.items.filter(
      (i) =>
        i.oSet === page.display.oSet &&
        (page.display.only === null || i.model === page.items[page.display.only]?.model),
    ),
  )
  const commands = (edit: GateAction) => send({ kind: 'Gate', edit })
  const choose = (owner: number, gate: number | null) => commands({ kind: 'Choose', selection: { entry: owner, gate } })
  function neighbour(i: number) {
    const e = page.items[i]!
    return c('Gates_Neighbour', i, e.label, e.gates, limit)
  }
  function commit(text: string, target: { version: number; a: number; b: number }) {
    const { version, a, b } = target
    if (page.version !== version) return
    const metres = parseCost(text)
    if (metres === undefined) throw new Error(c('Gates_Cost_TT', a, b))
    if (metres !== (rows[a]?.costs[b] ?? null)) return commands({ kind: 'Cost', a, b, metres })
  }
  // Sekiro has variable size cost tables. Keep an unusually large graph editable
  // one row at a time without constructing an unbounded matrix of inputs.
  let row = $state(0)
  const current = $derived(Math.min(row, rows.length - 1))
</script>

<Section title={c('Gates_Pick_Header')} tip={tip('Gates_Pick_Header')}>
  <Checkbox
    checked={page.display.mode === 'Gates'}
    tip={tip('Gates_Mode')}
    onchange={(v) => update({ mode: v ? 'Gates' : 'Off', shown: v || page.display.shown })}
  >
    {c('Gates_Mode')}
  </Checkbox>
  <Combo
    label={c('Gates_Navmesh_Header')}
    value={String(entry ?? '')}
    options={eligible.map((i) => ({ value: String(i.entry), label: neighbour(i.entry) }))}
    onselect={(v) => choose(Number(v), null)}
  />
</Section>
<Section title={c('Gates_Navmesh_Header')} tip={tip('Gates_Navmesh_Header')}>
  {#if item}
    <p>{c('Gates_Navmesh', item.nameId, item.model, item.label, item.gates, limit)}</p>
    <div class="actions">
      <Button tip={tip('Gates_Rebuild_One')} onclick={() => commands({ kind: 'Rebuild', all: false, join })}>
        {c('Gates_Rebuild_One')}
      </Button>
      <Button tip={tip('Gates_Recompute')} onclick={() => commands({ kind: 'Recompute' })}>
        {c('Gates_Recompute')}
      </Button>
    </div>
  {:else}
    <p>{c('Gates_None')}</p>
  {/if}
</Section>
{#if item}
  <Section title={c('Gates_List_Header')} tip={tip('Gates_List_Header')} bind:open={showList}>
    {#if !rows.length}
      <p>{c('Gates_List_Empty')}</p>
    {:else if showList}
      <div class="items">
        <table>
          <thead>
            <tr>
              {#each ['Gate', 'Leads_To', 'Status'] as name}<th>{c('Gates_Column_' + name)}</th>{/each}<th></th>
            </tr>
          </thead>
          <tbody>
            {#each rows as gate, i (i)}
              {const on = $derived(selection?.gate === i)}
              {const other = $derived(page.items[gate.target])}
              <tr class={{ selected: on }}>
                <td>
                  <Button
                    plain
                    primary={on}
                    tip={tip('Gates_Select')}
                    onclick={() => choose(item!.entry, on ? null : i)}
                  >
                    {i}
                  </Button>
                </td>
                <td>
                  {other
                    ? c(
                        gate.partner < 0 ? 'Gates_Leads_To_Unpaired' : 'Gates_Leads_To',
                        gate.target,
                        other.label,
                        gate.partner,
                      )
                    : c('Gates_Leads_Nowhere', gate.target)}
                </td>
                <td
                  class={{ warn: gate.status === 'Broken' || gate.status === 'Unpaired' }}
                  title={tip('Gates_Status_' + gate.status)}
                >
                  {c('Gates_Status_' + gate.status)}
                </td>
                <td>
                  <Button plain tip={tip('Gates_Remove')} onclick={() => commands({ kind: 'Remove', gate: i })}>
                    {c('Gates_Remove')}
                  </Button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if selection?.gate != null}
        <p>{c('Gates_Selected', selection.gate, point(rows[selection.gate]!.position))}</p>
      {/if}
    {/if}
  </Section>
  {#if rows.length > 1}
    <Section title={c('Gates_Costs_Header')} tip={tip('Gates_Costs_Header')} bind:open={showCosts}>
      {#if showCosts}
        {#if !page.roster?.costs}<p>{c('Gates_Costs_Not_Stored')}</p>{/if}
        {#if rows.length > 32}
          <RangeField
            value={current}
            label={c('Gates_Column_Gate')}
            range={{ min: 0, max: rows.length - 1, perUnit: 1 }}
            onchange={(v) => (row = v)}
          />
        {/if}
        <div class="items">
          <table>
            <thead>
              <tr>
                <th>m</th>{#each rows as _, j (j)}<th>{j}</th>{/each}
              </tr>
            </thead>
            <tbody>
              {#each rows as gate, i (i)}
                {#if rows.length <= 32 || i === current}
                  <tr class={{ selected: selection?.gate === i }}>
                    <td>{i}</td>
                    {#each rows as _, j (j)}
                      <td>
                        {#if i === j}0
                        {:else}
                          <div class="cost">
                            <TextField
                              label={c('Gates_Cost_TT', i, j)}
                              title={c('Gates_Cost_TT', i, j)}
                              maxlength={16}
                              value={String(gate.costs[j] ?? '-')}
                              target={{ version: page.version, a: i, b: j }}
                              oncommit={commit}
                            />
                          </div>
                        {/if}
                      </td>
                    {/each}
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </Section>
  {/if}
  <Section title={c('Gates_Add_Header')} tip={tip('Gates_Add_Header')}>
    {#if add !== undefined}
      <Combo
        label={c('Gates_Add_Target_TT')}
        tip={tip('Gates_Add_Target')}
        options={gates.neighbours.map((i) => ({ value: String(i), label: neighbour(i) }))}
        value={String(add)}
        onselect={(v) => (target = Number(v))}
      />
      <Button
        disabled={item.gates >= page.roster!.maxGates}
        tip={tip('Gates_Add')}
        onclick={() => commands({ kind: 'Add', target: add! })}
      >
        {c('Gates_Add')}
      </Button>
    {:else}
      <p>{c('Gates_Add_No_Neighbours')}</p>
    {/if}
  </Section>
{/if}
<Section title={c('Gates_Rebuild_Header')} tip={tip('Gates_Rebuild_Header')}>
  <div class="line" title={tip('Gates_Join')}>
    <span>{c('Gates_Join')}</span>
    <RangeField
      label={c('Gates_Join')}
      range={{ min: 0.5, max: 20, perUnit: 10 }}
      bare
      value={join}
      onchange={(v) => (join = v)}
    />
    <span>m</span>
  </div>
  <Button tip={tip('Gates_Rebuild_All')} onclick={() => commands({ kind: 'Rebuild', all: true, join })}>
    {c('Gates_Rebuild_All')}
  </Button>
  {#if gates.unpaired || gates.broken}<p class="warn">{c('Gates_Problems', gates.unpaired, gates.broken)}</p>{/if}
</Section>

<style>
  .cost {
    width: 5rem;
  }
</style>
