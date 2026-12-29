<script lang="ts">
  import { Button, Checkbox, Section, Select, TextField } from '$lib/kit'
  import type { Edge, PaintOp } from '../../../bindings/ed-maptools/nav'
  import { c, tip, hex, parseHex, bitText, point, type Panel } from './state.svelte'
  import Flags from './Flags.svelte'

  const { page, send, update }: Panel = $props()
  const face = $derived(page.inspector)
  const item = $derived(face ? page.items[face.pick.face.entry] : null)
  const display = $derived(page.display)
  const ngp = $derived(page.game === 'Ngp')
  const nvm = $derived(page.game === 'Nvm')
  const prefix = $derived(page.game === 'Havok' ? '' : page.game + '_')
  const operations = $derived<(readonly [PaintOp, string])[]>(
    ngp
      ? [
          ['Level', 'Ngp_Paint_Level'],
          ['Type', 'Ngp_Paint_Type'],
          ['AddAttributes', 'Ngp_Paint_AddAttributes'],
          ['RemoveAttributes', 'Ngp_Paint_RemoveAttributes'],
          ['Set', 'Ngp_Paint_Flags'],
        ]
      : [
          ['Set', 'Paint_Set'],
          ['AddBits', 'Paint_Add'],
          ['RemoveBits', 'Paint_Remove'],
        ],
  )
  const ngpValues = $state<Record<string, number>>({
    Level: 7,
    Type: 0,
    AddAttributes: 0x100,
    RemoveAttributes: 0x100,
    Set: 7,
  })
  let expanded = $state(true)

  function switchOp(value: string) {
    if (ngp) ngpValues[display.paintOp] = display.paintValue
    return update({ paintOp: value as PaintOp, paintValue: ngp ? ngpValues[value]! : display.paintValue })
  }

  function edgeTarget(edge: Edge) {
    if (edge.target !== null) return c('Edge_To_Face', edge.target)
    const link = edge.connection
    if (!link) return c('Edge_Open')
    return link.map ? c('Edge_To_Nvc', link.id, link.face, link.map) : c('Edge_To_Navmesh', link.id, link.face)
  }
</script>

<Section title={c(prefix ? prefix + 'Flags_Actions_Header' : 'Pick_Header')} tip={tip('Pick_Header')}>
  <div class="actions">
    {#each ['Pick', 'Paint'] as mode}
      <Checkbox
        checked={display.mode === mode}
        tip={tip(mode + '_Mode')}
        onchange={(enabled) =>
          update({ mode: enabled ? (mode === 'Pick' ? 'Pick' : 'Paint') : 'Off', shown: enabled || display.shown })}
      >
        {prefix ? c(prefix + mode + (display.mode === mode ? '_Stop' : '_Start')) : c(mode + '_Mode')}
      </Checkbox>
    {/each}
  </div>
  {#if !display.shown}<p>{c('Pick_Needs_Overlay')}</p>{/if}
</Section>
<Section title={c(prefix + 'Paint_Header')} tip={tip(prefix + 'Paint_Header')}>
  <Select
    value={display.paintOp}
    label={c('Paint_Header')}
    options={operations.map(([value, key]) => ({ value, label: c(key) }))}
    onselect={switchOp}
  />
  <Flags {page} value={display.paintValue} op={display.paintOp} change={(paintValue) => update({ paintValue })} />
</Section>
<Section title={c(prefix ? prefix + 'Picked_Header' : 'Face_Header')} tip={tip('Face_Header')}>
  {#if face && item}
    <div class="line">
      <p>
        {page.game === 'Havok'
          ? c('Face_Navmesh', item.nameId, item.model, item.file)
          : c(prefix + 'Picked_Status', face.pick.face.face, item.label, item.entry)}
      </p>
      <Button plain onclick={() => send({ kind: 'Inspect', face: face!.pick.face, frame: true })}>
        {c('Issue_Go_To_TT')}
      </Button>
    </div>
    {#if page.game === 'Havok'}
      <p>
        {c(
          'Face_Index',
          face.pick.face.face,
          item.faces,
          face.edges.filter((e) => !e.user).length,
          face.edges[0]?.index ?? '-',
        )}
      </p>
    {:else}
      <p>{c(prefix + 'Picked_Vertices', ...face.indices)}</p>
      {#if nvm}
        <p>{c('Nvm_Picked_Neighbours', ...face.neighbours)}</p>
        <p>{c('Nvm_Picked_Obstacles', face.obstacles)}</p>
        <p>{c('Nvm_Picked_Entities', face.entities.join(', ') || '-')}</p>
      {/if}
    {/if}
    <p>{c('Face_Point', point(face.pick.point))}</p>
    {#if face.data !== null}
      {#if page.game === 'Havok'}
        <p>{c('Face_Data', hex(face.data), bitText(face.data, page.faceBits))}</p>
        <TextField
          value={hex(face.data)}
          label={c('Face_Data_Edit_TT')}
          target={face.pick.face}
          oncommit={(v, target) => send({ kind: 'Paint', op: 'Set', faces: [target], value: parseHex(v) })}
        />
      {:else}
        <Flags
          {page}
          value={face.data}
          change={(value) => send({ kind: 'Paint', op: 'Set', faces: [face!.pick.face], value })}
        />
      {/if}
    {/if}
  {:else}
    <p>{c(prefix ? prefix + 'Picked_None' : 'Face_None')}</p>
  {/if}
</Section>
{#if face?.edges.length}
  <Section title={c('Face_Header')} bind:open={expanded}>
    {#if expanded}
      {#each face.edges as edge (edge.index)}
        <div class="line">
          <p>{c(edge.user ? 'Edge_User' : 'Edge', edge.index, edge.flags, hex(edge.data ?? 0), edgeTarget(edge))}</p>
          {#if edge.target !== null || edge.connection?.entry != null}
            <Button
              plain
              onclick={() =>
                send({
                  kind: 'Inspect',
                  face: {
                    entry: edge.connection?.entry ?? face!.pick.face.entry,
                    face: edge.target ?? edge.connection!.face,
                  },
                  frame: true,
                })}
            >
              →
            </Button>
          {/if}
        </div>
        {#if edge.user}
          <div class="line">
            {#if edge.data !== null}
              <TextField
                value={hex(edge.data)}
                label={c('Edge_Data_Edit_TT')}
                target={edge.index}
                oncommit={(v, index) => send({ kind: 'Edge', index, value: parseHex(v), blocked: null })}
              />
            {/if}
            <Checkbox
              checked={edge.blocked}
              tip={tip('Edge_Blocked')}
              onchange={(blocked) => send({ kind: 'Edge', index: edge.index, blocked, value: null })}
            >
              {c('Edge_Blocked')}
            </Checkbox>
          </div>
          {#if edge.data}<p>{bitText(edge.data, page.edgeBits)}</p>{/if}
        {/if}
      {/each}
    {/if}
  </Section>
{/if}
