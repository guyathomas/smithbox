<!-- The row or the field that the active view shows others beside, and a way to stop that. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import { report, useView } from '$lib/shell'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import { clearField, clearRow } from './menus'
  import Section from './Section.svelte'

  let { which }: { which: 'row' | 'field' } = $props()

  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('param/rows/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  const panel = $derived(answer.value)
  const row = $derived(panel?.compareRow)
  const shown = $derived(which === 'row' ? row && `${row.id} ${row.name}` : panel?.compareField)

  const clear = () => void (which === 'row' ? clearRow : clearField)(api, view.view).catch(report)
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="compared">
    <Section
      title={t(
        which === 'row'
          ? 'PARAM_Comparison_Header_Current_Row_Compare'
          : 'PARAM_Comparison_Header_Current_Field_Compare',
      )}
    >
      <p class="kit-selectable">
        {shown || t(which === 'row' ? 'PARAM_Comparison_No_Row_Compare' : 'PARAM_Comparison_No_Field_Compare')}
      </p>
      {#if !shown}
        <p class="how">{t(which === 'row' ? 'PARAM_Compare_Row_How' : 'PARAM_Compare_Field_How')}</p>
      {/if}
    </Section>
    <Section title={t('PARAM_Comparison_Header_Actions')}>
      <Button
        disabled={!shown}
        onclick={clear}
        tip={t(
          which === 'row'
            ? 'PARAM_Comparison_Action_Clear_Row_Compare_TT'
            : 'PARAM_Comparison_Action_Clear_Field_Compare_TT',
        )}
      >
        {t(
          which === 'row' ? 'PARAM_Comparison_Action_Clear_Row_Compare' : 'PARAM_Comparison_Action_Clear_Field_Compare',
        )}
      </Button>
    </Section>
  </div>
{/if}

<style>
  .compared {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .how {
    color: var(--kit-muted);
  }
</style>
