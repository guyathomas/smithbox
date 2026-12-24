<!-- What to export of the selection, and where to. -->
<script lang="ts">
  import { platform, resource } from '$lib/api'
  import { CodeTextBox } from '$lib/code-editor'
  import { Button, ErrorPanel, finishEdits, Select, t, TextField } from '$lib/kit'
  import { copyText, run, settingsOf, useText } from '../ui/shared.svelte'
  import { write } from './actions'
  import { filterOptions, scopeOptions } from './options'
  import Section from './Section.svelte'
  import type { Forms } from './state.svelte'

  let { form }: { form: Forms } = $props()

  const text = useText()
  const { api, view } = text
  const settings = settingsOf([
    'TextEditor_DataTransfer_Export_Scope',
    'TextEditor_DataTransfer_Export_Filter',
    'TextEditor_DataTransfer_Export_Directory',
  ])
  const what = $derived({
    scope: settings.values.TextEditor_DataTransfer_Export_Scope ?? 0,
    filter: settings.values.TextEditor_DataTransfer_Export_Filter ?? 0,
  })
  const name = resource(() => api.call('text/export/name', { view: view.view, ...what }), {
    outdated: (event) => text.outdated(event, null),
  })
  const folder = resource(() => api.call('text/export/folder'), {
    outdated: (event) => event.kind === 'settings-changed',
  })
  const custom = $derived(settings.values.TextEditor_DataTransfer_Export_Directory ?? '')
  // Explorer copies a path with quotation marks around it
  const setFolder = (path: string) =>
    settings.set({ TextEditor_DataTransfer_Export_Directory: path.trim().replace(/^"(.*)"$/, '$1') })
  async function pick() {
    const path = await platform.pickFolder({
      title: t('TEXT_DataTransfer_Dialog_Select_Export_Dest'),
      place: 'text-transfer',
    })
    if (path !== null) setFolder(path)
  }

  let failure = $state.raw<unknown>()
  let message = $state('')
  async function save() {
    // The name may not have been left yet
    finishEdits()
    failure = undefined
    message = ''
    try {
      message = (await write(api, view.view, what, form.exportName.trim() || null))?.message ?? ''
    } catch (reason) {
      failure = reason
    }
  }
  const problem = $derived(name.value?.problem)
</script>

<p class="hint">{t('TEXT_DataTransfer_Export_Hint')}</p>
<Section title={t('TEXT_DataTransfer_Header_Export_Scope')} tip={t('TEXT_DataTransfer_Header_Export_Scope_TT')}>
  <Select
    value={String(what.scope)}
    options={scopeOptions()}
    onselect={(value) => settings.set({ TextEditor_DataTransfer_Export_Scope: Number(value) })}
    label={t('TEXT_DataTransfer_Header_Export_Scope')}
  />
</Section>
<Section title={t('TEXT_DataTransfer_Header_Export_Type')} tip={t('TEXT_DataTransfer_Header_Export_Type_TT')}>
  <Select
    value={String(what.filter)}
    options={filterOptions()}
    onselect={(value) => settings.set({ TextEditor_DataTransfer_Export_Filter: Number(value) })}
    label={t('TEXT_DataTransfer_Header_Export_Type')}
  />
</Section>
<Section title={t('TEXT_DataTransfer_Header_Export_Directory')} tip={t('TEXT_DataTransfer_Header_Export_Directory_TT')}>
  <TextField
    value={custom}
    label={t('TEXT_DataTransfer_Header_Export_Directory')}
    placeholder={t('TEXT_DataTransfer_Export_Directory_Hint')}
    oncommit={setFolder}
  />
  <p>{t('TEXT_DataTransfer_Export_Directory_Resolved', folder.value ?? '')}</p>
  <div class="buttons">
    <Button tip={t('TEXT_DataTransfer_Action_Set_Export_Directory_TT')} onclick={() => run(pick())}>
      {t('TEXT_DataTransfer_Action_Set_Export_Directory')}
    </Button>
    <Button
      tip={t('TEXT_DataTransfer_Action_Open_Export_Directory_TT')}
      disabled={!folder.value}
      onclick={() => run(platform.openFolder(folder.value ?? ''))}
    >
      {t('TEXT_DataTransfer_Action_Open_Export_Directory')}
    </Button>
    <Button
      tip={t('TEXT_DataTransfer_Action_Clear_Export_Directory_TT')}
      disabled={!custom}
      onclick={() => setFolder('')}
    >
      {t('TEXT_DataTransfer_Action_Clear_Export_Directory')}
    </Button>
  </div>
</Section>
<Section title={t('TEXT_DataTransfer_Header_Export_Filename')} tip={t('TEXT_DataTransfer_Header_Export_Filename_TT')}>
  <TextField
    value={form.exportName}
    label={t('TEXT_DataTransfer_Header_Export_Filename')}
    placeholder={name.value?.name}
    oncommit={(text) => void (form.exportName = text)}
  />
</Section>
<Section title={t('TEXT_DataTransfer_Header_Actions')} tip={t('TEXT_DataTransfer_Header_Actions_TT')}>
  <div>
    <Button
      primary
      tip={t('TEXT_DataTransfer_Action_Export_TT')}
      disabled={problem ?? !name.value}
      onclick={() => void save()}
    >
      {t('TEXT_DataTransfer_Action_Export')}
    </Button>
  </div>
  {#if problem}<p class="warning">{problem}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
</Section>
{#if failure ?? name.error}<ErrorPanel error={failure ?? name.error} compact />{/if}
{#if form.output}
  {const title = $derived(t('TEXT_DataTransfer_Header_Output'))}
  <Section {title} tip={t('TEXT_DataTransfer_Header_Output_TT')}>
    <div class="output"><CodeTextBox value={form.output} label={title} readonly /></div>
    <div>
      <Button tip={t('TEXT_DataTransfer_Action_Copy_To_Clipboard_TT')} onclick={() => copyText(form.output)}>
        {t('TEXT_DataTransfer_Action_Copy_To_Clipboard')}
      </Button>
    </div>
  </Section>
{/if}

<style>
  .output {
    display: flex;
    flex-direction: column;
    height: 16rem;
  }
</style>
