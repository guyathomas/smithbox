<script lang="ts">
  import { Button, NumberField, parse, Section } from '$lib/kit'
  import type { NvmAction } from '../../../bindings/ed-maptools/nav'
  import { c, point, tip, type Panel } from './state.svelte'
  import Point from './Point.svelte'
  const { page, send, update }: Panel = $props()
  const data = $derived(page.nvm)
  const pick = $derived(page.inspector?.pick)
  const node = $derived(data?.node)
  const room = $derived(data?.room)
  const mode = $derived(page.display.mode)
  const act = (edit: NvmAction) => send({ kind: 'Nvm', edit })
  function toggle(name: 'Node' | 'Connect' | 'Pick') {
    return update({ shown: true, mode: name === mode ? 'Off' : name })
  }
</script>

<Section title={c('Nvm_Graph_Actions_Header')} tip={tip('Nvm_Graph_Actions_Header')}>
  <div class="actions">
    <Button primary={mode === 'Pick'} tip={tip('Nvm_Pick')} onclick={() => toggle('Pick')}>
      {c('Nvm_Pick_' + (mode === 'Pick' ? 'Stop' : 'Start'))}
    </Button>
    <Button disabled={!data?.graph} primary={mode === 'Node'} tip={tip('Nvm_Node_Pick')} onclick={() => toggle('Node')}>
      {c('Nvm_Node_Pick_' + (mode === 'Node' ? 'Stop' : 'Start'))}
    </Button>
    <Button disabled={!node} primary={mode === 'Connect'} tip={tip('Nvm_Connect')} onclick={() => toggle('Connect')}>
      {c('Nvm_Connect_' + (mode === 'Connect' ? 'Stop' : 'Start'))}
    </Button>
    <Button
      disabled={page.summary.mcpRooms == null}
      tip={tip('Nvm_Refresh_Rooms')}
      onclick={() => act({ kind: 'Refresh' })}
    >
      {c('Nvm_Refresh_Rooms')}
    </Button>
  </div>
</Section>
<Section title={c('Nvm_Rooms_Header')} tip={tip('Nvm_Rooms_Header')}>
  {#if room && pick}
    <p>{c('Nvm_Room_Box', room.index, page.items[pick.face.entry]?.label, point(room.min), point(room.max))}</p>
    <p>{c('Nvm_Room_Connections', room.connections.join(', ') || '—')}</p>
  {:else}
    <p>{c('Nvm_Room_Pick')}</p>
  {/if}
  <Button disabled={!data?.graph || !room} tip={tip('Nvm_Room_Link')} onclick={() => act({ kind: 'LinkRoom' })}>
    {c('Nvm_Room_Link')}
  </Button>
</Section>
<Section title={c('Nvm_Nodes_Header')} tip={tip('Nvm_Nodes_Header')}>
  <div class="actions">
    <Button disabled={!pick || !data?.graph} tip={tip('Nvm_Node_Add')} onclick={() => act({ kind: 'AddNode' })}>
      {c('Nvm_Node_Add')}
    </Button>
    <Button disabled={!node} tip={tip('Nvm_Node_Remove')} onclick={() => act({ kind: 'DeleteNode' })}>
      {c('Nvm_Node_Remove')}
    </Button>
  </div>
  {#if node}
    <p class="accent">{c('Nvm_Node_Status', node.index, node.edges.length)}</p>
    <Point
      label={c('Nvm_Node_Header')}
      value={node.position}
      onchange={(position) => act({ kind: 'MoveNode', position })}
    />
    <div class="actions">
      <Button
        disabled={!pick}
        tip={tip('Nvm_Node_To_Picked')}
        onclick={() => pick && act({ kind: 'MoveNode', position: pick.point })}
      >
        {c('Nvm_Node_To_Picked')}
      </Button>
      <Button tip={tip('Nvm_Node_Frame')} onclick={() => node && act({ kind: 'Node', node: node.index, frame: true })}>
        {c('Nvm_Node_Frame')}
      </Button>
    </div>
    <p class="small">{c('Nvm_Node_Unknowns', ...node.unknowns)}</p>
    <p>
      {node.gates.length
        ? c('Nvm_Node_Gates', node.gates.map(([i, j]) => (page.items[i]?.label ?? i) + ' / ' + j).join(', '))
        : c('Nvm_Node_No_Gate')}
    </p>
  {:else}
    <p>{c('Nvm_Node_None')}</p>
  {/if}
</Section>
{#if node}
  <Section title={c('Nvm_Edges_Header')} tip={tip('Nvm_Edges_Header')}>
    {#if node.edges.length}
      <div class="items">
        <table>
          <thead>
            <tr>
              {#each ['Edge', 'Node', 'Room', 'Cost'] as key}<th>{c('Nvm_Edge_Column_' + key)}</th>{/each}<th></th>
            </tr>
          </thead>
          <tbody>
            {#each node.edges as edge (edge.index)}
              {const selected = $derived(data?.edge === edge.index)}
              {const title = $derived(c('Nvm_Edge_Cost_TT', edge.distance?.toFixed(3) ?? '—'))}
              <tr class={{ selected }}>
                <td>
                  <Button
                    plain
                    primary={selected}
                    tip={tip('Nvm_Edge_Select')}
                    onclick={() => act({ kind: 'Highlight', edge: selected ? null : edge.index })}
                  >
                    {edge.index}
                  </Button>
                </td>
                <td>
                  <Button
                    plain
                    disabled={edge.distance == null}
                    tip={tip('Nvm_Edge_Go')}
                    onclick={() => act({ kind: 'Node', node: edge.other, frame: false })}
                  >
                    {edge.other}
                  </Button>
                </td>
                <td>{edge.name ?? c('Nvm_Edge_Other_Map', edge.room, edge.map)}</td>
                <td>
                  <NumberField
                    label={title}
                    {title}
                    value={String(edge.cost ?? '—')}
                    target={edge.index}
                    oncommit={(v, i) => act({ kind: 'Cost', edge: i, cost: parse(v, { min: 0 }) })}
                  />
                </td>
                <td>
                  <Button
                    plain
                    tip={tip('Nvm_Edge_Remove')}
                    onclick={() => act({ kind: 'DeleteEdge', edge: edge.index })}
                  >
                    ×
                  </Button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <p>{c('Nvm_Edges_None')}</p>
    {/if}
  </Section>
{/if}
