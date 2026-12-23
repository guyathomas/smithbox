<!-- What goes into a new patch. -->
<script lang="ts">
  import { callApp, platform, resource, useProject } from '$lib/api'
  import { afterSelecting, Button, Checkbox, ErrorPanel, Progress, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { ExportParams, ExportRows, PatchPreview } from '../../../bindings/ed-param/delta_patcher'
  import { panelOutdated, settingsOf } from '../ui_shell_lists/shared'
  import Preview from './Preview.svelte'
  import { failedAs, overwriting, Worker, type Form } from './shared.svelte'

  let { form }: { form: Form } = $props()

  const api = useProject()
  const view = useView()
  const work = new Worker()

  const ignoreTables = 'ParamEditor_DeltaPatcher_Export_Ignore_Indexed_Rows'
  const settings = settingsOf([ignoreTables])

  const answer = resource(() => api.call('param/rows/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  const panel = $derived(answer.value)
  const usesView = $derived(form.params === 'Selected' || form.rows === 'Selected')
  const blocked = $derived(usesView && panel?.param === null && t('PARAM_DeltaPatcher_Export_No_Param'))

  const choices = (prefix: string, values: (ExportParams | ExportRows)[]) =>
    values.map((value) => ({ value, label: t(`${prefix}_${value}`) }))

  /** A name that no file can have, and why. */
  let refused = $state.raw<{ name: string; reason: string }>()
  /** The name of the patch that was written. */
  let written = $state<string>()
  let shown = $state.raw<PatchPreview>()
  /** The user has agreed that the file of the preview is overwritten. */
  let agreed = false

  const preview = () =>
    work.attempt(async () => {
      written = refused = undefined
      const { name, tag, params, rows } = form
      const at = view.view
      try {
        shown = await overwriting((overwrite) => {
          agreed = overwrite
          const args = { view: at, name, tag, params, rows, overwrite }
          return afterSelecting(() => work.run((options) => api.startTask('param/delta/preview/export', args, options)))
        })
      } catch (error) {
        if (!failedAs(error, 'Invalid')) throw error
        refused = { name, reason: error.message }
      }
    })

  async function apply(preview: number) {
    const name = shown?.name
    // Another program can have made the file meanwhile
    const isWritten = await overwriting(async (overwrite) => {
      const args = { preview, overwrite: overwrite || agreed }
      await work.run((options) => api.startTask('param/delta/export', args, options))
      return true
    })
    if (!isWritten) return false
    written = name
  }

  const openFolder = () => work.attempt(async () => platform.openFolder(await api.startTask('param/delta/folder').done))
</script>

{#snippet title(key: string)}
  <span {@attach tooltip(t(`${key}_TT`))}>{t(key)}</span>
{/snippet}

<div class="export">
  <div class="field">
    {@render title('PARAM_DeltaPatcher_Header_Filename')}
    <TextField
      label={t('PARAM_DeltaPatcher_Header_Filename')}
      value={form.name}
      placeholder={t('PARAM_DeltaPatcher_Filename_Input_Hint')}
      error={refused?.name === form.name ? refused.reason : undefined}
      oncommit={(text) => void (form.name = text)}
    />
  </div>
  <div class="field">
    {@render title('PARAM_DeltaPatcher_Header_Tags')}
    <TextField
      label={t('PARAM_DeltaPatcher_Header_Tags')}
      value={form.tag}
      placeholder={t('PARAM_DeltaPatcher_Tags_Input_Hint')}
      oncommit={(text) => void (form.tag = text)}
    />
  </div>
  <div class="field">
    {@render title('PARAM_DeltaPatcher_Header_Param_Type')}
    <Select
      label={t('PARAM_DeltaPatcher_Header_Param_Type')}
      value={form.params}
      options={choices('PARAM_ENUM_DeltaExportMode', ['All', 'Selected'])}
      onselect={(value) => void (form.params = value as ExportParams)}
    />
  </div>
  <div class="field">
    {@render title('PARAM_DeltaPatcher_Header_Selection_Type')}
    <Select
      label={t('PARAM_DeltaPatcher_Header_Selection_Type')}
      value={form.rows}
      options={choices('PARAM_ENUM_DeltaSelectionMode', ['Modified', 'Selected', 'All'])}
      onselect={(value) => void (form.rows = value as ExportRows)}
    />
  </div>
  {#if usesView && panel}
    <p class="hint">
      {panel.param === null
        ? t('PARAM_DeltaPatcher_Export_No_Param')
        : t('PARAM_DeltaPatcher_Export_Selection', panel.paramName, panel.selected)}
    </p>
  {/if}
  <Checkbox
    checked={settings.values[ignoreTables] ?? true}
    onchange={(on) => callApp('settings/set', { values: { [ignoreTables]: on } })}
    tip={t('PARAM_DeltaPatcher_Checkbox_Ignore_Indexed_TT')}
  >
    {t('PARAM_DeltaPatcher_Checkbox_Ignore_Indexed')}
  </Checkbox>

  <div class="act">
    <Button
      primary
      icon="Upload"
      disabled={blocked}
      tip={t('PARAM_DeltaPatcher_Action_Export_Delta_TT')}
      onclick={() => void preview()}
    >
      {t('PARAM_DeltaPatcher_Action_Export_Delta')}...
    </Button>
    <Button
      icon="FolderOpen"
      tip={t('PARAM_DeltaPatcher_Action_Open_Delta_Folder_TT')}
      onclick={() => void openFolder()}
    >
      {t('PARAM_DeltaPatcher_Action_Open_Delta_Folder')}
    </Button>
  </div>
  {#if work.progress && !shown}
    <Progress
      value={work.progress.progress}
      label={work.progress.title}
      message={work.progress.message}
      oncancel={work.cancel}
    />
  {/if}
  {#if work.error}<ErrorPanel error={work.error} />{/if}
  {#if written !== undefined}<p role="status">{t('PARAM_DeltaPatcher_Log_Export_PASS', written)}</p>{/if}
</div>

<Preview
  preview={shown}
  title={t('PARAM_DeltaPatcher_Export_Preview_Modal')}
  accept={t('PARAM_DeltaPatcher_Preview_Action_Export')}
  {work}
  onapply={apply}
  onclose={() => (shown = undefined)}
/>

<style>
  .export {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.5rem 0.4rem;
  }

  .field {
    display: grid;
    grid-template-columns: minmax(6rem, 30%) minmax(0, 1fr);
    align-items: center;
    gap: 0.5rem;
  }

  p {
    margin: 0;
  }

  .hint {
    color: var(--kit-muted);
  }

  .act {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
