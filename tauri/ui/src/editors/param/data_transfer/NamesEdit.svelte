<!-- For the selected rows. -->
<script lang="ts">
  import { ApiError, useProject } from '$lib/api'
  import { afterSelecting, Button, ErrorPanel, NumberField, t, Tabs, TextField } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { NamesPanel, TransferReport } from '../../../bindings/ed-param/data_transfer'
  import type { NameEdit } from './actions'
  import NameTarget from './NameTarget.svelte'
  import { editNames, nameFields, nameUnavailable } from './names'
  import ReplaceFields from './ReplaceFields.svelte'
  import Report from './Report.svelte'
  import Section from './Section.svelte'
  import { targetOf, type NamesDraft } from './state.svelte'

  let { draft, panel }: { draft: NamesDraft; panel: NamesPanel } = $props()

  const api = useProject()
  const view = useView()

  let said = $state.raw<TransferReport>()
  let error = $state.raw<ApiError>()
  let busy = $state(false)
  const fields = $derived(nameFields(panel))
  const target = $derived(targetOf(draft, fields))

  async function run(edit: NameEdit | 'Clear') {
    said = error = undefined
    busy = true
    try {
      const rows = { view: view.view, rows: null }
      said = await afterSelecting(() => editNames(api, rows, edit, draft, target))
    } catch (reason) {
      error = ApiError.from(reason)
    } finally {
      busy = false
    }
  }
</script>

{#snippet button(edit: NameEdit | 'Clear', key: string)}
  {const text = $derived(
    edit === 'RowTexts'
      ? 'PARAM_RowWindow_Context_Action_Inherit_Name_From_Row_FMG'
      : `PARAM_RowNameManip_Action_${key}`,
  )}
  {const missing = $derived(
    panel.selected ? nameUnavailable(edit, panel, target) : t('PARAM_PasteMenu_No_Selection_Exists'),
  )}
  <Button tip={t(`${text}_TT`)} disabled={busy || missing} onclick={() => void run(edit)}>{t(text)}</Button>
{/snippet}

<Tabs
  tabs={[
    { id: 'adjust', label: t('PARAM_RowNameManip_Adjust_Tab') },
    { id: 'inherit', label: t('PARAM_RowNameManip_Inherit_Tab') },
    { id: 'replace', label: t('PARAM_RowNameManip_Replace_Tab') },
  ]}
  bind:selected={draft.edit}
  label={t('PARAM_RowNames_Tab_Edit')}
  onselect={() => (said = error = undefined)}
>
  {#snippet children(tab)}
    <div class="page">
      {#if tab === 'adjust'}
        <p>{t('PARAM_RowNameManip_Adjust_Tab_Hint')}</p>
        <Section title={t('PARAM_RowNameManip_Text_to_Add')} tip={t('PARAM_RowNameManip_Text_to_Add_TT')}>
          <TextField
            value={draft.text}
            label={t('PARAM_RowNameManip_Text_to_Add')}
            oncommit={(text) => void (draft.text = text)}
          />
        </Section>
        <Section title={t('PARAM_RowNameManip_Insert_Index')} tip={t('PARAM_RowNameManip_Insert_Index_TT')}>
          <NumberField
            value={draft.at}
            label={t('PARAM_RowNameManip_Insert_Index')}
            oncommit={(text) => void (draft.at = text)}
          />
        </Section>
      {:else if tab === 'inherit'}
        <p>{t('PARAM_RowNames_Inherit_Hint')}</p>
        <NameTarget {draft} {fields} />
      {:else}
        <p>{t('PARAM_RowNameManip_Replace_Tab_Hint')}</p>
        <ReplaceFields {draft} />
      {/if}

      <Section title={t('PARAM_RowNameManip_Actions_Header')}>
        <p>{t('PARAM_RowWindow_Context_Row_Selection_Count_TT', panel.selected)}</p>
        <div class="buttons">
          {#if tab === 'adjust'}
            {@render button('Clear', 'Clear_Row_Name')}
            {@render button('Prepend', 'Prepend_Row_Name')}
            {@render button('Append', 'Postpend_Row_Name')}
            {@render button('Remove', 'Remove_Row_Name')}
            {@render button('Insert', 'Insert_Row_Name')}
          {:else if tab === 'inherit'}
            {@render button('Give', 'Proliferate_Name')}
            {@render button('Rows', 'Inherit_Name_From_Ref')}
            {@render button('Texts', 'Inherit_Name_From_FMG')}
            {@render button('Alias', 'Inherit_Name_From_Alias')}
            {@render button('RowTexts', 'Inherit_Name_From_Row_FMG')}
          {:else}
            {@render button('Replace', 'Replace')}
          {/if}
        </div>
        {#if error}<ErrorPanel {error} />{:else if said}<Report report={said} />{/if}
      </Section>
    </div>
  {/snippet}
</Tabs>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 0.6rem;
  }

  p {
    margin: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
