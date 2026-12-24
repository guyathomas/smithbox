<!-- The exports that are there, and how the chosen one is imported. -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, Checkbox, ContextMenu, ErrorPanel, Select, t, tooltip, type MenuItem } from '$lib/kit'
  import type { StoredTexts } from '../../../bindings/ed-text/tools'
  import { run, settingsOf, useText } from '../ui/shared.svelte'
  import { importFile, importTexts } from './actions'
  import { Mode, modeOptions, scopeOptions } from './options'
  import RenameDialog from './RenameDialog.svelte'
  import Section from './Section.svelte'
  import { exportsOf, type Forms } from './state.svelte'
  import { missing } from './scope'

  let { form }: { form: Forms } = $props()

  const text = useText()
  const { api, view } = text
  const settings = settingsOf([
    'TextEditor_DataTransfer_Import_Scope',
    'TextEditor_DataTransfer_Import_Mode',
    'TextEditor_DataTransfer_Preview_Imports',
    'TextEditor_DataTransfer_Export_Directory',
  ])
  const how = $derived({
    scope: settings.values.TextEditor_DataTransfer_Import_Scope ?? 0,
    mode: settings.values.TextEditor_DataTransfer_Import_Mode ?? 0,
  })
  const exports = exportsOf(api)
  // Another export folder has other files
  const folder = $derived(settings.values.TextEditor_DataTransfer_Export_Directory)
  $effect(() => {
    void folder
    void exports.refresh()
  })

  const chosen = $derived(exports.list.find(({ path }) => path === form.chosen))
  const shown = $derived(text.panel?.container)
  const reason = $derived(missing(text.panel, how.scope))
  let renaming = $state.raw<StoredTexts>()
  let failure = $state.raw<unknown>()

  async function act(what: () => Promise<unknown>) {
    failure = undefined
    try {
      await what()
    } catch (reason) {
      failure = reason
    }
  }
  const importStored = ({ path }: StoredTexts) => act(() => importTexts(api, view.view, { kind: 'File', path }, how))
  const reveal = ({ path }: StoredTexts) => run(platform.revealFile(path))
  const archive = ({ path }: StoredTexts) =>
    act(async () => {
      await api.startTask('text/exports/archive', { path }).done
      await exports.refresh()
    })

  /** From another container or language than the one that is shown. */
  const isOther = ({ container, language }: StoredTexts) =>
    !!shown && !!container && (container !== shown.name || (!!language && language !== shown.language))
  const unknown = () => t('TEXT_DataTransfer_Source_Unknown')
  const about = (stored: StoredTexts) =>
    isOther(stored) && shown
      ? t(
          'TEXT_DataTransfer_Source_Mismatch_TT',
          stored.container ?? unknown(),
          stored.language ?? unknown(),
          shown.name,
          shown.languageName,
        )
      : stored.path

  const item = (key: string, onselect: () => void, disabled: string | false = false): MenuItem => ({
    label: t(`TEXT_DataTransfer_Action_${key}`),
    tip: t(`TEXT_DataTransfer_Action_${key}_TT`),
    disabled,
    onselect,
  })
  const menu = (): MenuItem[] =>
    chosen
      ? [
          item('Import_Selected', () => run(importStored(chosen)), reason ?? false),
          '-',
          item('Show_In_Folder', () => reveal(chosen)),
          item('Rename_Export', () => void (renaming = chosen)),
          item('Archive_Export', () => run(archive(chosen))),
        ]
      : []

  function key(event: KeyboardEvent) {
    const at = exports.list.findIndex(({ path }) => path === form.chosen)
    const steps: Record<string, number> = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: exports.list.length - 1 }
    if (event.key === 'Enter' && chosen && !reason) void importStored(chosen)
    else if (!(event.key in steps)) return
    event.preventDefault()
    const next = exports.list[steps[event.key] ?? at]
    if (!next) return
    form.chosen = next.path
    box?.children[exports.list.indexOf(next)]?.scrollIntoView({ block: 'nearest' })
  }
  let box = $state<HTMLElement>()
</script>

<p class="hint">{t('TEXT_DataTransfer_Import_Hint')}</p>
<Section title={t('TEXT_DataTransfer_Header_Import_Scope')} tip={t('TEXT_DataTransfer_Header_Import_Scope_TT')}>
  <Select
    value={String(how.scope)}
    options={scopeOptions()}
    onselect={(value) => settings.set({ TextEditor_DataTransfer_Import_Scope: Number(value) })}
    label={t('TEXT_DataTransfer_Header_Import_Scope')}
  />
</Section>
<Section title={t('TEXT_DataTransfer_Header_Import_Type')} tip={t('TEXT_DataTransfer_Header_Import_Type_TT')}>
  <Select
    value={String(how.mode)}
    options={modeOptions()}
    onselect={(value) => settings.set({ TextEditor_DataTransfer_Import_Mode: Number(value) })}
    label={t('TEXT_DataTransfer_Header_Import_Type')}
  />
  <p>{t(`TEXT_DataTransfer_Import_Mode_${how.mode === Mode.Replace ? 'Replace' : 'Append'}_Desc`)}</p>
  <Checkbox
    checked={settings.values.TextEditor_DataTransfer_Preview_Imports ?? false}
    onchange={(on) => settings.set({ TextEditor_DataTransfer_Preview_Imports: on })}
    tip={t('TEXT_ImportPreview_Option_Preview_TT')}
  >
    {t('TEXT_ImportPreview_Option_Preview')}
  </Checkbox>
</Section>
<Section title={t('TEXT_DataTransfer_Header_Import_Sources')} tip={t('TEXT_DataTransfer_Header_Import_Sources_TT')}>
  {#if exports.list.length}
    <ContextMenu label={t('TEXT_DataTransfer_Header_Import_Sources')} items={menu}>
      <!-- The options are chosen with the arrow keys of the list -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="exports"
        role="listbox"
        tabindex="0"
        aria-label={t('TEXT_DataTransfer_Header_Import_Sources')}
        aria-activedescendant={chosen ? `export-${view.view}-${exports.list.indexOf(chosen)}` : undefined}
        bind:this={box}
        onkeydown={key}
      >
        {#each exports.list as stored, at (stored.path)}
          <div
            class="export"
            role="option"
            tabindex="-1"
            id="export-{view.view}-{at}"
            aria-selected={stored === chosen}
            onclick={() => (form.chosen = stored.path)}
            oncontextmenucapture={() => (form.chosen = stored.path)}
            ondblclick={() => !reason && importStored(stored)}
            {@attach tooltip({ text: about(stored), wide: true })}
          >
            <span class="kit-cut">{stored.name}</span>
            <span class={['kit-cut', 'more', { warning: isOther(stored) }]}>
              {[
                stored.container ? `${stored.container} (${stored.language ?? unknown()})` : unknown(),
                t('TEXT_DataTransfer_Size_Value', stored.files, stored.entries),
                stored.date,
                t(`TEXT_DataTransfer_Folder_${stored.inProject ? 'Project' : 'Custom'}`),
              ].join(' · ')}
            </span>
          </div>
        {/each}
      </div>
    </ContextMenu>
  {:else}
    <p>{t('TEXT_Importer_No_Exported_Text')}</p>
  {/if}
  <div class="buttons">
    <Button
      disabled={!chosen}
      tip={t('TEXT_DataTransfer_Action_Show_In_Folder_TT')}
      onclick={() => chosen && reveal(chosen)}
    >
      {t('TEXT_DataTransfer_Action_Show_In_Folder')}
    </Button>
    <Button disabled={!chosen} tip={t('TEXT_DataTransfer_Action_Rename_Export_TT')} onclick={() => (renaming = chosen)}>
      {t('TEXT_DataTransfer_Action_Rename_Export')}
    </Button>
    <Button
      disabled={!chosen}
      tip={t('TEXT_DataTransfer_Action_Archive_Export_TT')}
      onclick={() => chosen && archive(chosen)}
    >
      {t('TEXT_DataTransfer_Action_Archive_Export')}
    </Button>
    <Button tip={t('TEXT_DataTransfer_Action_Refresh_Sources_TT')} onclick={() => exports.refresh()}>
      {t('TEXT_DataTransfer_Action_Refresh_Sources')}
    </Button>
  </div>
</Section>
<Section title={t('TEXT_DataTransfer_Header_Actions')} tip={t('TEXT_DataTransfer_Header_Actions_TT')}>
  <div class="buttons">
    <Button
      primary
      tip={t('TEXT_DataTransfer_Action_Import_Selected_TT')}
      disabled={reason ?? (!chosen && t('TEXT_DataTransfer_Log_No_Source_Selected'))}
      onclick={() => chosen && importStored(chosen)}
    >
      {t('TEXT_DataTransfer_Action_Import_Selected')}
    </Button>
    <Button
      tip={t('TEXT_DataTransfer_Action_Import_From_File_TT')}
      disabled={reason ?? false}
      onclick={() => act(() => importFile(api, view.view, how))}
    >
      {t('TEXT_DataTransfer_Action_Import_From_File')}
    </Button>
    <Button
      tip={t('TEXT_DataTransfer_Action_Import_From_Clipboard_TT')}
      disabled={reason ?? false}
      onclick={() => act(() => importTexts(api, view.view, { kind: 'Clipboard' }, how))}
    >
      {t('TEXT_DataTransfer_Action_Import_From_Clipboard')}
    </Button>
  </div>
  {#if reason}<p class="warning">{reason}</p>{/if}
</Section>
{#if failure ?? exports.job.error}<ErrorPanel error={failure ?? exports.job.error} compact />{/if}

{#if renaming}
  <RenameDialog
    {api}
    stored={renaming}
    onrenamed={(path) => {
      form.chosen = path
      void exports.refresh()
    }}
    onclose={() => (renaming = undefined)}
  />
{/if}

<style>
  .exports {
    max-height: 16rem;
    overflow-y: auto;
    border: 1px solid var(--kit-line);
  }

  .export {
    display: flex;
    flex-direction: column;
    padding: 0.2rem 0.4rem;
  }

  .export:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .export[aria-selected='true'] {
    background: var(--ImGui_Selection);
  }

  .more:not(.warning) {
    color: var(--kit-muted);
  }
</style>
