<!-- The rows of params that show the first selected cell as their icon, with links to them. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel, Rows, Section, t, tooltip } from '$lib/kit'
  import { navigate, useView } from '$lib/shell'
  import type { CellUses, IconUse } from '../../../bindings/ed-texture/layouts'
  import { isChanged, isOf, isWritten, run } from '../ui/shared.svelte'

  /** The name of the cell, and the documents of its layout. */
  let { name, docs }: { name: string; docs: number[] } = $props()

  const api = useProject()
  const view = useView()
  const answer = resource<CellUses>(() => api.call('texture/layout/uses', { view: view.view }), {
    outdated: (event, value) =>
      isOf(event, api.id, view.view) ||
      isWritten(event, api.id) ||
      (value?.kind === 'Rows'
        ? isChanged(event, api.id, [...value.docs, ...docs])
        : event.kind === 'doc-changed' && event.project === api.id),
  })
  const uses = $derived(answer.value)
  const rows = $derived(uses?.kind === 'Rows' ? uses.rows : [])
  const others = $derived(rows.filter(({ instead }) => instead).length)
  let isOpen = $state(true)

  const about = ({ field, group, icon, instead }: IconUse) =>
    instead
      ? t('TEXVIEW_Layout_Used_By_Row_Hidden_TT', field, group, icon, instead.name, instead.sheet, instead.binder)
      : t('TEXVIEW_Layout_Used_By_Row_TT', field, group, icon)
</script>

{#snippet use(index: number)}
  {const of = $derived(rows[index]!)}
  <button
    type="button"
    class={{ instead: of.instead }}
    onclick={() => run(navigate(of.link, api.id))}
    {@attach tooltip(about(of))}
  >
    {[of.param, of.row, of.rowName].filter((part) => part !== '').join(' ')}
  </button>
{/snippet}

<Section title={t('TEXVIEW_Layout_Used_By_Header')} tip={t('TEXVIEW_Layout_Used_By_Header_TT')} bind:open={isOpen}>
  {#if !isOpen}
    <!-- Closed -->
  {:else if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
  {:else if uses?.kind === 'Low'}
    <p>{t('TEXVIEW_Layout_Used_By_Low')}</p>
  {:else if uses?.kind === 'NoParams'}
    <p>{t('TEXVIEW_Layout_Used_By_No_Params')}</p>
  {:else if rows.length}
    <p>{t('TEXVIEW_Layout_Used_By_Count', rows.length - others, others)}</p>
    <div class="list" style:--count={Math.min(rows.length, 8)}>
      <Rows count={rows.length} row={use} role="group" aria-label={t('TEXVIEW_Layout_Used_By_Header')} />
    </div>
  {:else if uses?.kind === 'Rows'}
    <p>{t('TEXVIEW_Layout_Used_By_None', name)}</p>
  {/if}
</Section>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .list {
    display: grid;
    height: calc(var(--count) * var(--kit-row));
  }

  button {
    overflow: hidden;
    width: 100%;
    padding: 0 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .instead {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
