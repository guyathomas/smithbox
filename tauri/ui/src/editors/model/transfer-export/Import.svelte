<!-- Copies all of a JSON file, or of the clipboard, into the shown model. -->
<script lang="ts">
  import { platform, resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t } from '$lib/kit'
  import { run, useModels } from '../ui/shared.svelte'
  import CopyInto from './CopyInto.svelte'
  import { jsonFiles } from './files'
  import Page from './Page.svelte'
  import type { TransferForm } from './state.svelte'

  let { form }: { form: TransferForm } = $props()

  const { api, view } = useModels()
  const job = $derived(form.loading)
  const answer = resource(() => {
    void job.round
    return api.call('model/transfer/loaded', { view: view.view })
  })
  const file = $derived(answer.value)

  const load = async (path: string | null) =>
    void (await job.run((options) => api.startTask('model/transfer/load', { view: view.view, path }, options)))
  async function open() {
    const path = await platform.pickFile({ ...jsonFiles, title: t('MODEL_Transfer_Import_Dialog') })
    if (path !== null) await load(path)
  }
</script>

<Page>
  <Section title={t('MODEL_Transfer_Import_Header')} tip={t('MODEL_Transfer_Import_Header_TT')}>
    <div class="buttons">
      <Button disabled={job.running} onclick={() => run(open())} tip={t('MODEL_Transfer_Import_Open_TT')}>
        {t('MODEL_Transfer_Import_Open')}
      </Button>
      <Button disabled={job.running} onclick={() => run(load(null))} tip={t('MODEL_Transfer_Import_Clipboard_TT')}>
        {t('MODEL_Transfer_Import_Clipboard')}
      </Button>
    </div>
    {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
    {#if file === null}
      <p>{t('MODEL_Transfer_Import_None')}</p>
    {:else if file}
      {const { name, sourceModel, game, dummies, materials } = $derived(file)}
      <p>{t('MODEL_Transfer_Import_Summary', name, sourceModel ?? '?', game ?? '?', dummies, materials)}</p>
      {#if file.otherGame !== null}
        <p class="warning">{t('MODEL_Transfer_Import_Other_Game', game ?? '?', file.otherGame)}</p>
      {/if}
    {/if}
  </Section>
  {#if file}
    <CopyInto
      {form}
      from={{ kind: 'File', id: file.id }}
      dummies={file.dummies}
      materials={file.materials}
      text="MODEL_Transfer_Import"
    />
  {/if}
</Page>
