<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t } from '$lib/kit'
  import { isOf, useMaps } from '../../map/ui/shared.svelte'
  import { c, label, tip, type Panel } from './state.svelte'
  const { page, send }: Omit<Panel, 'update'> = $props()
  const { api, view } = useMaps()
  const plan = resource(
    async () => {
      const version = page.version
      return { version, detail: await api.call('map/collision/merge', { view: view.view }) }
    },
    { outdated: (e) => isOf(e, api.id, view.view) },
  )
  const summary = $derived(plan.value?.version === page.version ? plan.value.detail : undefined)
  const ready = $derived(
    !plan.error &&
      !plan.loading &&
      summary &&
      summary.parts.length > 1 &&
      summary.layers.length &&
      !summary.problems.length,
  )
</script>

{#if plan.error}
  <ErrorPanel error={plan.error} onretry={plan.refresh} />
{:else if summary}
  <Section title={c('Merge_Selection_Header')} tip={tip('Merge_Selection_Header')}>
    {#if summary.parts.length < 2}<p>{c('Merge_Select_More')}</p>{/if}
    <div class="items">
      {#each summary.parts as part, i}
        <p>
          {i ? String(i + 1) + '. ' + c('Merge_Source', part.name, part.model) : c('Merge_Host', part.name, part.model)}
        </p>
      {/each}
    </div>
  </Section>
  {#if summary.parts.length > 1}
    <Section title={c('Merge_Result_Header')} tip={tip('Merge_Result_Header')}>
      {#each summary.problems as problem}<p class="warning">{problem}</p>{/each}
      {#if summary.shared}
        <p class="warning">{c('Merge_Shared', summary.shared, summary.parts[0]?.model)}</p>
      {/if}
      {#each summary.layers as row}
        <p>
          {c('Merge_Layer', label(row.layer) + ' · ' + row.host, row.prior, row.triangles, row.prior + row.triangles)}
        </p>
      {/each}
    </Section>
  {/if}
  <Button
    disabled={!ready}
    tip={tip('Merge_Apply')}
    onclick={() => send({ kind: 'Merge', parts: summary!.parts.map((p) => p.object) })}
  >
    {c('Merge_Apply')}
  </Button>
{:else}<p role="status">{t('KIT_Loading')}</p>{/if}
