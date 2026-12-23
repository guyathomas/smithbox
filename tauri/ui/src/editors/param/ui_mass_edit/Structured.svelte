<!-- Finds rows and changes or deletes them, without the script language (`ParamStructuredMassEdit.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel, t, Tabs } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { StructuredState } from '../../../bindings/ed-param/ui_mass_edit'
  import Edit from './Edit.svelte'
  import Find from './Find.svelte'
  import { isSameQuery, type MassEditPage } from './state.svelte'

  let { page }: { page: MassEditPage } = $props()

  const api = useProject()
  const view = useView()

  const answer = resource(() => api.call('param/structured/state', { view: view.view }), {
    outdated: (event) =>
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'view-changed' &&
        event.project === api.id &&
        event.editor === 'param' &&
        event.view === view.view &&
        event.change !== 'Closed'),
  })
  /** What a call gave, until it is asked for again: the plan of before isn't one to apply anymore. */
  let given = $state.raw<{ state: StructuredState; before: StructuredState | undefined }>()
  const now = $derived(given && given.before === answer.value ? given.state : answer.value)
  const found = $derived(now?.found)
  const isStale = $derived(!!found && (found.stale || !isSameQuery(found.query, page.query)))

  let error = $state.raw<unknown>()
  let running = $state(0)
  async function run(act: () => Promise<StructuredState | null>) {
    error = undefined
    running++
    try {
      const state = await act()
      if (state) given = { state, before: answer.value }
    } catch (reason) {
      error = reason
    }
    running--
    answer.refresh()
  }
</script>

<p class="intro">{t('PARAM_StructuredMassEdit_Hint')}</p>
<Tabs
  label={t('PARAM_MassEdit_Tab_Structured')}
  tabs={[
    {
      id: 'find',
      label: t('PARAM_StructuredMassEdit_Tab_Find'),
      tip: t('PARAM_StructuredMassEdit_Tab_Find_TT'),
    },
    {
      id: 'edit',
      label: t('PARAM_StructuredMassEdit_Tab_Edit'),
      tip: t('PARAM_StructuredMassEdit_Tab_Edit_TT'),
    },
  ]}
  bind:selected={page.structured}
>
  {#snippet children(tab)}
    {#if error ?? answer.error}<ErrorPanel compact error={error ?? answer.error} />{/if}
    {#if now}
      {#if tab === 'find'}
        <Find {page} {now} {isStale} {run} />
      {:else}
        <Edit {page} {now} {isStale} busy={running > 0} {run} />
      {/if}
    {/if}
  {/snippet}
</Tabs>

<style>
  .intro {
    margin: 0.4rem 0.5rem;
  }
</style>
