<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { platform, resource, useProject } from '$lib/api'
  import {
    Button,
    Checkbox,
    ErrorPanel,
    IconButton,
    Progress,
    SearchField,
    Section,
    Select,
    Tabs,
    TextField,
    confirm,
    t,
  } from '$lib/kit'
  import type {
    AnalyseParams,
    DirectMergeSource,
    ParamMergeSources,
    ParamMergeStrategy,
    ParamResolution,
  } from '../../../bindings/ed-param/merge'
  import { Worker } from '../delta_patcher/shared.svelte'
  import Resolution from './Resolution.svelte'
  import Strategy from './Strategy.svelte'

  const api = useProject()
  const work = new Worker(api)
  let tab = $state('mods')
  let strategy = $state<ParamMergeStrategy>('StopOnConflict')
  let available = $state.raw<ParamMergeSources>()
  let sources = $state.raw<DirectMergeSource[]>([])
  let patches = $state.raw<string[]>([])
  let includeProject = $state(true)
  let autoUpgrade = $state(true)
  let output = $state('')
  let patch = $state('auto_merged')
  let project = $state('')
  let id = $state<number>()
  let preparing = $state(false)
  let exporting = $state(false)
  let done = $state('')
  let search = $state('')
  let unresolved = $state(false)
  let first = $state(0)
  let generation = 0
  const count = 25
  const filters = [{ name: 'regulation.bin, Data0.bdt', extensions: ['bin', 'bdt'] }]
  const query = resource(
    async () => (id ? api.call('param/merge/state', { id, search, unresolved, first, count }) : null),
    {
      outdated: (event) => event.kind === 'doc-changed' && event.project === api.id,
    },
  )
  const plan = $derived(id ? query.value : undefined)
  const direct = $derived(tab === 'mods')
  const enough = $derived((direct ? sources.length + Number(includeProject) : patches.length) >= 2)
  const canApply = $derived(!query.error && plan && !plan.unresolved && !plan.stale && !preparing)
  const projects = $derived(
    available?.projects.filter((p) => !sources.some((s) => s.kind === 'Project' && p.guid === s.guid)) ?? [],
  )

  function clear() {
    generation++
    const old = id
    id = undefined
    done = ''
    first = 0
    search = ''
    unresolved = false
    if (old) void api.call('param/merge/clear', { id: old }).catch(() => {})
    if (preparing) work.cancel()
  }

  const read = () =>
    work.attempt(async () => {
      const next = await work.run((options) => api.startTask('param/merge/sources', null, options))
      if (!available) {
        sources = next.sources
        output = next.output
      }
      available = next
      const names = new Set(next.patches.map((item) => item.name))
      patches = patches.filter((name) => names.has(name))
      clear()
    })
  onMount(() => void read())
  onDestroy(() => {
    clear()
    work.end()
  })

  function saveConfig() {
    return work.attempt(() => api.call('param/merge/configure', { sources, output }))
  }
  function change(next: DirectMergeSource[]) {
    sources = next
    clear()
    void saveConfig()
  }
  function move(index: number, by: number) {
    const next = [...sources]
    const [source] = next.splice(index, 1)
    if (by && source) next.splice(index + by, 0, source)
    change(next)
  }
  const sourceName = (s: DirectMergeSource) =>
    s.kind === 'File'
      ? s.path
      : (available?.projects.find((p) => p.guid === s.guid)?.name ?? t('PARAM_Merge_Unknown_Source'))
  function pickSources() {
    void work.attempt(async () => {
      const files = await platform.pickFiles({
        title: t('PARAM_DirectMerge_Select_Regulation'),
        filters,
        place: 'param-merge',
      })
      if (!files?.length) return
      const add = files.filter((path) => !sources.some((s) => s.kind === 'File' && s.path === path))
      change([...sources, ...add.map((path) => ({ kind: 'File' as const, path }))])
    })
  }
  function setOutput(value: string) {
    output = value
    void saveConfig()
  }
  function pickOutput() {
    void work.attempt(async () => {
      const path = await platform.pickSavePath({
        title: t('PARAM_DirectMerge_Select_Output_Regulation'),
        filters,
        place: 'param-merge-output',
      })
      if (path) setOutput(path)
    })
  }
  function policy(next: ParamMergeStrategy) {
    strategy = next
    if (id) {
      generation++
      const args = { id, strategy }
      void work.attempt(async () => {
        await api.call('param/merge/strategy', args)
        first = 0
        query.refresh()
      })
    } else if (preparing) clear()
  }
  function analyse() {
    clear()
    const ours = generation
    const args: AnalyseParams = direct
      ? { kind: 'Direct', sources, includeProject, autoUpgrade, strategy }
      : { kind: 'Deltas', patches, strategy }
    void work.attempt(async () => {
      if (ours !== generation) return
      preparing = true
      try {
        const result = await work.run((options) => api.startTask('param/merge/analyse', args, options))
        if (ours === generation) id = result
        else await api.call('param/merge/clear', { id: result })
      } finally {
        preparing = false
      }
    })
  }
  async function choose(index: number, resolution: ParamResolution) {
    if (!id) return
    generation++
    const args = { id, index, resolution }
    await api.call('param/merge/choose', args)
    if (unresolved && plan?.rows.length === 1 && first > 0) first -= count
    query.refresh()
  }
  function write(regulation: boolean) {
    if (!id || !canApply || exporting) return
    const args = { id, regulation, name: regulation ? output : patch }
    const ours = generation
    const current = () =>
      id === args.id && ours === generation && canApply && args.name === (regulation ? output : patch)
    done = ''
    exporting = true
    void work
      .attempt(async () => {
        if (!current()) return
        const review = await work.run((options) => api.startTask('param/merge/review-export', args, options))
        if (!current()) return
        if (review.question !== null) {
          const accepted = await confirm({
            title: t('PARAM_DeltaPatcher_Export_Modal_Name'),
            text: review.question,
            accept: t('PARAM_DeltaPatcher_Overwrite'),
            danger: true,
          })
          if (!accepted || !current()) return
        }
        const request = { ...args, review: review.id, overwrite: review.question !== null }
        await work.run((options) => api.startTask('param/merge/export', request, options))
        if (current())
          done = t(
            regulation ? 'PARAM_DirectMerge_Merged_Regulation' : 'PARAM_DirectMerge_Saved_Merged_Changes',
            args.name,
          )
      })
      .finally(() => (exporting = false))
  }
  function apply() {
    if (!id) return
    const args = { id }
    void work.attempt(async () => {
      await work.run((options) => api.startTask('param/merge/import', args, options))
      id = undefined
      done = t('PARAM_DirectMerge_Imported_Merged_Changes')
    })
  }
</script>

<Tabs
  bind:selected={tab}
  onselect={clear}
  label={t('PARAM_Merger_Header')}
  tabs={[
    { id: 'mods', label: t('PARAM_Merge_Tab_Mods'), tip: t('PARAM_Merger_Hint') },
    { id: 'patches', label: t('PARAM_Merge_Tab_Patches'), tip: t('PARAM_DeltaMerge_Hint') },
  ]}
>
  {#snippet children(tabName)}
    <div class="body">
      <Strategy value={strategy} onchange={policy} />
      <Section title={t('PARAM_DirectMerge_Sources_Header')} tip={t('PARAM_DirectMerge_Sources_Header_TT')}>
        {#if tabName === 'mods'}
          <Checkbox
            checked={includeProject}
            onchange={(value) => {
              includeProject = value
              clear()
            }}
            tip={t('PARAM_DirectMerge_Include_Project_TT')}
          >
            {t('PARAM_DirectMerge_Include_Project')}
          </Checkbox>
          <Checkbox
            checked={autoUpgrade}
            onchange={(value) => {
              autoUpgrade = value
              clear()
            }}
            tip={t('PARAM_DirectMerge_Apply_ParamVer_AutoUpgrade_TT')}
          >
            {t('PARAM_DirectMerge_Apply_ParamVer_AutoUpgrade')}
          </Checkbox>
          {#if includeProject}<span>{t('PARAM_DirectMerge_Source_Project_Row', 1)}</span>{/if}
          {#each sources as source, index (index)}
            {const name = $derived(sourceName(source))}
            <div class="source">
              <span class="kit-cut" title={name}>{index + 1 + Number(includeProject)} · {name}</span>
              <IconButton
                icon="ArrowUp"
                label={t('PARAM_Merge_Move_Up', name)}
                disabled={!index}
                onclick={() => move(index, -1)}
              />
              <IconButton
                icon="ArrowDown"
                label={t('PARAM_Merge_Move_Down', name)}
                disabled={index === sources.length - 1}
                onclick={() => move(index, 1)}
              />
              <IconButton icon="Minus" label={t('PARAM_Merge_Remove', name)} onclick={() => move(index, 0)} />
            </div>
          {/each}
          <div class="line">
            {#if projects.length}
              <Select
                value={project}
                label={t('PARAM_DirectMerge_Source_Type_Project')}
                placeholder={t('PARAM_DirectMerge_Select_Project_Hint')}
                options={projects.map((p) => ({ value: p.guid, label: p.name }))}
                onselect={(value) => void (project = value)}
              />
              <Button
                icon="Plus"
                disabled={!project}
                onclick={() => {
                  change([...sources, { kind: 'Project', guid: project }])
                  project = ''
                }}
              >
                {t('PARAM_Merge_Pick_Project')}
              </Button>
            {:else if available && !available.filesSupported && !sources.length}
              <span>{t('PARAM_DirectMerge_No_Other_Projects')}</span>
            {/if}
            {#if available?.filesSupported}<Button icon="FolderOpen" onclick={pickSources}>
                {t('PARAM_Merge_Pick_Files')}
              </Button>{/if}
          </div>
        {:else}
          <div class="patches">
            {#each available?.patches ?? [] as { name, version, compatibility } (name)}
              <Checkbox
                checked={patches.includes(name)}
                onchange={(checked) => {
                  clear()
                  patches = checked ? [...patches, name] : patches.filter((p) => p !== name)
                }}
              >
                {patches.includes(name) ? String(patches.indexOf(name) + 1) + ' · ' : ''}{name} [{version}]{#if compatibility === 'OtherGame'}{t(
                    'PARAM_AutoMerge_Delta_Merge_Diff_Game',
                  )}{:else if compatibility === 'OtherVersion'}{t('PARAM_AutoMerge_Delta_Merge_Diff_Param_Ver')}{/if}
              </Checkbox>
            {:else}
              {#if available}<p>{t('PARAM_Merge_Patches_Empty')}</p>{/if}
            {/each}
          </div>
        {/if}
        <div class="line">
          <Button primary disabled={!enough ? t('PARAM_Merge_Need_Two') : preparing} onclick={analyse}>
            {t(direct ? 'PARAM_DirectMerge_Analyze_Regulation_Files' : 'PARAM_AutoMerge_Analyze_Delta_Merge_Action')}
          </Button>
          <Button disabled={preparing} onclick={() => void read()}>{t('PARAM_Merge_Refresh')}</Button>
        </div>
      </Section>
      {#if work.progress}<Progress
          value={work.progress.progress}
          label={work.progress.title}
          message={work.progress.message}
          oncancel={work.cancel}
        />{/if}
      {#if work.error || query.error}<ErrorPanel error={work.error ?? query.error} compact />{/if}
      {#if done}<p role="status">{done}</p>{/if}
      {#if plan}
        {const summary = $derived(plan.summary)}
        <Section title={t('PARAM_AutoMerge_Merge_Summary_Header')}>
          {#each plan.sources as item, index (index)}
            <span>{t('PARAM_Merge_Analyzed', item.name, item.originalVersion, item.changed, item.params)}</span>
          {/each}
          <span>
            {t('PARAM_AutoMerge_Summary_Rows_Merged', summary.safeRows)} · {t(
              'PARAM_AutoMerge_Summary_Safe_Field_Changes',
              summary.safeFields,
            )}
          </span>
          <span>{t('PARAM_AutoMerge_Summary_Identical_Fields', summary.identicalFields)}</span>
          <span>{t('PARAM_AutoMerge_Summary_Groups_Merged', summary.safeGroups, summary.identicalGroups)}</span>
          <strong>
            {t(
              'PARAM_AutoMerge_Summary_Conflicts_Resolved_Unresolved',
              plan.conflicts,
              plan.conflicts - plan.unresolved,
              plan.unresolved,
            )}
          </strong>
          {#each plan.warnings as message, index (index)}<span>{message}</span>{/each}
          {#if plan.stale}<p role="alert">{t('PARAM_Merge_Stale')}</p>{/if}
        </Section>
        {#if plan.conflicts}
          <Section title={t('PARAM_AutoMerge_ConflictEditor_Header', plan.conflicts)}>
            <SearchField
              value={search}
              label={t('PARAM_AutoMerge_ConflictEditor_Filter')}
              placeholder={t('PARAM_AutoMerge_ConflictEditor_Filter_Hint')}
              onfilter={(text) => {
                first = 0
                search = text
              }}
            />
            <Checkbox
              checked={unresolved}
              onchange={(value) => {
                first = 0
                unresolved = value
              }}
            >
              {t('PARAM_AutoMerge_ConflictEditor_Unresolved_Only')}
            </Checkbox>
            {#if plan.filtered > count || first}
              <div class="line">
                <IconButton
                  icon="ChevronLeft"
                  label={t('PARAM_Merge_Previous_Page')}
                  disabled={!first}
                  onclick={() => (first = Math.max(0, first - count))}
                />
                {t(
                  'PARAM_AutoMerge_ConflictEditor_Page',
                  Math.floor(first / count) + 1,
                  Math.ceil(plan.filtered / count),
                  plan.filtered,
                )}
                <IconButton
                  icon="ChevronRight"
                  label={t('PARAM_Merge_Next_Page')}
                  disabled={first + count >= plan.filtered}
                  onclick={() => (first += count)}
                />
              </div>
            {/if}
            {#each plan.rows as row (row.index)}<Resolution {row} onchange={choose} />{/each}
          </Section>
        {/if}
        <Section title={t('PARAM_DirectMerge_Output_Header')}>
          <Button primary disabled={!canApply || exporting} onclick={apply}>
            {t('PARAM_DirectMerge_Import_Merged_Changes')}
          </Button>
          <div class="line">
            <TextField
              value={patch}
              label={t('PARAM_AutoMerge_Delta_Merge_Output_Filename_Header')}
              oncommit={(text) => void (patch = text)}
            />
            <Button disabled={!canApply || exporting || !patch.trim()} onclick={() => write(false)}>
              {t('PARAM_DirectMerge_Save_Merged_Delta')}
            </Button>
          </div>
          {#if available?.filesSupported && direct}
            <div class="line">
              <TextField
                value={output}
                label={t('PARAM_DirectMerge_OutputPath')}
                placeholder={t('PARAM_DirectMerge_OutputPath_Hint')}
                oncommit={setOutput}
              />
              <Button onclick={pickOutput}>{t('PARAM_DirectMerge_Select_Path')}</Button>
              <Button disabled={!canApply || exporting || !output.trim()} onclick={() => write(true)}>
                {t('PARAM_DirectMerge_Build_Regulation_Action')}
              </Button>
            </div>
          {/if}
        </Section>
      {/if}
    </div>
  {/snippet}
</Tabs>

<style>
  .body {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    overflow: auto;
    min-height: 0;
    gap: 0.65rem;
    padding: 0.45rem;
    width: 100%;
  }
  .line,
  .source {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }
  .line {
    flex-wrap: wrap;
  }
  .line :global(.kit-field),
  .line :global(input) {
    min-width: 6rem;
    flex: 1;
  }
  .source span {
    flex: 1;
    min-width: 0;
  }
  .patches {
    display: grid;
    gap: 0.28rem;
    max-height: 18rem;
    overflow: auto;
  }
  p {
    margin: 0;
  }
</style>
