<!-- An edit of row names that needs more than a click. It is for the rows it was opened for. -->
<script lang="ts">
  import { resource, type ProjectApi } from '$lib/api'
  import { Dialog, NumberField, t, TextField } from '$lib/kit'
  import type { TransferReport } from '../../../bindings/ed-param/data_transfer'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import { showReport, type NameEdit } from './actions'
  import NameTarget from './NameTarget.svelte'
  import { editNames, isReference, nameFields, nameUnavailable } from './names'
  import ReplaceFields from './ReplaceFields.svelte'
  import Report from './Report.svelte'
  import Section from './Section.svelte'
  import { targetOf, draftOf } from './state.svelte'

  interface Props {
    api: ProjectApi
    view: number
    rows: number[]
    edit: NameEdit
    onclose: () => void
  }

  let { api, view, rows, edit, onclose }: Props = $props()

  const titles: Record<NameEdit, string> = {
    Prepend: 'PARAM_RowNameManip_Action_Prepend_Row_Name',
    Append: 'PARAM_RowNameManip_Action_Postpend_Row_Name',
    Remove: 'PARAM_RowNameManip_Action_Remove_Row_Name',
    Insert: 'PARAM_RowNameManip_Action_Insert_Row_Name',
    Replace: 'PARAM_RowNameManip_Action_Replace',
    Alias: 'PARAM_RowNameManip_Action_Inherit_Name_From_Alias',
    Give: 'PARAM_RowNameManip_Action_Proliferate_Name',
    Rows: 'PARAM_RowNameManip_Action_Inherit_Name_From_Ref',
    Texts: 'PARAM_RowNameManip_Action_Inherit_Name_From_FMG',
    RowTexts: 'PARAM_RowWindow_Context_Action_Inherit_Name_From_Row_FMG',
  }

  let open = $state(true)
  /** What there is to say once names changed. */
  let after: TransferReport | undefined
  $effect(() => {
    if (open) return
    onclose()
    if (after) void showReport(after)
  })

  const draft = $derived(draftOf(api.id).names)
  const panel = resource(() => api.call('param/names/panel', { view, rows }), {
    outdated: (event, value) => panelOutdated(api.id, () => view)(event, value),
  })
  const fields = $derived(nameFields(panel.value, edit))
  const target = $derived(targetOf(draft, fields))
  const text = $derived(t(edit === 'Remove' ? 'PARAM_RowNames_Text_To_Remove' : 'PARAM_RowNameManip_Text_to_Add'))
  let said = $state.raw<TransferReport>()

  async function apply() {
    const report = await editNames(api, { view, rows }, edit, draft, target)
    // It stays open when no name changed
    if (report && !report.changed) {
      said = report
      return false
    }
    if (report?.notes.length) after = report
    return true
  }
</script>

<Dialog
  bind:open
  title={t(titles[edit])}
  apply={t(titles[edit])}
  blocked={nameUnavailable(edit, panel.value, target)}
  onapply={apply}
>
  <div class="content">
    <p>{t('PARAM_RowWindow_Context_Row_Selection_Count_TT', rows.length)}</p>
    {#if edit === 'Replace'}
      <ReplaceFields {draft} />
    {:else if edit === 'Alias' || isReference(edit)}
      {#if panel.value}<NameTarget {draft} {fields} />{/if}
    {:else}
      <Section title={text}>
        <TextField value={draft.text} label={text} oncommit={(text) => void (draft.text = text)} />
      </Section>
      {#if edit === 'Insert'}
        <Section title={t('PARAM_RowNameManip_Insert_Index')} tip={t('PARAM_RowNameManip_Insert_Index_TT')}>
          <NumberField
            value={draft.at}
            label={t('PARAM_RowNameManip_Insert_Index')}
            oncommit={(text) => void (draft.at = text)}
          />
        </Section>
      {/if}
    {/if}
    {#if said}<Report report={said} />{/if}
  </div>
</Dialog>

<style>
  .content {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  p {
    margin: 0;
  }
</style>
