<script lang="ts">
  import { onDestroy } from 'svelte'
  import { platform, projectApi, startAppTask, type ProjectApi } from '$lib/api'
  import { Button, Checkbox, EmptyState, ErrorPanel, Select, TextField, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { report, shell } from '$lib/shell'
  import type { DeveloperGenerator, DeveloperOutput } from '../../../bindings/ed-tools/developer'
  import Kit from './Kit.svelte'
  import Params from './Params.svelte'
  import Path from './Path.svelte'
  import Resources from './Resources.svelte'
  import Report from './Report.svelte'
  import Tasks from './Tasks.svelte'
  import { Worker } from './worker.svelte'

  const modes = [
    ['Script', 'DEV_PNL_Tab_Script'],
    ['Tasks', 'DEV_PNL_Tab_Task_Viewer'],
    ['Resources', 'DEV_PNL_Tab_Resource_Viewer'],
    ['Materials', 'DEV_PNL_Tab_Material_Definition_Dumper'],
    ['Dictionary', 'DEV_PNL_Tab_File_Dictionary_Generator'],
    ['Layout', 'DEV_PNL_Tab_World_Map_Generator'],
    ['Wiki', 'DEV_PNL_Tab_Doku_Wiki_Generator'],
    ['Validate', 'DEV_PNL_Tab_Validators'],
    ['Kit', 'DEV_KIT_Window_Name'],
  ] as const
  const choices = $derived(modes.map(([value, key]) => ({ value, label: t(key) })))
  let tab = $state('Script')
  const job = new Worker()
  const settings = liveSettings()
  let overwrite = $state(false)
  let binary = $state('')
  let scan = $state('')
  let list = $state('')
  let filter = $state('')
  let dlc = $state(false)
  const api = $derived(shell.selected === null ? null : projectApi(shell.selected))
  const folder = $derived(settings.value?.DEVKIT_DataPath_OutputFolder ?? '')
  const destination: DeveloperOutput = $derived({ folder, overwrite })
  const needsOutput = $derived(['Kit', 'Script', 'Materials', 'Dictionary', 'Layout'].includes(tab))
  const needsProject = $derived(['Resources', 'Materials', 'Wiki', 'Validate'].includes(tab))
  const blocked = $derived(job.running || !folder.trim())
  const materialLoaded = $derived(shell.stateOf('material')?.kind === 'Loaded')

  function change(value: string) {
    tab = value
    job.error = job.result = undefined
  }
  function generate(kind: DeveloperGenerator, source = '') {
    void job.run((options) => startAppTask('developer/generate', { kind, source, destination }, options))
  }
  function dump(current: ProjectApi, groups: boolean) {
    void job.run((options) => current.startTask('developer/materials', { groups, filter, destination }, options))
  }
  onDestroy(() => job.close())
</script>

<div class="dev">
  <div class="top">
    <Select
      label={t('DEV_Window_Developer_Panel')}
      value={tab}
      options={choices}
      disabled={job.running}
      onselect={change}
    />
    {#if needsProject && shell.project}
      <strong class="kit-cut">{shell.project.name}</strong>
    {/if}
  </div>
  {#if settings.error}
    <ErrorPanel error={settings.error} compact />
  {/if}
  {#if needsProject && !api}
    <EmptyState title={t('PROJECT_Tools_No_Selected_Project')} />
  {:else}
    {#if needsOutput}
      {#key tab}
        <Path
          label={t('DEV_Tool_Header_Output_Folder')}
          value={folder}
          disabled={job.running}
          onchange={(value) => job.save(settings.change({ DEVKIT_DataPath_OutputFolder: value }))}
        />
      {/key}
      <div class="actions">
        <Checkbox disabled={job.running} checked={overwrite} onchange={(value) => (overwrite = value)}>
          {t('DEV_Overwrite')}
        </Checkbox>
        <Button disabled={!folder.trim()} onclick={() => void platform.openFolder(folder).catch(report)}>
          {t('DEV_Open_Output')}
        </Button>
      </div>
    {/if}
    <div class="body">
      {#if tab === 'Script'}
        <Path label={t('DEV_Game_Folder')} value={scan} disabled={job.running} onchange={(value) => (scan = value)} />
        <div class="actions">
          <Button disabled={blocked || !scan.trim()} onclick={() => generate('FileDictionary', scan)}>
            {t('DEV_Tool_Action_Generate_File_Dictionary')}
          </Button>
          <code>new_dict.json</code>
        </div>
        <Path
          label={t('DEV_Paramdef_Source')}
          value={binary}
          disabled={job.running}
          onchange={(value) => (binary = value)}
        />
        <div class="actions">
          <Button disabled={blocked || !binary.trim()} onclick={() => generate('ParamdefXml', binary)}>
            {t('DEV_Paramdef_Convert')}
          </Button>
        </div>
      {:else if tab === 'Dictionary'}
        <Path
          label={t('DEV_UXM_Source')}
          value={list}
          file
          disabled={job.running}
          onchange={(value) => (list = value)}
        />
        <div class="actions">
          <Button disabled={blocked || !list.trim()} onclick={() => generate('Uxm', list)}>
            {t('DEV_Tool_Action_Generate_File_Dictionary')}
          </Button>
        </div>
      {:else if tab === 'Layout'}
        <Checkbox disabled={job.running} checked={dlc} onchange={(value) => (dlc = value)}>
          {t('DEV_Tool_Checkbox_Generate_DLC_Map')}
        </Checkbox>
        <div class="actions">
          <Button disabled={blocked} onclick={() => generate(dlc ? 'DlcLayout' : 'Layout')}>
            {t('DEV_Tool_Action_Generate_Map')}
          </Button>
          <code>layout_export.txt</code>
        </div>
      {:else if tab === 'Tasks'}
        <Tasks />
      {:else if tab === 'Resources' && api}
        <Resources {api} />
      {:else if tab === 'Kit'}
        <Kit {settings} {destination} {job} />
      {:else if tab === 'Materials' && api}
        {const current = $derived(api)}
        <TextField
          label={t('DEV_Tool_Header_Material_Filter')}
          placeholder={t('DEV_Material_Filter')}
          value={filter}
          disabled={job.running}
          oncommit={(value) => (filter = value)}
        />
        <div class="actions">
          <Button disabled={blocked || !materialLoaded} onclick={() => dump(current, false)}>
            {t('DEV_Tool_Action_Dump_Material_Definitions')}
          </Button>
          <Button disabled={blocked} onclick={() => dump(current, true)}>
            {t('DEV_Tool_Action_Generate_Texture_Groups')}
          </Button>
        </div>
        {#if !materialLoaded}<p>{t('DEV_Material_Required')}</p>{/if}
      {:else if api}
        {#key tab + api.id}
          <Params {job} {api} wiki={tab === 'Wiki'} />
        {/key}
      {/if}
    </div>
  {/if}
  <Report {job} />
</div>

<style>
  .dev,
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--kit-gap);
    min-width: 0;
  }
  .dev {
    width: 100%;
    min-height: min(22rem, 56vh);
    padding: 0.2rem;
  }
  .body {
    border-top: 1px solid var(--kit-line);
    padding-block: 0.8rem;
  }
  .top {
    display: grid;
    align-items: center;
    grid-template-columns: minmax(14rem, 1fr) minmax(0, 1fr);
    gap: 1rem;
    margin-bottom: 0.3rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--kit-gap);
    align-items: center;
  }
  p {
    margin: 0.15rem 0;
  }
</style>
