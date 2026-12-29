<!-- Where to merge from: another project of the same game, the folder of a mod, or a file. -->
<script lang="ts">
  import { callApp, platform, resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Section, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { SourceKind } from './types'
  import Choice from './Choice.svelte'
  import { folderOf, startIn, type FolderSetting } from './folder'
  import type { MergeForm } from './state.svelte'

  interface Props {
    form: MergeForm
    kind: SourceKind
    sources: SourceKind[]
    prefix?: string
    /** What can be chosen in the dialog for a file. */
    extensions: string[]
    /** Where the dialogs open: they remember it by this name. */
    place: string
    folder?: FolderSetting
    onkind: (kind: SourceKind) => void
    /** Something else was chosen, so the plan is one of the past. */
    onchanged: () => void
  }

  let { form, kind, extensions, place, folder, onkind, onchanged, sources, prefix }: Props = $props()

  const api = useProject()
  const list = resource(() => callApp('project/list'), { outdated: ({ kind }) => kind === 'projects-changed' })
  const own = $derived.by(() => {
    const guid = list.value?.open.find(({ id }) => id === api.id)?.guid
    return list.value?.projects.find(({ configuration }) => configuration.guid === guid)
  })
  const others = $derived(list.value?.projects.filter((other) => own && other !== own && other.game === own.game) ?? [])

  function choose(what: 'project' | 'folder' | 'file' | 'transfer', value: string | null, looseFolder = false) {
    if (value === null || form[what] === value) return
    if (folder && what !== 'project') {
      const directory = what === 'folder' || looseFolder ? value : folderOf(value)
      void callApp('settings/set', { values: { [folder]: directory } }).catch(report)
    }
    form[what] = value
    onchanged()
  }
  function key(kind: SourceKind, part: 'Source' | 'Browse') {
    if (prefix === 'FX_Merge') {
      if (kind === 'File') return part === 'Source' ? 'FX_Merge_Source_Binder' : 'FX_Merge_Browse_Binder'
      if (kind === 'Transfer') return part === 'Source' ? 'FX_Merge_Source_Loose' : 'FX_Merge_Browse_Loose_File'
    }
    if (prefix === 'MAT_Merge' && kind === 'File') {
      return part === 'Source' ? 'MAT_Merge_Source_MaterialFile' : 'MAT_Merge_Browse_Material'
    }
    if (prefix === 'MAT_Merge' && kind === 'Transfer') {
      return part === 'Source' ? 'MAT_Merge_Source_JsonExport' : 'MAT_Merge_Browse_Json'
    }
    return `${prefix ?? 'TEXT_TextMerge'}_${part}_${!prefix && kind === 'File' ? 'Json' : kind}`
  }
  const button = $derived(key(kind, 'Browse'))
  const path = $derived(kind === 'Folder' ? form.folder : kind === 'Transfer' ? form.transfer : form.file)
  const kinds = $derived(sources.map((value) => ({ value, key: key(value, 'Source') })))
  const pick = async (looseFolder = false) => {
    const origin = form
    const source = kind
    const title = t(looseFolder ? 'FX_Merge_Browse_Loose_Folder' : button)
    const selected = kind === 'Transfer' ? 'transfer' : 'file'
    const directory = kind === 'Folder' || looseFolder
    const start = await startIn(folder, `${place}-${directory ? 'folder' : selected}`)
    if (origin !== form || source !== kind) return
    if (directory) {
      const result = await platform.pickFolder({ title, ...start })
      if (origin === form && source === kind) choose(looseFolder ? 'transfer' : 'folder', result, looseFolder)
    } else {
      const allowed = selected === 'transfer' ? (prefix === 'FX_Merge' ? ['fxr', 'ffx', 'dcx'] : ['json']) : extensions
      const filters = [{ name: allowed.join(', ').toUpperCase(), extensions: allowed }]
      const file = await platform.pickFile({ title, filters, ...start })
      if (origin === form && source === kind) choose(selected, file)
    }
  }
</script>

<Section
  title={t('TEXT_TextMerge_Header_Target_Project')}
  tip={t(prefix ? 'MERGE_Header_Target_Project_TT' : 'TEXT_TextMerge_Header_Target_Project_TT')}
>
  <Choice
    label={t('TEXT_TextMerge_Header_Target_Project')}
    value={kind}
    options={kinds.map(({ value, key }) => ({ value, label: t(key), tip: t(`${key}_TT`) }))}
    onselect={onkind}
  />
  {#if kind !== 'Project'}
    <div class="path">
      <Button tip={t(`${button}_TT`)} onclick={() => void pick().catch(report)}>{t(button)}</Button>
      {#if prefix === 'FX_Merge' && kind === 'Transfer'}
        <Button tip={t('FX_Merge_Browse_Loose_Folder_TT')} onclick={() => void pick(true).catch(report)}>
          {t('FX_Merge_Browse_Loose_Folder')}
        </Button>
      {/if}
      <span class="kit-cut" title={path}>{path || t('TEXT_TextMerge_No_Path')}</span>
    </div>
  {:else if list.error}
    <ErrorPanel error={list.error} compact />
  {:else if others.length}
    <div class="projects">
      <Choice
        label={t('TEXT_TextMerge_Source_Project')}
        value={form.project}
        options={others.map(({ configuration: { guid, name, projectPath } }) => ({
          value: guid,
          label: name,
          tip: projectPath,
        }))}
        onselect={(guid) => choose('project', guid)}
      />
    </div>
  {:else if list.value}
    <p>{t('TEXT_TextMerge_No_Projects')}</p>
  {/if}
</Section>

<style>
  .path {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .projects {
    max-height: 10rem;
    overflow-y: auto;
  }

  .projects :global(.choice) {
    flex-direction: column;
  }
</style>
