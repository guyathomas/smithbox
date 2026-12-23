<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Combo, Select, t, TextField } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { CsvFrom, CsvPanel } from '../../../bindings/ed-param/data_transfer'
  import { pickCsv } from './actions'
  import CsvInput from './CsvInput.svelte'
  import Delimiter from './Delimiter.svelte'
  import FolderField from './FolderField.svelte'
  import ImportOptions from './ImportOptions.svelte'
  import JobView from './JobView.svelte'
  import Section from './Section.svelte'
  import { intoOf, NAME, type CsvDraft, type Into } from './state.svelte'

  let { draft, panel }: { draft: CsvDraft; panel: CsvPanel } = $props()

  const api = useProject()
  const job = $derived(draft.import)

  const kinds = [
    { value: 'All', label: t('PARAM_ENUM_CsvImportType_All_Fields') },
    { value: 'Name', label: t('PARAM_ENUM_CsvImportType_Row_Name') },
    { value: 'Field', label: t('PARAM_ENUM_CsvImportType_Specific_Field') },
  ]

  /** Undefined for all of them. */
  const field = $derived(draft.into === 'All' ? undefined : draft.into === 'Name' ? NAME : draft.field)
  const hasField = $derived(draft.into !== 'Field' || panel.fields.some(({ path }) => path === draft.field))
  // What is typed into a field counts only once the field is left, so a button doesn't wait for it: it says what is missing
  const blocked = $derived.by(() => {
    if (job.running) return true
    if (draft.fromFolder) return false
    if (panel.param === null) return t('PARAM_CSV_No_Param_Selected')
    return hasField ? false : t('PARAM_DataTransfer_No_Field')
  })

  async function run(from: () => Promise<CsvFrom | null> | CsvFrom) {
    const { param } = panel
    const into = intoOf(field, draft.lines)
    const picked = await from()
    if (param === null || !picked) return
    await job.run((options) => api.startTask('param/csv/import', { param, from: picked, into }, options))
  }

  async function runText() {
    const { text } = draft
    if (text) await run(() => ({ kind: 'Text', text }))
    else job.refuse(t('PARAM_DataTransfer_No_Input'))
  }

  const runFile = () =>
    run(async () => {
      const path = await pickCsv()
      return path === null ? null : { kind: 'File', path }
    })

  async function runFolder() {
    const folder = draft.importFolder
    if (!folder) return job.refuse(t('PARAM_DataTransfer_No_Folder'))
    if (field === '') return job.refuse(t('PARAM_DataTransfer_No_Field'))
    const into = intoOf(field, draft.lines)
    await job.run((options) => api.startTask('param/csv/import-folder', { folder, into }, options))
  }

  const act = (run: () => Promise<unknown>) => () => void run().catch(report)
</script>

<p>{t('PARAM_DataTransfer_ImportTab_Hint')}</p>

<Section title={t('PARAM_DataTransfer_Header_Import_Mode')} tip={t('PARAM_DataTransfer_Header_Import_Mode_TT')}>
  <Select
    label={t('PARAM_DataTransfer_Header_Import_Mode')}
    value={draft.fromFolder ? 'all' : 'one'}
    options={[
      { value: 'all', label: t('PARAM_ENUM_CsvExportType_All_Params') },
      { value: 'one', label: t('PARAM_ENUM_CsvExportType_Selected_Param') },
    ]}
    onselect={(value) => void (draft.fromFolder = value === 'all')}
  />
</Section>

{#if draft.fromFolder}
  <FolderField kind="Import" value={draft.importFolder} onchange={(folder) => (draft.importFolder = folder)} />
{:else}
  <Section title={t('PARAM_DataTransfer_Header_CSV_Input')} tip={t('PARAM_DataTransfer_Header_CSV_Input_TT')}>
    <CsvInput {draft} />
  </Section>
{/if}

<Section title={t('PARAM_DataTransfer_Header_Import_Type')} tip={t('PARAM_DataTransfer_Header_Import_Type_TT')}>
  <Select
    label={t('PARAM_DataTransfer_Header_Import_Type')}
    value={draft.into}
    options={kinds}
    onselect={(value) => void (draft.into = value as Into)}
  />
</Section>

{#if draft.into === 'Field'}
  {const title = t('PARAM_DataTransfer_Header_Specific_Field')}
  <Section {title} tip={t('PARAM_DataTransfer_Header_Specific_Field_TT')}>
    {#if draft.fromFolder}
      <TextField
        value={draft.field}
        label={title}
        placeholder={t('PARAM_DataTransfer_Specific_Field_Hint')}
        oncommit={(text) => void (draft.field = text.trim())}
      />
    {:else}
      <Combo
        value={hasField ? draft.field : ''}
        label={title}
        placeholder={t('PARAM_DataTransfer_Specific_Field_Hint')}
        options={panel.fields.map(({ path, label }) => ({ value: path, label }))}
        disabled={panel.param === null && t('PARAM_CSV_No_Param_Selected')}
        onselect={(field) => void (draft.field = field)}
      />
    {/if}
  </Section>
{/if}

<Delimiter />
<ImportOptions into={draft.into} lines={draft.lines} />

<Section title={t('PARAM_DataTransfer_Header_Actions')}>
  <div class="buttons">
    {#if draft.fromFolder}
      <Button tip={t('PARAM_DataTransfer_Action_Import_From_Source_TT')} disabled={blocked} onclick={act(runFolder)}>
        {t('PARAM_DataTransfer_Action_Import_From_Source')}
      </Button>
    {:else}
      <Button tip={t('PARAM_DataTransfer_Action_Import_TT')} disabled={blocked} onclick={act(runText)}>
        {t('PARAM_DataTransfer_Action_Import')}
      </Button>
      <Button tip={t('PARAM_DataTransfer_Action_File_Import_TT')} disabled={blocked} onclick={act(runFile)}>
        {t('PARAM_DataTransfer_Action_File_Import')}
      </Button>
    {/if}
  </div>
</Section>

<JobView {job} label={t('PARAM_DataTransfer_Header_Import_CSV')} />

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
