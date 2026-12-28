<script lang="ts">
  import { onDestroy } from 'svelte'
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
    TextField,
    t,
  } from '$lib/kit'
  import type { ParamMergeStrategy, ParamResolution } from '../../../bindings/ed-param/merge'
  import type { FullModFilter, FullModScope } from '../../../bindings/ed-tools/full_mod'
  import { Worker } from '../../param/delta_patcher/shared.svelte'
  import Strategy from '../../param/merge/Strategy.svelte'
  import Resolution from '../../param/merge/Resolution.svelte'
  import Entry from './Entry.svelte'
  import Summary from './Summary.svelte'

  const api = useProject()
  const work = new Worker(api)
  const count = 20
  let sources = $state.raw(['', ''])
  let strategy = $state<ParamMergeStrategy>('StopOnConflict')
  let entries = $state(true)
  let upgrade = $state(true)
  let ignore = $state(true)
  let report = $state(true)
  let output = $state<string>()
  let done = $state('')
  let id = $state<number>()
  let busy = $state(false)
  let first = $state(0)
  let text = $state('')
  let unresolved = $state(false)
  let page = $state('All')
  let disposed = false
  const files = $derived(page === 'Files')
  const filter: FullModFilter = $derived({
    text,
    unresolved,
    regulation: files || page === 'All' ? null : page === 'Regulation',
  })
  const query = resource(
    async () => (id === undefined ? null : api.call('project/full-mod/state', { id, first, count, files, filter })),
    {
      outdated: (event) => event.kind === 'doc-changed' && event.project === api.id,
    },
  )
  const plan = $derived(id !== undefined && query.value?.id === id ? query.value : undefined)
  const destination = $derived(output ?? plan?.suggestion ?? '')
  const enough = $derived(sources.filter((s) => s.trim()).length >= 2)
  const disabled = $derived(busy || !plan || plan.stale || query.loading || !!query.error)
  const canBuild = $derived(!disabled && !!destination.trim() && plan?.summary.unresolved === 0)

  function clear() {
    if (id !== undefined) void api.call('project/full-mod/forget', id).catch(() => {})
    id = undefined
    done = ''
    text = ''
    first = 0
    page = 'All'
    unresolved = false
  }
  onDestroy(() => {
    disposed = true
    clear()
    work.end()
  })
  function act(job: () => Promise<void>) {
    if (busy) return
    busy = true
    return work.attempt(job).finally(() => {
      busy = false
    })
  }
  function change(next: string[]) {
    sources = next
    clear()
  }
  function source(index: number, value: string) {
    const next = [...sources]
    next[index] = value
    change(next)
  }
  function move(index: number, by: number) {
    const next = [...sources]
    const [item] = next.splice(index, 1)
    if (by && item !== undefined) next.splice(index + by, 0, item)
    change(next)
  }
  function setOutput(value: string) {
    output = value
    done = ''
  }
  function browse(index?: number) {
    return act(async () => {
      const path = await platform.pickFolder({
        title: t('PARAM_ProjectMerge_Select_Project_Folder'),
        place: index === undefined ? 'full-mod-output' : 'full-mod-input',
      })
      if (!path || disposed) return
      if (index === undefined) setOutput(path)
      else source(index, path)
    })
  }
  function receive(result: number) {
    if (disposed) void api.call('project/full-mod/forget', result).catch(() => {})
    else id = result
  }
  function analyse() {
    const args = {
      sources,
      options: { strategy, merge_entries: entries, auto_upgrade: upgrade, ignore_metadata: ignore },
    }
    clear()
    return act(async () => {
      receive(await work.run((options) => api.startTask('project/full-mod/analyse', args, options)))
    })
  }
  function choose(scope: FullModScope, resolution: ParamResolution) {
    if (disabled || id === undefined) return
    const args = { id, scope, resolution }
    done = ''
    return act(async () => {
      receive(await work.run((options) => api.startTask('project/full-mod/choose', args, options)))
    })
  }
  function build() {
    if (!canBuild || id === undefined) return
    const args = { id, folder: destination, report }
    done = ''
    return act(async () => {
      const result = await work.run((options) => api.startTask('project/full-mod/build', args, options))
      done = t('PARAM_ProjectMerge_Merged_Mod', result)
    })
  }
  $effect(() => {
    if (plan && !query.loading && first && first >= plan.filtered)
      first = Math.max(0, Math.ceil(plan.filtered / count) - 1) * count
  })
</script>

<div class="body">
  {#if work.progress}
    <div class="row">
      <Progress
        label={t('PROJECT_Tools_Project_Merge')}
        value={work.progress.progress}
        message={work.progress.message}
      />
      <Button onclick={() => work.cancel()}>Cancel</Button>
    </div>
  {/if}
  {#if work.error ?? query.error}
    <ErrorPanel compact error={work.error ?? query.error} />
  {/if}
  <div class="contents" inert={busy}>
    <p class="hint">{t('PARAM_ProjectMerge_Hint')}</p>
    <Strategy
      value={strategy}
      onchange={(next) => {
        strategy = next
        clear()
      }}
    />
    <Section title={t('PARAM_ProjectMerge_Options_Header')} tip={t('PARAM_ProjectMerge_Options_Header_TT')}>
      <Checkbox
        checked={entries}
        tip={t('PARAM_ProjectMerge_Merge_By_Internal_Entry_TT')}
        onchange={(next) => {
          entries = next
          clear()
        }}
      >
        {t('PARAM_ProjectMerge_Merge_By_Internal_Entry')}
      </Checkbox>
      <Checkbox
        checked={upgrade}
        tip={t('PARAM_ProjectMerge_AutoUpgrade_Regulation_TT')}
        onchange={(next) => {
          upgrade = next
          clear()
        }}
      >
        {t('PARAM_ProjectMerge_AutoUpgrade_Regulation')}
      </Checkbox>
      <Checkbox
        checked={ignore}
        tip={t('PARAM_ProjectMerge_Merge_Metadata_TT')}
        onchange={(next) => {
          ignore = next
          clear()
        }}
      >
        {t('PARAM_ProjectMerge_Merge_Metadata')}
      </Checkbox>
      <Checkbox
        checked={report}
        tip={t('PARAM_ProjectMerge_Write_Merge_Report_TT')}
        onchange={(next) => {
          report = next
          done = ''
        }}
      >
        {t('PARAM_ProjectMerge_Write_Merge_Report')}
      </Checkbox>
    </Section>
    <Section title={t('PARAM_ProjectMerge_Sources_Header')} tip={t('PARAM_ProjectMerge_Sources_Header_TT')}>
      {#each sources as value, index (index)}
        <div class="source">
          <span>{index + 1}</span>
          <TextField
            label={t('PARAM_ProjectMerge_Source', index + 1)}
            {value}
            target={index}
            oncommit={(value, index) => source(index, value)}
          />
          <IconButton icon="FolderOpen" label={t('PARAM_ProjectMerge_Select_Path')} onclick={() => browse(index)} />
          <IconButton
            icon="ArrowUp"
            label={t('PARAM_Merge_Move_Up', index + 1)}
            disabled={!index}
            onclick={() => move(index, -1)}
          />
          <IconButton
            icon="ArrowDown"
            label={t('PARAM_Merge_Move_Down', index + 1)}
            disabled={index === sources.length - 1}
            onclick={() => move(index, 1)}
          />
          <IconButton
            icon="Minus"
            label={t('PARAM_ProjectMerge_Remove_Project_Source_TT')}
            disabled={sources.length <= 2}
            onclick={() => move(index, 0)}
          />
        </div>
      {/each}
      <div class="row">
        <Button
          icon="Plus"
          tip={t('PARAM_ProjectMerge_Add_Project_Source_TT')}
          onclick={() => change([...sources, ''])}
        >
          Add folder
        </Button>
        <Button
          tip={t('PARAM_ProjectMerge_Reset_Source_List_TT')}
          onclick={() => {
            change(['', ''])
            output = undefined
          }}
        >
          {t('PARAM_ProjectMerge_Reset_Source_List')}
        </Button>
      </div>
      <Button primary disabled={!enough || busy} tip={t('PARAM_ProjectMerge_Analyze_Mod_Folders_TT')} onclick={analyse}>
        {t('PARAM_ProjectMerge_Analyze_Mod_Folders')}
      </Button>
    </Section>
    <Section title={t('PARAM_ProjectMerge_Output_Header')} tip={t('PARAM_ProjectMerge_Output_Header_TT')}>
      <div class="destination">
        <TextField label={t('PARAM_ProjectMerge_Output_Folder')} value={destination} oncommit={setOutput} />
        <IconButton icon="FolderOpen" label={t('PARAM_ProjectMerge_Select_Path')} onclick={() => browse()} />
      </div>
      {#if plan}
        <Button primary disabled={!canBuild} tip={t('PARAM_ProjectMerge_Build_Merge_TT')} onclick={build}>
          {t('PARAM_ProjectMerge_Build_Merge')}
        </Button>
        {#if done}<p role="status">{done}</p>{/if}
        {#if plan.stale}<p class="warning">The project changed. Analyse the folders again.</p>
        {:else if plan.summary.unresolved}<p class="warning">{t('PARAM_ProjectMerge_Invalid_Build')}</p>{/if}
      {/if}
    </Section>
    {#if plan}
      <Summary summary={plan.summary} />
      <Section
        title={t('PARAM_ProjectMerge_FileConflictResolve_Header', plan.summary.conflicts)}
        tip={t('PARAM_ProjectMerge_FileConflictResolve_Header_TT')}
      >
        <Select
          label="Review"
          value={page}
          options={[
            { value: 'All', label: 'All conflicts' },
            { value: 'Entry', label: 'File and entry conflicts' },
            { value: 'Regulation', label: t('PARAM_ProjectMerge_RegulationConflicts_Header') },
            { value: 'Files', label: 'Output files and warnings' },
          ]}
          onselect={(next) => {
            page = next
            first = 0
            text = ''
          }}
        />
        <SearchField
          value={text}
          exact={false}
          label={t('PARAM_AutoMerge_ConflictEditor_Filter')}
          onfilter={(next) => {
            text = next
            first = 0
          }}
        />
        {#if !files}
          <Checkbox
            checked={unresolved}
            onchange={(next) => {
              unresolved = next
              first = 0
            }}
          >
            {t('PARAM_AutoMerge_ConflictEditor_Unresolved_Only')}
          </Checkbox>
          <div class="row">
            {#each ['UseEarlier', 'UseLater', 'Unresolved'] as kind (kind)}
              <Button
                disabled={disabled || !plan.filtered}
                onclick={() =>
                  choose({ kind: 'Matches', filter }, { kind: kind as 'UseEarlier' | 'UseLater' | 'Unresolved' })}
              >
                {t('PARAM_AutoMerge_ConflictResolution_' + kind)} · {plan.filtered}
              </Button>
            {/each}
          </div>
        {/if}
        <div class="row">
          <Button disabled={first === 0} onclick={() => (first = Math.max(0, first - count))}>
            {t('PARAM_AutoMerge_ConflictEditor_Page_Back')}
          </Button>
          <span>
            {t(
              'PARAM_AutoMerge_ConflictEditor_Page',
              1 + first / count,
              Math.max(1, Math.ceil(plan.filtered / count)),
              plan.filtered,
            )}
          </span>
          <Button disabled={first + count >= plan.filtered} onclick={() => (first += count)}>
            {t('PARAM_AutoMerge_ConflictEditor_Page_Next')}
          </Button>
        </div>
        {#if files}
          {#each plan.files as file (file.relative)}
            <details open={!!file.notes.length}>
              <summary>{file.action} · {file.relative}</summary>
              {#each file.paths as path (path)}<p>{path}</p>{/each}
              {#if file.binder}
                <dl>
                  {#each Object.entries(file.binder) as [key, value] (key)}
                    {#if value}<dt>{key}</dt>
                      <dd>{value}</dd>{/if}
                  {/each}
                </dl>
              {/if}
              {#each file.notes as note, i (i)}<p class="warning">{note}</p>{/each}
            </details>
          {/each}
        {:else}
          <div class="list" inert={disabled}>
            {#each plan.rows as row (row.group + '-' + row.index)}
              {#if row.kind === 'Regulation'}
                <Resolution
                  row={{ ...row, fieldName: row.conflict.field }}
                  onchange={(index, answer) => choose({ kind: 'One', index, group: row.group }, answer)}
                />
              {:else}
                <Entry
                  {row}
                  {disabled}
                  onchange={(answer) => choose({ kind: 'One', index: row.index, group: row.group }, answer)}
                />
              {/if}
            {/each}
          </div>
        {/if}
      </Section>
    {/if}
  </div>
</div>

<style>
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    gap: 0.5rem;
    overflow: auto;
    padding: 0.5rem;
  }
  .contents,
  .list {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.6rem;
  }
  .hint {
    color: var(--kit-muted);
    margin: 0;
  }
  .warning {
    color: var(--ImGui_Logger_Warning_Color, #d89f4f);
  }
  .row,
  .source,
  .destination {
    gap: 0.35rem;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
  }
  .source,
  .destination {
    display: grid;
    grid-template-columns: 1.3rem minmax(5rem, 1fr) repeat(4, auto);
  }
  .destination {
    grid-template-columns: minmax(0, 1fr) auto;
  }
  dl {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
  }
  p,
  summary {
    overflow-wrap: anywhere;
  }
</style>
