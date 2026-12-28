<script lang="ts">
  import { callApp, resource, startAppTask } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Select, t } from '$lib/kit'
  import { changesSettings, type LiveSettings } from '$lib/settings'
  import { report } from '$lib/shell'
  import type { Settings } from '../../../bindings/sb-settings/settings'
  import type { DeveloperKitAction, DeveloperOutput } from '../../../bindings/ed-tools/developer'
  import Path from './Path.svelte'
  import type { Worker } from './worker.svelte'

  let { settings, destination, job }: { settings: LiveSettings; destination: DeveloperOutput; job: Worker } = $props()
  const status = resource(
    async () => {
      void job.round
      return await callApp('developer/kit')
    },
    { outdated: changesSettings },
  )
  const data = $derived(status.value)
  const show = $derived(settings.value?.DEVKIT_DisplayDataSources ?? true)
  const busy = $derived(job.running || status.loading)
  let chosen = $state('')
  const opened = $derived(data?.sources.filter((s) => s.entries !== null && !s.stale) ?? [])
  const choices = $derived(
    opened.map((row) => ({ value: row.key, label: t('PROJECT_Enum_ProjectType_' + row.key) + ' · ' + row.entries })),
  )
  const current = $derived(opened.find((row) => row.key === chosen) ?? opened[0])
  const configured = $derived(data?.sources.some((row) => path(row.key).trim()))
  const actions: DeveloperKitAction[] = ['Validate', 'SpeedTree', 'Grass', 'Edge', 'Havok', 'StripTrees', 'StripGrass']

  function key(game: string) {
    return ('DEVKIT_DataPath_' + game) as keyof Settings
  }
  function path(game: string) {
    return String(settings.value?.[key(game)] ?? '')
  }
  function change(game: string, value: string) {
    return job.save(settings.change({ [key(game)]: value }))
  }

  async function close() {
    await callApp('developer/kit/close')
    job.result = undefined
    status.refresh()
  }

  function run(kind: DeveloperKitAction) {
    if (!current || !data) return
    const { game } = current
    const { revision } = data
    void job.run((options) => startAppTask('developer/kit/export', { game, revision, kind, destination }, options))
  }
</script>

<div class="actions">
  <Checkbox
    checked={show}
    disabled={job.running}
    onchange={(on) => settings.change({ DEVKIT_DisplayDataSources: on }).catch(report)}
  >
    {t('DEV_KIT_Data_Sources_Header')}
  </Checkbox>
  <Button
    disabled={busy || !configured}
    onclick={() => void job.run((options) => startAppTask('developer/kit/open', null, options))}
  >
    {t('DEV_KIT_Action_Generate_Projects')}
  </Button>
  <Button
    disabled={busy || !data?.sources.some((row) => row.entries !== null)}
    onclick={() => void close().catch(report)}
  >
    {t('DEV_Release')}
  </Button>
</div>
{#if status.error}<ErrorPanel error={status.error} compact />{/if}
{#if show}
  <p>{t('DEV_Kit_Intro')}</p>
  <div class="sources">
    <Path
      label={t('DEV_KIT_Col_Data_Folder')}
      value={path('DataFolder')}
      disabled={job.running}
      onchange={(value) => change('DataFolder', value)}
    />
    {#each data?.sources ?? [] as row (row.game)}
      <Path
        label={t('PROJECT_Enum_ProjectType_' + row.key)}
        value={path(row.key)}
        disabled={job.running}
        onchange={(value) => change(row.key, value)}
      />
    {/each}
  </div>
{/if}
{#if data?.sources.some((row) => row.stale)}
  <span>{t('DEV_Source_Changed')}</span>
{/if}
{#if current}
  <Select
    label={t('DEV_Target')}
    options={choices}
    value={current.key}
    disabled={busy}
    onselect={(value) => {
      chosen = value
      job.result = undefined
    }}
  />
  <div class="actions">
    {#each actions as action}
      {#if current.key === 'ER' || !action.startsWith('Strip')}
        <Button disabled={busy || (action !== 'Havok' && !destination.folder.trim())} onclick={() => run(action)}>
          {t('DEV_Action_' + action)}
        </Button>
      {/if}
    {/each}
  </div>
  {#if current.key === 'ER'}
    <p>{t('DEV_Strip_Notice')}</p>
  {/if}
{:else if data}
  <span>{t('DEV_KIT_No_Projects_Generated_Hint')}</span>
{/if}

<style>
  .actions {
    display: flex;
    gap: var(--kit-gap);
    align-items: center;
    flex-wrap: wrap;
  }
  .sources {
    display: grid;
    gap: 0.4rem;
    padding-right: 0.45rem;
    max-height: 30vh;
    overflow: auto;
    scrollbar-gutter: stable;
  }
  p {
    margin: 0.2rem 0;
  }
</style>
