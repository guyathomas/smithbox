<!-- Writes dummies and materials of the shown model as JSON. -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Section, t } from '$lib/kit'
  import { run, useModels } from '../ui/shared.svelte'
  import { jsonFiles } from './files'
  import Page from './Page.svelte'
  import type { TransferForm } from './state.svelte'
  import { useTarget } from './target.svelte'

  let { form }: { form: TransferForm } = $props()

  const { api, view } = useModels()
  const target = useTarget()
  const shown = $derived(target.value)
  const dummies = $derived(shown && form.withDummies ? (form.selectedOnly ? shown.selectedDummies : shown.dummies) : 0)
  const materials = $derived(
    shown && form.withMaterials ? (form.selectedOnly ? shown.selectedMaterials : shown.materials) : 0,
  )
  const job = $derived(form.exporting)

  async function write(path: string | null) {
    const { selectedOnly, withDummies: dummies, withMaterials: materials } = form
    const args = { view: view.view, selectedOnly, dummies, materials, path }
    form.exported = ''
    let message = Promise.resolve('')
    const failure = await job.run((options) => {
      const task = api.startTask('model/transfer/export', args, options)
      message = task.done
      return task
    })
    if (!failure && !job.running) form.exported = await message.catch(() => '')
  }

  async function toFile(name: string) {
    const options = { ...jsonFiles, title: t('MODEL_Transfer_Export_Dialog'), fileName: `${name}.json` }
    const path = await platform.pickSavePath(options)
    if (path !== null) await write(path)
  }
</script>

<Page>
  <Section title={t('MODEL_Transfer_Export_Header')} tip={t('MODEL_Transfer_Export_Header_TT')}>
    {#if shown === null}
      <p>{t('MODEL_Transfer_No_Target')}</p>
    {:else if shown}
      <Checkbox
        checked={form.withDummies}
        onchange={(on) => void (form.withDummies = on)}
        tip={t('MODEL_Transfer_Export_Dummies_TT')}
      >
        {t('MODEL_Transfer_Export_Dummies')}
      </Checkbox>
      <Checkbox
        checked={form.withMaterials}
        onchange={(on) => void (form.withMaterials = on)}
        tip={t('MODEL_Transfer_Export_Materials_TT')}
      >
        {t('MODEL_Transfer_Export_Materials')}
      </Checkbox>
      <Checkbox
        checked={form.selectedOnly}
        onchange={(on) => void (form.selectedOnly = on)}
        tip={t('MODEL_Transfer_Export_Selected_Only_TT')}
      >
        {t('MODEL_Transfer_Export_Selected_Only')}
      </Checkbox>
      <p>{t('MODEL_Transfer_Export_Count', dummies, materials)}</p>
      {const none = $derived(dummies + materials === 0 || job.running)}
      <div class="buttons">
        <Button
          primary
          disabled={none}
          onclick={() => run(toFile(shown.name))}
          tip={t('MODEL_Transfer_Export_File_TT')}
        >
          {t('MODEL_Transfer_Export')}
        </Button>
        <Button disabled={none} onclick={() => run(write(null))} tip={t('MODEL_Transfer_Export_Clipboard_TT')}>
          {t('MODEL_Transfer_Export_Clipboard')}
        </Button>
      </div>
      {#if form.exported}<p role="status">{form.exported}</p>{/if}
    {/if}
    {#if job.error ?? target.error}<ErrorPanel error={job.error ?? target.error} compact />{/if}
  </Section>
</Page>
