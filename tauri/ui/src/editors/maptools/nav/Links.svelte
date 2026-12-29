<script lang="ts">
  import { Button, Checkbox, Section, TextField, RangeField } from '$lib/kit'
  import type { LinkOptions } from '../../../bindings/ed-maptools/nav'
  import { c, tip, hex, parseHex, bitText, type Panel } from './state.svelte'
  const { page, send, update }: Panel = $props()
  const mesh = $derived(page.roster?.meshLinks)
  const prefix = $derived(mesh ? 'Link_' : 'Setup_')
  const link = $derived(page.display.link)
  const active = $derived(page.display.mode === 'Links')
  const start = $derived(page.linkStart)
  const face = $derived(page.inspector)
  const file = $derived(face ? page.items[face.pick.face.entry]?.label : undefined)
  const edges = $derived(face?.edges.filter((e) => e.user) ?? [])
  const patch = (partial: Partial<LinkOptions>) => update({ link: { ...link, ...partial } })
</script>

<Section title={c(prefix + 'Header')} tip={tip(prefix + 'Header')}>
  <Checkbox
    checked={active}
    tip={tip(prefix + 'Mode')}
    onchange={(v) => update({ mode: v ? 'Links' : 'Off', shown: v || page.display.shown })}
  >
    {c('Link_Mode')}
  </Checkbox>
  <Checkbox checked={link.both} tip={tip(prefix + 'Both_Ways')} onchange={(both) => patch({ both })}>
    {c('Link_Both_Ways')}
  </Checkbox>
  {#if mesh}
    <TextField value={hex(link.data)} label={c('Link_Edge_Data_TT')} oncommit={(v) => patch({ data: parseHex(v) })} />
    <div class="fields">
      {#each page.edgeBits as [bit, name] (bit)}
        <Checkbox
          checked={!!(link.data & bit)}
          tip={tip('Bit_' + name)}
          onchange={(v) => patch({ data: (v ? link.data | bit : link.data & ~bit) >>> 0 })}
        >
          0x{hex(bit, 1)}
          {c('Bit_' + name)}
        </Checkbox>
      {/each}
    </div>
    <div class="line">
      <span>{c('Link_Clearance')}</span>
      <RangeField
        value={link.clearance}
        label={c('Link_Clearance')}
        range={{ min: 0, max: 254, perUnit: 1 }}
        bare
        onchange={(clearance) => patch({ clearance })}
      />
    </div>
  {/if}
  {#if active}
    {#if start}
      <p>{c(prefix + 'Pick_Target', start.face.face, file)}</p>
      <Button onclick={() => send({ kind: 'CancelLink' })}>{c('Link_Cancel')}</Button>
    {:else}
      <p>{c(prefix + 'Pick_Start')}</p>
    {/if}
  {/if}
</Section>
<Section title={c('Picked_Links_Header')} tip={tip('Picked_Links_Header')}>
  <Checkbox
    checked={page.display.mode === 'Pick'}
    tip={tip('Pick_Mode')}
    onchange={(v) => update({ mode: v ? 'Pick' : 'Off', shown: v || page.display.shown })}
  >
    {c('Pick_Mode')}
  </Checkbox>
  {#if face && mesh}
    <p>{c('Picked_Links_Face', face.pick.face.face, file, edges.length)}</p>
    {#each edges as edge (edge.index)}
      <div class="line">
        <p>
          {c(
            'Edge_User',
            edge.index,
            edge.flags,
            hex(edge.data ?? 0),
            edge.target !== null ? c('Edge_To_Face', edge.target) : c('Edge_Open'),
          )}
        </p>
        <Button tip={tip('Link_Remove')} onclick={() => send({ kind: 'RemoveLink', index: edge.index })}>
          {c('Link_Remove')}
        </Button>
      </div>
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
    {/each}
  {:else if face}
    <p>{c('Setup_Count', file, page.setups.length)}</p>
    {#each page.setups as setup, i (i)}
      <div class="line">
        <p>
          {c(
            setup.both ? 'Setup_Entry_Both' : 'Setup_Entry_One',
            i,
            setup.distance.toFixed(2),
            setup.drop.toFixed(2),
            c(setup.world ? 'Setup_World' : 'Setup_Local'),
          )}
        </p>
        <Button tip={tip('Setup_Remove')} onclick={() => send({ kind: 'RemoveLink', index: i })}>
          {c('Setup_Remove')}
        </Button>
      </div>
    {/each}
  {:else}
    <p>{c(mesh ? 'Face_None' : 'Setup_None_Picked')}</p>
  {/if}
</Section>
