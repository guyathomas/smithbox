<!-- What to do with what was found, with every change before it is made. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import {
    Button,
    Combo,
    confirm,
    finishEdits,
    Icon,
    IconButton,
    Section,
    Select,
    t,
    TextField,
    tooltip,
  } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type {
    MapEditableField,
    MapMassEditAction,
    MapMassEditState,
    MapMassEditStep,
    MapStepOperator,
  } from '../../../bindings/ed-maptools/query'
  import Found from './Found.svelte'
  import { isSame, type MassEditForm } from './state.svelte'
  import { actions, operatorOptions, operatorTip, optionsOf, valueTexts } from './texts'

  interface Props {
    form: MassEditForm
    now: MapMassEditState
    isStale: boolean
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { form, now, isStale, call }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)
  const plan = $derived(now.plan)

  const fields = $derived(new Map(found?.fields.map((field) => [field.path, field])))
  const fieldOptions = $derived(
    [...fields.values()]
      .filter(({ kind }) => kind !== 'Unsupported')
      .map(({ path, name, count }) => {
        const of = count === found?.matches ? '' : t('MAP_MassEditTool_Step_Field_Count', count)
        return { value: path, label: [path, name && `(${name})`, of].filter(Boolean).join('  ') }
      }),
  )
  function pick(step: MapMassEditStep, path: string) {
    const field = fields.get(path)
    if (field) form.pick(step, field)
  }

  const wanted = $derived(form.plan)
  const isPlanned = $derived(!!plan && isSame(plan.steps, wanted))

  let planning = $state(false)
  /** What was asked for last, or a failure would be tried again and again. */
  let asked = ''
  $effect(() => {
    // One at a time, or an older one could be the last to arrive
    if (planning || form.job.running || form.action === 'Delete' || !found?.matches || now.applied) return
    if (isPlanned || (!wanted.length && !plan)) return
    const about = JSON.stringify([found.id, plan?.id, wanted])
    if (about === asked) return
    asked = about
    planning = true
    const steps = wanted
    void call(() => api.call('map/mass-edit/plan', { view: view.view, steps })).then(() => (planning = false))
  })

  const blocked = $derived(
    isStale
      ? t('MAP_MassEditTool_Changes_Stale')
      : form.job.running || planning || (form.action === 'Edit' && !isPlanned),
  )

  /** So many maps are named. */
  const MOST = 20
  function warning(text: string, unloaded: string[]) {
    if (!unloaded.length) return text
    const more = unloaded.length - MOST
    const names =
      unloaded.slice(0, MOST).join(', ') + (more > 0 ? ` ${t('MAP_MassEditTool_Confirm_Unloaded_More', more)}` : '')
    return [text, t('MAP_MassEditTool_Confirm_Unloaded', unloaded.length), names].join('\n\n')
  }

  async function apply() {
    // With the mouse the last field may not have been left yet, and then the plan is another
    finishEdits()
    if (!plan || !isPlanned) return
    const { id, objects, unloaded } = plan
    // There is no undo for what is written to maps that aren't loaded
    const yes =
      !unloaded.length ||
      (await confirm({
        title: t('MAP_MassEditTool_Edit_Confirm_Title'),
        text: warning(t('MAP_MassEditTool_Edit_Confirm', objects), unloaded),
        accept: t('MAP_MassEditTool_Apply'),
        cancel: t('MAP_MassEditTool_Cancel'),
      }))
    if (yes)
      await form.job.run((options) =>
        api.startTask('map/mass-edit/apply', { view: view.view, plan: id, unloaded }, options),
      )
  }

  async function remove() {
    if (!found) return
    const { id, matches, unloaded } = found
    const yes = await confirm({
      title: t('MAP_MassEditTool_Delete_Confirm_Title'),
      text: warning(t('MAP_MassEditTool_Delete_Confirm', matches), unloaded),
      accept: t('MAP_MassEditTool_Delete'),
      cancel: t('MAP_MassEditTool_Cancel'),
      danger: true,
    })
    if (yes)
      await form.job.run((options) =>
        api.startTask('map/mass-edit/delete', { view: view.view, found: id, unloaded }, options),
      )
  }

  /** The reason whose objects are listed. */
  let shownSkips = $state<number>()
</script>

{#snippet applied()}
  {#if now.applied}
    {const { action, count, stale, otherView, written, failed, unsaved, cancelled } = $derived(now.applied)}
    <p role="status">{t(action === 'Edit' ? 'MAP_MassEditTool_Applied' : 'MAP_MassEditTool_Deleted', count)}</p>
    {#if stale}<p class="warning">{t('MAP_MassEditTool_Applied_Stale', stale)}</p>{/if}
    {#if otherView}<p class="warning">{t('MAP_MassEditTool_Applied_Other_View', otherView)}</p>{/if}
    {#if written}<p>{t('MAP_MassEditTool_Applied_Written', written)}</p>{/if}
    {#each failed as { map, error } (map)}
      <p class="warning failed">{t('MAP_MassEditTool_Applied_Failed', map, error)}</p>
    {/each}
    {#if cancelled}<p class="warning">{t('MAPQRY_Apply_Stopped')}</p>{/if}
    {#if unsaved}<p>{t('MAP_MassEditTool_Applied_Save')}</p>{/if}
    <p>{t('MAP_MassEditTool_Applied_Find_Again')}</p>
  {/if}
{/snippet}

{#snippet value(step: MapMassEditStep, field: MapEditableField | undefined)}
  {const kind = $derived(field?.kind ?? 'Text')}
  {const { labels, tip } = $derived(valueTexts(step, kind))}
  {#if step.operator === 'Set' && (kind === 'Enum' || kind === 'Bool')}
    {const names = $derived(kind === 'Bool' ? ['True', 'False'] : (field?.options ?? []))}
    <Combo
      value={step.value}
      options={names.map((name) => ({ value: name, label: name }))}
      text={step.value}
      onselect={(value) => void (step.value = value)}
      label={t('MAP_MassEditTool_Step_Pick_Value')}
      placeholder={t('MAP_MassEditTool_Step_Pick_Value')}
      tip={t(tip)}
    />
  {:else if step.operator !== 'Toggle'}
    {#each labels as label, at (label)}
      {const key = $derived(at ? ('value2' as const) : ('value' as const))}
      <TextField
        value={step[key]}
        oncommit={(text) => void (step[key] = text)}
        label={t(label)}
        placeholder={t(label)}
        {@attach tooltip(t(tip))}
      />
    {/each}
  {/if}
{/snippet}

{#if form.job.running && !found}
  <p>{t('MAP_MassEditTool_Header')}</p>
{:else if !found}
  <p>{t('MAP_MassEditTool_Edit_No_Matches')}</p>
{:else}
  <Section title={t('MAP_MassEditTool_Action_Header')} tip={t('MAP_MassEditTool_Action_Header_TT')}>
    <!-- They are in the other tab -->
    <p>
      {t('MAP_MassEditTool_Matches', found.matches)}
      {#if found.scope !== 'SelectedMap'}{t('MAP_MassEditTool_Matches_Maps', found.maps)}{/if}
    </p>
    <Select
      value={form.action}
      options={optionsOf(actions)}
      onselect={(action) => void (form.action = action as MapMassEditAction)}
      label={t('MAP_MassEditTool_Action_Header')}
      tip={t('MAP_MassEditTool_Action_Header_TT')}
    />
    {const unloaded = $derived(form.action === 'Edit' ? plan?.unloaded : found.unloaded)}
    {#if unloaded?.length && !now.applied}
      <p class="warning">{t('MAP_MassEditTool_Unloaded_Warning', unloaded.length)}</p>
    {/if}
  </Section>

  {#if form.action === 'Delete'}
    <Section title={t('MAP_MassEditTool_Deletions_Header')} tip={t('MAP_MassEditTool_Deletions_Header_TT')}>
      {#if now.applied}
        {@render applied()}
      {:else if !found.matches}
        <p>{t('MAP_MassEditTool_Delete_Nothing')}</p>
      {:else}
        <p>{t('MAP_MassEditTool_Delete_Summary', found.matches, found.maps)}</p>
        {#if isStale}<p class="warning">{t('MAP_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button disabled={blocked} tip={t('MAP_MassEditTool_Delete_TT')} onclick={remove}>
            {t('MAP_MassEditTool_Delete')}
          </Button>
        </div>
      {/if}
    </Section>
  {:else if found.matches}
    <Section title={t('MAP_MassEditTool_Steps_Header')} tip={t('MAP_MassEditTool_Steps_Header_TT')}>
      {#each form.steps as step, index (step)}
        {const field = $derived(fields.get(step.field))}
        <div class="part">
          <div class="line">
            <Combo
              value={step.field}
              options={fieldOptions}
              text={step.field}
              onselect={(path) => pick(step, path)}
              label={t('MAP_MassEditTool_Step_Pick_Field')}
              placeholder={t('MAP_MassEditTool_Step_Pick_Field')}
              tip={t('MAP_MassEditTool_Step_Field_TT')}
            />
            <IconButton
              icon="Minus"
              label={t('MAP_MassEditTool_Step_Remove_TT')}
              onclick={() => form.steps.splice(index, 1)}
            />
          </div>
          {#if step.field}
            <div class="line">
              <div class="how">
                <Select
                  value={step.operator}
                  options={operatorOptions(field?.operators ?? [step.operator])}
                  onselect={(operator) => void (step.operator = operator as MapStepOperator)}
                  label={t('MAPQRY_Operator')}
                  tip={operatorTip(step.operator)}
                />
              </div>
              {@render value(step, field)}
            </div>
          {/if}
        </div>
      {/each}
      <div>
        <Button tip={t('MAP_MassEditTool_Step_Add_TT')} onclick={() => form.addStep()}>
          {t('MAP_MassEditTool_Step_Add')}
        </Button>
      </div>
    </Section>

    {const title = $derived(t('MAP_MassEditTool_Changes_Header'))}
    <Section
      {title}
      tip={t('MAP_MassEditTool_Changes_Header_TT')}
      fill={!!plan?.changes && form.showChanges}
      bind:open={form.showChanges}
    >
      {#if now.applied}
        {@render applied()}
      {:else if !wanted.length}
        <p>{t('MAP_MassEditTool_Changes_No_Steps')}</p>
      {:else if plan}
        {const skipped = $derived(plan.skips.reduce((sum, { count }) => sum + count, 0))}
        <p role="status">{t('MAP_MassEditTool_Changes_Summary', plan.changes, plan.objects, plan.maps)}</p>
        {#if plan.unchanged}<p>{t('MAP_MassEditTool_Changes_Unchanged', plan.unchanged)}</p>{/if}
        {#if skipped}
          <p class="warning">{t('MAP_MassEditTool_Changes_Skipped', skipped)}</p>
          {#each plan.skips as { reason, count }, at (reason)}
            <div class="skips">
              <button
                type="button"
                class="kit-selectable"
                aria-expanded={shownSkips === at}
                onclick={() => (shownSkips = shownSkips === at ? undefined : at)}
              >
                <Icon name={shownSkips === at ? 'CaretDown' : 'CaretRight'} />
                {reason} ({count})
              </button>
              {#if shownSkips === at}
                <div class="objects">
                  <Found source="map/mass-edit/skips" label={reason} args={{ id: plan.id, reason: at }} />
                </div>
              {/if}
            </div>
          {/each}
        {/if}
        {#if isStale}<p class="warning">{t('MAP_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button primary disabled={blocked || !plan.changes} tip={t('MAP_MassEditTool_Apply_TT')} onclick={apply}>
            {t('MAP_MassEditTool_Apply')}
          </Button>
        </div>
        {#if plan.changes && form.showChanges}
          <Found source="map/mass-edit/changes" label={title} args={{ id: plan.id }} bind:filter={form.changeFilter} />
        {/if}
      {/if}
    </Section>
  {/if}
{/if}

<style>
  .failed {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .skips button {
    width: 100%;
    padding: 0.1rem 0.2rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  .objects {
    display: flex;
    height: 10rem;
    border: 1px solid var(--kit-line);
  }

  .part {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .part + .part {
    padding-top: 0.3rem;
    border-top: 1px solid var(--kit-line);
  }

  .line {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }

  .how {
    display: flex;
    flex: 0 0 30%;
    min-width: 0;
  }
</style>
