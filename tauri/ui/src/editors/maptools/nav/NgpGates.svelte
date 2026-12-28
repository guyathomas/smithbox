<script lang="ts">
  import { Button, Checkbox, Section } from '$lib/kit'
  import { c, hex, tip, type Panel } from './state.svelte'
  const { page, send, update }: Panel = $props()
  const data = $derived(page.ngp)
  const picked = $derived(page.inspector?.pick.face.entry)
  let only = $state(false)
  const rows = $derived(
    (data?.gates ?? [])
      .map((g, i) => ({ ...g, i }))
      .filter((g) => !only || picked == null || g.a === picked || g.b === picked),
  )
  const selected = $derived(data?.selected)
  const gate = $derived(selected == null ? null : data?.gates[selected])
  const picking = $derived(page.display.mode === 'NgpGate')
  function mesh(i: number) {
    const label = page.items[i]?.label
    return label ? i + ' ' + label : String(i)
  }
  function choose(gate: number | null, frame = false) {
    return send({ kind: 'Ngp', edit: { kind: 'Gate', gate, frame } })
  }
</script>

<Section title={c('Ngp_Gates_Header')} tip={tip('Ngp_Gates_Header')}>
  <Button
    primary={picking}
    tip={tip('Ngp_Gate_Pick')}
    onclick={() => update({ shown: true, mode: picking ? 'Off' : 'NgpGate' })}
  >
    {c('Ngp_Gate_Pick_' + (picking ? 'Stop' : 'Start'))}
  </Button>
  {#if !page.display.shown}<p class="small">{c('Overlay_Off')}</p>{/if}
  <p>{c('Ngp_Gates_Derived')}</p>
  <Checkbox checked={only} tip={tip('Ngp_Gates_Of_Picked')} onchange={(v) => (only = v)}>
    {c('Ngp_Gates_Of_Picked')}
  </Checkbox>
  <div class="items">
    {#each rows as row (row.i)}
      <Button
        plain
        primary={selected === row.i}
        tip={tip('Ngp_Gate_Row')}
        onclick={() => choose(selected === row.i ? null : row.i)}
      >
        {c('Ngp_Gate_Row', row.i, mesh(row.a), mesh(row.b), row.edges, row.links)}
      </Button>
    {:else}
      <p>{c('Ngp_Gates_None')}</p>
    {/each}
  </div>
</Section>
{#if selected != null && gate && data}
  <Section title={c('Ngp_Gate_Selected_Header')} tip={tip('Ngp_Gate_Selected_Header')}>
    <p class="accent">{c('Ngp_Gate_Status', selected)}</p>
    <p>{c('Ngp_Gate_Meshes', mesh(gate.a), mesh(gate.b), gate.edges)}</p>
    <p class="small">{c('Ngp_Gate_Id', hex(gate.id))}</p>
    <div class="actions">
      <Button tip={tip('Ngp_Gate_Frame')} onclick={() => selected != null && choose(selected, true)}>
        {c('Ngp_Gate_Frame')}
      </Button>
      <Button tip={tip('Ngp_Gate_Clear')} onclick={() => choose(null)}>×</Button>
    </div>
    <p>{c('Ngp_Gate_Links', gate.links)}</p>
    <div class="items">
      {#each data.links as [target, through]}
        <div class="line">
          <p>{c('Ngp_Gate_Link_Row', target, mesh(through))}</p>
          <Button disabled={!data.gates[target]} tip={tip('Ngp_Gate_Link_Go')} onclick={() => choose(target, true)}>
            {c('Ngp_Gate_Link_Go')}
          </Button>
        </div>
      {/each}
    </div>
  </Section>
{/if}
