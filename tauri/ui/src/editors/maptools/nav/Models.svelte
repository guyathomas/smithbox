<script lang="ts">
  import { Button, IconButton, Section } from '$lib/kit'
  import { c, tip, modelId, stitchSearch, type Panel } from './state.svelte'
  import Target from './Target.svelte'
  import Generate from './Generate.svelte'
  import Point from './Point.svelte'
  const { page, send, onstitch }: Panel & { onstitch: () => void } = $props()
  const models = $derived(page.roster?.models ?? [])
  const pick = $derived(page.inspector?.pick.face.entry)
  const selected = $derived(
    models.find(
      (m) =>
        page.selected !== null &&
        (m.n === page.selected || m.o === page.selected || m.quarters.includes(page.selected)),
    ),
  )
  const n = $derived(selected && page.items[selected.n])
  const o = $derived(selected?.o != null ? page.items[selected.o] : null)
  const slots = $derived(models.filter((m) => m.slot).length)
  let offset = $state<[number, number, number]>([0, 0, 0])
  let expanded = $state(true)
  let duplicate = $state(true)
  let remove = $state(true)
  function select(entry: number, frame = false) {
    return send({ kind: 'Select', entry, frame })
  }
</script>

<Section title={c('Models_Header')} tip={tip('Models_Header')} bind:open={expanded}>
  <p>
    {c('Models_Counts', models.length, models.length - page.summary.placeholders, page.summary.placeholders, slots)}
  </p>
  <Button disabled={pick === undefined} tip={tip('Models_Select_Picked')} onclick={() => select(pick!)}>
    {c('Models_Select_Picked')}
  </Button>
  {#if expanded}
    <div class="items">
      <table>
        <thead>
          <tr>
            <th>{c('Models_Column_Model')}</th>
            <th>{c('Models_Column_N')}</th>
            {#if page.hasOSet}<th>{c('Models_Column_O')}</th>{/if}
            <th>{c('Models_Column_State')}</th>
          </tr>
        </thead>
        <tbody>
          {#each models as m (m.n)}
            <tr class={{ selected: selected === m }}>
              <td>
                <Button plain onclick={() => select(m.n)}>{modelId(m.id)}</Button>
                <IconButton
                  plain
                  icon="Crosshairs"
                  label={c('Issue_Go_To_TT')}
                  onclick={() => select(m.quarters[0] ?? m.n, true)}
                />
              </td>
              <td>{page.items[m.n]!.faces + m.quarters.reduce((n, i) => n + page.items[i]!.faces, 0)}</td>
              {#if page.hasOSet}<td>{m.o !== null ? page.items[m.o]?.faces : '-'}</td>{/if}
              <td>
                {c(
                  'Models_State_' +
                    (m.quarters.length ? 'Quarters' : m.slot ? 'Free' : m.placeholder ? 'Placeholder' : 'Mesh'),
                )}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if selected && n}
    <p>{o ? c('Models_Selected', selected.id, n.nameId, o.nameId) : c('Models_Selected_N', selected.id, n.nameId)}</p>
    <Button
      disabled={!!selected.quarters.length}
      onclick={async () => {
        if (await send({ kind: 'FindStitch', search: stitchSearch('Model') })) onstitch()
      }}
    >
      {c('Models_Stitch', selected.id)}
    </Button>
    <div class="actions">
      {#each [n.entry, ...selected.quarters, ...(o ? [o.entry] : [])] as entry (entry)}
        <Button onclick={() => select(entry, true)}>{page.items[entry]?.label}</Button>
      {/each}
    </div>
  {:else}
    <p>{c('Models_None_Selected')}</p>
  {/if}
</Section>
<Generate {page} {send} {selected} />
<Section title={c('Models_Duplicate_Header')} tip={tip('Models_Duplicate_Header')} bind:open={duplicate}>
  {#if duplicate}
    {#if selected?.removable}
      <Target {page} from={selected.id + 1}>
        {#snippet children(target)}
          <p>{c('Models_Offset_TT')}</p>
          <Point value={offset} label={c('Models_Offset_TT')} onchange={(v) => (offset = v)} />
          <Button
            primary
            disabled={!target}
            tip={tip('Models_Duplicate')}
            onclick={() =>
              send({
                kind: 'Model',
                edit: { kind: 'Duplicate', n: selected!.n, target: target!, offset: [...offset] },
              })}
          >
            {c('Models_Duplicate')}
          </Button>
        {/snippet}
      </Target>
    {:else}
      <p>{c('Models_Duplicate_Needs_Source')}</p>
    {/if}
  {/if}
</Section>
<Section title={c('Models_Remove_Header')} tip={tip('Models_Remove_Header')} bind:open={remove}>
  {#if remove && selected}
    <Button
      disabled={!selected.removable && c(selected.quarters.length ? 'Model_Error_Quarters' : 'Model_Error_Placeholder')}
      tip={tip('Models_Remove')}
      onclick={() => send({ kind: 'Model', edit: { kind: 'Remove', n: selected!.n } })}
    >
      {c('Models_Remove')}
    </Button>
  {/if}
</Section>

<style>
  td:first-child {
    white-space: nowrap;
  }
</style>
