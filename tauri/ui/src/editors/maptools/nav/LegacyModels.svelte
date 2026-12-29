<script lang="ts">
  import { Button, Checkbox, ErrorPanel, RangeField, Section } from '$lib/kit'
  import type { LegacyModel } from '../../../bindings/ed-maptools/nav'
  import { c, tip, useSources, type Panel } from './state.svelte'
  import Parameters from './Parameters.svelte'
  import Point from './Point.svelte'
  const { page, send }: Pick<Panel, 'page' | 'send'> = $props()
  const sources = useSources(() => page.version)
  const data = $derived(sources.value)
  const selected = $derived(data?.selected.filter((p) => !p.asset) ?? [])
  const nvm = $derived(page.game === 'Nvm')
  const prefix = $derived(page.game + '_')
  const pick = $derived(page.inspector?.pick.face.entry)
  const item = $derived(page.selected == null ? null : page.items[page.selected])
  const columns = $derived(
    nvm ? ['Room', 'Part', 'File', 'Triangles', 'Entities'] : ['Mesh', 'Part', 'Model', 'Faces', 'Gates'],
  )
  const matched = $derived(nvm || page.summary.models === page.items.length)
  const orphaned = $derived(
    page.summary.files - new Set(page.items.flatMap((item) => (item.file ? [item.file] : []))).size,
  )
  const allowed = $derived(matched && (nvm || page.items.length < 128))
  let duplicate = $state(true)
  let remove = $state(true)
  let offset = $state<[number, number, number]>([0, 0, 5])
  let replace = $state(false)
  let mark = $state(true)
  let tolerance = $state(0.05)
  const valid = $derived(item && (!nvm || !!item.file))
  const replacing = $derived(replace && valid)
  const act = (edit: LegacyModel) => send({ kind: 'LegacyModel', edit })
  const choose = (entry: number) => send({ kind: 'Choose', entry })
  function generate() {
    if (!data) return
    return send({
      kind: 'Generate',
      edit: {
        kind: 'Legacy',
        selection: data.selection,
        replace: replacing && item ? item.entry : null,
        tolerance: nvm && mark ? tolerance : null,
      },
    })
  }
</script>

<Section title={c(prefix + 'Models_Header')} tip={tip(prefix + 'Models_Header')}>
  <p>
    {nvm
      ? c('Nvm_Models_Counts', page.items.length, page.summary.files, orphaned)
      : c('Ngp_Models_Counts', page.items.length, page.summary.models, 128)}
  </p>
  {#if !matched}<p class="warn">{c('Ngp_Models_Mismatch', page.summary.models, page.items.length)}</p>{/if}
  <Button
    disabled={pick == null}
    tip={tip(prefix + 'Models_Select_Picked')}
    onclick={() => pick != null && choose(pick)}
  >
    {c(prefix + 'Models_Select_Picked')}
  </Button>
  <div class="items">
    <table>
      <thead>
        <tr>
          {#each columns as key}<th>{c(prefix + 'Models_Column_' + key)}</th>{/each}
        </tr>
      </thead>
      <tbody>
        {#each page.items as entry}
          <tr class={{ selected: entry.entry === page.selected }}>
            <td>{entry.entry}</td>
            <td>
              <Button plain primary={entry.entry === page.selected} onclick={() => choose(entry.entry)}>
                {entry.object == null ? c('Ngp_Models_No_Part') : entry.label}
              </Button>
            </td>
            <td>{nvm ? (entry.file ?? c('Nvm_Models_No_File')) : (entry.legacyModel ?? '—')}</td>
            <td>{entry.faces}</td><td>{nvm ? entry.entities : entry.gates}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</Section>
<Section title={c(prefix + 'Generate_Header')} tip={tip(prefix + 'Generate_Header')}>
  {#if sources.error}<ErrorPanel error={sources.error} onretry={sources.refresh} />{/if}
  {#if selected.length}
    <p>{c('Nvm_Generate_Sources', selected.length)}</p>
    {#each selected.slice(0, 6) as part}<p class="small">{part.name} · {part.model}</p>{/each}
    {#if selected.length > 6}<p>{c('Nvm_Generate_More', selected.length - 6)}</p>{/if}
  {:else}
    <p>{c(prefix + 'Generate_Select')}</p>
  {/if}
  <Parameters {page} {send} />
  {#if item && valid}
    <Checkbox checked={replace} tip={tip(prefix + 'Generate_Replace')} onchange={(v) => (replace = v)}>
      {c(prefix + 'Generate_Replace', item.label)}
    </Checkbox>
  {/if}
  {#if nvm}
    <Checkbox checked={mark} tip={tip('Nvm_Generate_Mark_Gates')} onchange={(v) => (mark = v)}>
      {c('Nvm_Generate_Mark_Gates')}
    </Checkbox>
  {/if}
  <Button disabled={!selected.length || (!allowed && !replacing)} tip={tip(prefix + 'Generate')} onclick={generate}>
    {c(prefix + 'Generate')}
  </Button>
</Section>
{#if nvm}
  <Section title={c('Nvm_Mark_Gates_Header')} tip={tip('Nvm_Mark_Gates_Header')}>
    <RangeField
      label={c('Nvm_Mark_Gates_Tolerance_TT')}
      range={{ min: 0.001, max: 2, perUnit: 1000, relative: true }}
      bare
      value={tolerance}
      onchange={(v) => (tolerance = v)}
    />
    {#if item && valid}
      <Button
        tip={tip('Nvm_Mark_Gates')}
        onclick={() => item && send({ kind: 'Nvm', edit: { kind: 'MarkGates', room: item.entry, tolerance } })}
      >
        {c('Nvm_Mark_Gates', item.label)}
      </Button>
    {/if}
  </Section>
{/if}
{#if !item}
  <p>{c(prefix + 'Models_Select_First')}</p>
{:else}
  <Section title={c(prefix + 'Duplicate_Header')} tip={tip(prefix + 'Duplicate_Header')} bind:open={duplicate}>
    {#if duplicate}
      <Point label={c(prefix + 'Duplicate_Offset_TT')} value={offset} onchange={(v) => (offset = v)} />
      <Button
        disabled={!valid || !allowed}
        tip={tip(prefix + 'Duplicate')}
        onclick={() => item && act({ kind: 'Duplicate', entry: item.entry, offset, tolerance })}
      >
        {c(prefix + 'Duplicate', item.label)}
      </Button>
    {/if}
  </Section>
  <Section title={c(prefix + 'Remove_Header')} tip={tip(prefix + 'Remove_Header')} bind:open={remove}>
    {#if remove}
      <Button
        disabled={!matched || item.object == null}
        tip={tip(prefix + 'Remove')}
        onclick={() => item && act({ kind: 'Remove', entry: item.entry })}
      >
        {c(prefix + 'Remove', item.label)}
      </Button>
    {/if}
  </Section>
{/if}
