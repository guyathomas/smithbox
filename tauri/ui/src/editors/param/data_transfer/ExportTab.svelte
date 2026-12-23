<script lang="ts">
  import { useProject } from '$lib/api'
  import { afterSelecting, Button, Select, t, TextField } from '$lib/kit'
  import { report, useView } from '$lib/shell'
  import type { CsvPanel, CsvSource } from '../../../bindings/ed-param/data_transfer'
  import CsvOutput from './CsvOutput.svelte'
  import Delimiter from './Delimiter.svelte'
  import FieldChoices from './FieldChoices.svelte'
  import FolderField from './FolderField.svelte'
  import JobView from './JobView.svelte'
  import { reveal } from './reveal.svelte'
  import Section from './Section.svelte'
  import { NAME, type CsvDraft, type Exported } from './state.svelte'

  let { draft, panel }: { draft: CsvDraft; panel: CsvPanel } = $props()

  const api = useProject()
  const view = useView()
  const job = $derived(draft.export)

  const kinds: { value: Exported; label: string }[] = [
    { value: 'AllParams', label: t('PARAM_ENUM_CsvExportType_All_Params') },
    { value: 'ModifiedParams', label: t('PARAM_ENUM_CsvExportType_Modified_Params') },
    { value: 'All', label: t('PARAM_ENUM_CsvExportType_Selected_Param') },
    { value: 'Modified', label: t('PARAM_ENUM_CsvExportType_Modified_Rows') },
    { value: 'Selected', label: t('PARAM_ENUM_CsvExportType_Selected_Rows') },
  ]
  const isMany = $derived(draft.exported === 'AllParams' || draft.exported === 'ModifiedParams')

  // As in C#, another param begins with all of its fields
  $effect.pre(() => {
    if (panel.param === null || draft.leftOutOf === panel.paramName) return
    draft.leftOutOf = panel.paramName
    draft.leftOut.clear()
  })

  const source = $derived.by((): CsvSource | undefined => {
    const { exported, leftOut } = draft
    if (panel.param === null || exported === 'AllParams' || exported === 'ModifiedParams') return undefined
    const fields = panel.fields.map(({ path }) => path).filter((path) => !leftOut.has(path))
    return {
      param: panel.param,
      rows: exported === 'Selected' ? { kind: exported, view: view.view } : { kind: exported },
      fields: leftOut.size ? { kind: 'Chosen', name: !leftOut.has(NAME), fields } : { kind: 'All' },
    }
  })

  const blocked = $derived.by(() => {
    if (job.running) return true
    if (isMany) return false
    if (!source) return t('PARAM_CSV_No_Param_Selected')
    if (draft.exported === 'Modified' && !panel.modified) return t('PARAM_DataTransfer_No_Modified_Rows')
    if (draft.exported === 'Selected' && !panel.selected) return t('PARAM_PasteMenu_No_Selection_Exists')
    return draft.leftOut.size > panel.fields.length ? t('PARAM_DataTransfer_No_Fields') : false
  })

  async function show() {
    if (source) await draft.output.make(api, panel.paramName, source)
  }

  async function copy() {
    const args = source
    if (args) await job.run((options) => api.startTask('param/csv/copy', args, options))
  }

  async function save() {
    const folder = draft.exportFolder
    const args = source
    if (!folder) return job.refuse(t('PARAM_DataTransfer_No_Folder'))
    if (isMany) {
      const modified = draft.exported === 'ModifiedParams'
      await job.run((options) => api.startTask('param/csv/save-all', { folder, modified }, options))
    } else if (args) {
      const save = { source: args, folder, file: draft.files.get(panel.paramName) || null }
      await job.run((options) => api.startTask('param/csv/save', save, options))
    }
  }

  const act = (run: () => Promise<unknown>) => () => void afterSelecting(run).catch(report)
</script>

<p>{t('PARAM_DataTransfer_ExportTab_Hint')}</p>

<Section title={t('PARAM_DataTransfer_Header_Export_Mode')} tip={t('PARAM_DataTransfer_Header_Export_Mode_TT')}>
  <Select
    label={t('PARAM_DataTransfer_Header_Export_Mode')}
    value={draft.toFile ? 'file' : 'window'}
    options={[
      { value: 'window', label: t('PARAM_ENUM_CsvExportMode_Window') },
      { value: 'file', label: t('PARAM_ENUM_CsvExportMode_File') },
    ]}
    onselect={(value) => void (draft.toFile = value === 'file')}
  />
</Section>

<Section title={t('PARAM_DataTransfer_Header_Export_Type')} tip={t('PARAM_DataTransfer_Header_Export_Type_TT')}>
  <Select
    label={t('PARAM_DataTransfer_Header_Export_Type')}
    value={draft.exported}
    options={kinds}
    onselect={(value) => void (draft.exported = value as Exported)}
  />
</Section>

{#if isMany && !draft.toFile}
  <p>{t('PARAM_DataTransfer_Export_Window_Section_Invalid')}</p>
{:else}
  <Delimiter />

  {#if draft.toFile}
    <FolderField kind="Export" value={draft.exportFolder} onchange={(folder) => (draft.exportFolder = folder)} />
    {#if !isMany}
      {const title = t('PARAM_DataTransfer_Header_Export_Filename')}
      <Section {title} tip={t('PARAM_DataTransfer_Header_Export_Filename_TT')}>
        <TextField
          value={draft.files.get(panel.paramName) ?? ''}
          target={panel.paramName}
          label={title}
          placeholder={t('PARAM_DataTransfer_Export_Filename_Hint')}
          oncommit={(text, param) => void draft.files.set(param, text.trim())}
        />
      </Section>
    {/if}
  {/if}

  <Section title={t('PARAM_DataTransfer_Header_Actions')}>
    <div class="buttons">
      {#if !draft.toFile}
        <Button disabled={blocked} onclick={act(show)}>{t('PARAM_DataTransfer_Export_CSV_to_Window')}</Button>
      {:else}
        {#if !isMany}
          <Button tip={t('PARAM_DataTransfer_Action_Copy_to_Clipboard_TT')} disabled={blocked} onclick={act(copy)}>
            {t('PARAM_DataTransfer_Action_Copy_to_Clipboard')}
          </Button>
        {/if}
        <Button tip={t('PARAM_DataTransfer_Action_Export_to_File_TT')} disabled={blocked} onclick={act(save)}>
          {t('PARAM_DataTransfer_Action_Export_to_File')}
        </Button>
      {/if}
    </div>
  </Section>
  {#if draft.toFile}<JobView {job} label={t('PARAM_DataTransfer_Header_Export_CSV')} />{/if}

  {#if !isMany && panel.param !== null}
    <FieldChoices {draft} fields={panel.fields} />
  {/if}

  {#if !draft.toFile}
    <div {@attach reveal(draft.output)}>
      <Section title={t('PARAM_DataTransfer_Header_Export_Window')}>
        <CsvOutput {api} output={draft.output} />
      </Section>
    </div>
  {/if}
{/if}

<style>
  p {
    margin: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
