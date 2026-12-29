<!-- Finding, planning and applying are distinct operations. Every preview belongs to one exact set
     of matches, steps and random values. Original files can only be written from its confirmation. -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { ApiError, resource, type Task } from '$lib/api'
  import { Button, Checkbox, Combo, Dialog, ErrorPanel, SearchField, Section, Select, TextField, t } from '$lib/kit'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import type {
    MapQuery as Query,
    MapCondition as Test,
    MapMassEditStep as EditStep,
    MapStepOperator as Operator,
    MassMatches,
    MassScope,
    MassPreview,
    MassResult,
  } from '../../../bindings/ed-maptools/query'
  import {
    blank,
    blankCondition,
    massRequests,
    massText as m,
    searchText as s,
    operatorLabel,
    selectHit,
  } from './shared.svelte'
  import Condition from './Condition.svelte'
  import Filters from './Filters.svelte'
  import Paging from './Paging.svelte'

  const maps = useMaps()
  const { api, view } = maps
  const emptyStep = (): EditStep => ({ field: '', operator: 'Set', value: '', value2: '' })
  let scope = $state<MassScope>('SelectedMap')
  let query = $state<Query>(blank())
  let conditions = $state<Test[]>([blankCondition()])
  let steps = $state<EditStep[]>([emptyStep()])
  let found = $state.raw<MassMatches>()
  let preview = $state.raw<MassPreview>()
  let result = $state.raw<MassResult>()
  let error = $state.raw<ApiError>()
  let task = $state.raw<Task<MassMatches> | Task<MassResult>>()
  let message = $state('')
  let confirming = $state(false)
  let deleting = $state(false)
  let clearReferences = $state(false)
  let matchStart = $state(0)
  let filter = $state('')
  let changeStart = $state(0)
  let skipped = $state(false)
  let showMatches = $state(true)
  let showFind = $state(true)
  let searchView = $state(0)
  let revision = 0
  const size = 30

  function forgetPlan() {
    revision++
    preview = undefined
    changeStart = 0
    skipped = false
    confirming = false
    error = undefined
  }

  function clear() {
    if (task) run(task.cancel())
    task = undefined
    if (found) run(api.call('map/mass/clear', { view: searchView, search: found.search }))
    forgetPlan()
    found = undefined
    result = undefined
    matchStart = 0
    filter = ''
    message = ''
  }
  function update(index: number, patch: Partial<EditStep>) {
    forgetPlan()
    steps[index] = { ...steps[index]!, ...patch }
  }

  const matches = resource(async () => {
    const current = found
    if (!current || !showMatches) return null
    return {
      current,
      ...(await api.call('map/mass/matches', {
        view: searchView,
        search: current.search,
        start: matchStart,
        count: size,
        filter,
      })),
    }
  })
  const changes = resource(async () => {
    const plan = preview
    if (!plan || !found) return null
    return {
      plan,
      rows: await api.call('map/mass/changes', {
        view: searchView,
        search: found.search,
        preview: plan.preview,
        start: changeStart,
        count: size,
        skipped,
      }),
    }
  })

  async function find() {
    clear()
    searchView = view.view
    const { map, category, type, name, exact, ignoreDummies } = query
    const current = api.startTask(
      'map/mass/find',
      {
        view: searchView,
        scope,
        filter: { map, category, type, name, exact, ignoreDummies, conditions: $state.snapshot(conditions) },
      },
      {
        onprogress: (info) => {
          if (task === current) message = info.message
        },
      },
    )
    task = current
    try {
      const answer = await current.done
      if (task === current) {
        found = answer
        showMatches = true
        showFind = false
      }
    } catch (e) {
      if (task === current && ApiError.from(e).code !== 'Cancelled') error = ApiError.from(e)
    } finally {
      if (task === current) task = undefined
    }
  }

  async function plan() {
    if (!found) return
    forgetPlan()
    const at = revision
    try {
      const answer = await api.call('map/mass/preview', {
        view: searchView,
        search: found.search,
        steps: deleting ? null : $state.snapshot(steps),
      })
      if (revision === at) {
        preview = answer
        showMatches = false
      }
    } catch (e) {
      if (revision === at) error = ApiError.from(e)
    }
  }

  async function apply() {
    if (!found || !preview || view.view !== searchView) return false
    const current = api.startTask(
      'map/mass/apply',
      {
        view: searchView,
        search: found.search,
        preview: preview.preview,
        write: preview.unopened,
        clearReferences,
      },
      {
        onprogress: (info) => {
          if (task === current) message = info.message
        },
      },
    )
    task = current
    try {
      const answer = await current.done
      if (task === current) {
        result = answer
        found = undefined
        preview = undefined
        showFind = true
      }
    } finally {
      if (task === current) task = undefined
    }
    return true
  }

  $effect(() => {
    const request = massRequests.get(api.id)
    if (!request || !view.current) return
    massRequests.delete(api.id)
    untrack(() => {
      const { field, comparison, value, value2 } = request.query
      query = request.query
      conditions = [{ field, comparison, value, value2 }]
      scope = request.scope
      run(find())
    })
  })
  $effect(() => {
    if (found && searchView !== view.view) untrack(clear)
  })
  onDestroy(clear)
</script>

<div class="tool">
  <Section title={m('Tab_Find')} bind:open={showFind}>
    {#if showFind}
      <Filters
        {scope}
        {query}
        mass
        onScope={(v) => {
          clear()
          scope = v
        }}
        change={(patch) => {
          clear()
          query = { ...query, ...patch }
        }}
      />
      <Section title={m('Conditions_Header')} tip={m('Conditions_Header_TT')}>
        {#each conditions as condition, i (i)}
          <div class="set">
            <Condition
              value={condition}
              change={(patch) => {
                clear()
                conditions[i] = { ...condition, ...patch }
              }}
            />
            <Button
              plain
              onclick={() => {
                clear()
                conditions.splice(i, 1)
              }}
            >
              {t('MAP_Query_Remove')}
            </Button>
          </div>
        {/each}
        <Button
          onclick={() => {
            clear()
            conditions.push(blankCondition())
          }}
        >
          {m('Condition_Add')}
        </Button>
      </Section>
      <div class="actions">
        <Button primary disabled={!!task} onclick={() => run(find())}>{m('Find')}</Button>
        <Button
          disabled={!!task}
          onclick={() => {
            clear()
            query = blank()
            conditions = [blankCondition()]
            steps = [emptyStep()]
          }}
        >
          {m('Clear')}
        </Button>
      </div>
    {/if}
  </Section>

  {#if task}
    <div class="actions"><Button onclick={() => run(task!.cancel())}>{s('Cancel')}</Button>{message}</div>
  {/if}
  {#if error}<ErrorPanel {error} onretry={() => run(find())} />{/if}
  {#if result}
    <div role="status">
      {m(deleting ? 'Deleted' : 'Applied', result.applied)}
      {#if result.cancelled}<div>{t('MAP_Query_Cancelled')}</div>{/if}
      {#if result.stale}<div>{m('Applied_Stale', result.stale)}</div>{/if}
      {#if result.otherView}<div>{m('Applied_Other_View', result.otherView)}</div>{/if}
      {#if result.written.length}<div>
          {m('Applied_Written', result.written.length)}
          {result.written.join(', ')}
        </div>{/if}
      {#each result.failed as failure}<div>{failure}</div>{/each}
    </div>
  {/if}
  {#if found}
    {#if found.failed.length}
      <details><summary>{t('MAP_Query_Open_Failed')}</summary>{found.failed.join('\n')}</details>
    {/if}
    <Section title={m('Matches', found.count)} bind:open={showMatches}>
      {#if showMatches}
        <SearchField
          label={t('MAP_Query_Filter')}
          value={filter}
          onfilter={(text) => {
            matchStart = 0
            filter = text
          }}
        />
        {#if matches.error}
          <ErrorPanel error={matches.error} onretry={() => run(find())} />
        {:else if matches.value?.current === found}
          <Paging bind:start={matchStart} count={matches.value.count} {size} />
          {#each matches.value.hits as hit}
            <Button plain onclick={() => run(selectHit(maps, hit))}>{hit.map} {hit.label}</Button>
          {/each}
        {/if}
      {/if}
    </Section>
    {#if found.count}
      <Section title={m('Tab_Edit')}>
        <Select
          label={m('Action_Header')}
          value={deleting ? 'delete' : 'edit'}
          options={[
            { value: 'edit', label: m('Action_Edit') },
            { value: 'delete', label: m('Action_Delete') },
          ]}
          onselect={(v) => {
            forgetPlan()
            deleting = v === 'delete'
          }}
        />
        {#if deleting}
          <Checkbox
            checked={clearReferences}
            onchange={(v) => {
              forgetPlan()
              clearReferences = v
            }}
          >
            {t('MAP_Query_Clear_References')}
          </Checkbox>
        {:else}
          {#each steps as step, i (i)}
            <div class="step">
              <Combo
                value={step.field}
                label={m('Step_Pick_Field')}
                placeholder={m('Step_Pick_Field')}
                options={found.fields.map((f) => ({
                  value: f.path,
                  label: f.path + ' · ' + f.kind + ' ' + m('Step_Field_Count', f.count),
                }))}
                onselect={(field) => update(i, { ...emptyStep(), field })}
              />
              <div class="set">
                <Select
                  label={t('MAP_Query_Operation')}
                  value={step.operator}
                  options={(found.fields.find((f) => f.path === step.field)?.operators ?? ['Set' as const]).map(
                    (op) => ({
                      value: op,
                      label: operatorLabel(op),
                    }),
                  )}
                  onselect={(op) => update(i, { operator: op as Operator })}
                />
                <Button
                  plain
                  onclick={() => {
                    forgetPlan()
                    steps.splice(i, 1)
                  }}
                >
                  {t('MAP_Query_Remove')}
                </Button>
              </div>
              {#if step.operator !== 'Toggle'}
                <TextField
                  label={s('Value')}
                  value={step.value}
                  placeholder={m(step.operator === 'Replace' ? 'Step_Find_Hint' : 'Step_Value_Hint')}
                  oncommit={(value) => update(i, { value })}
                />
              {/if}
              {#if ['SetRandom', 'AddRandom', 'Replace'].includes(step.operator)}
                <TextField
                  label={t('MAP_Query_Bound')}
                  value={step.value2}
                  placeholder={m(step.operator === 'Replace' ? 'Step_Replace_Hint' : 'Step_Value_Hint')}
                  oncommit={(value2) => update(i, { value2 })}
                />
              {/if}
            </div>
          {/each}
          <Button
            onclick={() => {
              forgetPlan()
              steps.push(emptyStep())
            }}
          >
            {m('Step_Add')}
          </Button>
        {/if}
        <Button disabled={!!task || (!deleting && !steps.some((step) => step.field))} onclick={() => run(plan())}>
          {t('MAP_Query_Preview')}
        </Button>
      </Section>
      {#if preview}
        <Section title={m(deleting ? 'Deletions_Header' : 'Changes_Header')}>
          <p>
            {deleting
              ? m('Delete_Summary', preview.changed, preview.maps)
              : m('Changes_Summary', preview.changes, preview.changed, preview.maps)}
          </p>
          {#if preview.unchanged}<p>{m('Changes_Unchanged', preview.unchanged)}</p>{/if}
          {#if preview.skipped}
            <Checkbox
              checked={skipped}
              onchange={(v) => {
                changeStart = 0
                skipped = v
              }}
            >
              {t('MAP_Query_Skips', preview.skipped)}
            </Checkbox>
          {/if}
          {#if changes.error}
            <ErrorPanel error={changes.error} onretry={changes.refresh} />
          {:else if changes.value?.plan === preview}
            <Paging bind:start={changeStart} count={skipped ? preview.skipped : preview.changes} {size} />
            {#each changes.value.rows as change}
              <div class="change">
                <span>{change.map} {change.label}</span>
                {#if change.reason}{change.reason}
                {:else if change.path}{change.path} · {change.old} → {change.new}{/if}
              </div>
            {/each}
          {/if}
          {#if preview.unopened.length}<p>{m('Unloaded_Warning', preview.unopened.length)}</p>{/if}
          <Button primary disabled={!!task || !preview.changed || !!changes.error} onclick={() => (confirming = true)}>
            {m(deleting ? 'Delete' : 'Apply')}
          </Button>
        </Section>
        <Dialog
          bind:open={confirming}
          title={m(deleting ? 'Delete_Confirm_Title' : 'Edit_Confirm_Title')}
          danger={deleting || preview.unopened.length > 0}
          onapply={apply}
          apply={m(deleting ? 'Delete' : 'Apply')}
        >
          <p>{m(deleting ? 'Delete_Confirm' : 'Edit_Confirm', preview.changed)}</p>
          {#if preview.unopened.length}
            <p>{m('Unloaded_Warning', preview.unopened.length)}</p>
            <div class="maps">{preview.unopened.join('\n')}</div>
          {/if}
        </Dialog>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .tool,
  .step,
  .change {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .tool {
    padding: 0.4rem;
    gap: 0.6rem;
  }
  .step,
  .change {
    border-bottom: 1px solid var(--kit-line);
    padding-block: 0.3rem;
  }
  .change span {
    color: var(--kit-muted);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .set {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.3rem;
    align-items: center;
  }
  p {
    margin: 0;
  }
  .maps,
  details {
    white-space: pre-line;
    overflow: auto;
    max-height: 14rem;
  }
</style>
