<!-- Imports what is typed or pasted. It stays open and shows what the import did. -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { Dialog, t } from '$lib/kit'
  import type { TransferReport } from '../../../bindings/ed-param/data_transfer'
  import CsvInput from './CsvInput.svelte'
  import Delimiter from './Delimiter.svelte'
  import ImportOptions from './ImportOptions.svelte'
  import JobView from './JobView.svelte'
  import { draftOf, intoOf, Job, NAME, refusal } from './state.svelte'

  interface Props {
    api: ProjectApi
    param: number
    /** Of the param. */
    name: string
    /** The only one in it. Without it the CSV names its fields. */
    field?: string
    onclose: () => void
  }

  let { api, param, name, field, onclose }: Props = $props()

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })

  const draft = $derived(draftOf(api.id).csv)
  const job = new Job<TransferReport>()

  async function run() {
    if (!draft.text) throw refusal(t('PARAM_DataTransfer_No_Input'))
    const args = { param, from: { kind: 'Text' as const, text: draft.text }, into: intoOf(field, draft.lines) }
    await job.run((options) => api.startTask('param/csv/import', args, options))
    return false
  }
</script>

<Dialog
  bind:open
  title={field === undefined
    ? t('PARAM_MassEdit_Header_CSV_Import')
    : t('PARAM_MassEdit_Header_CSV_Import_Field', field)}
  width={56}
  apply={t('PARAM_MassEdit_Action_Import_CSV')}
  cancel={t('KIT_Close')}
  onapply={run}
>
  <div class="content">
    <p>{t('PARAM_DataTransfer_Import_Into', name)}</p>
    <CsvInput {draft} />
    <Delimiter />
    <ImportOptions into={field === undefined ? 'All' : field === NAME ? 'Name' : 'Field'} lines={draft.lines} />
    <JobView {job} label={t('PARAM_DataTransfer_Header_Import_CSV')} />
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
