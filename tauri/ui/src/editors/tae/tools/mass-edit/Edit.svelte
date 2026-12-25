<!-- What to do with the matches, with every change before it is made. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import {
    Button,
    Checkbox,
    Combo,
    confirm,
    finishEdits,
    Progress,
    Section,
    Select,
    t,
    TextField,
    tooltip,
  } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { Applied, FoundState, Placement } from '../../../../bindings/ed-tae/tae_edit'
  import Found from '../Found.svelte'
  import Skips from './Skips.svelte'
  import type { Action, MassEditForm } from './state.svelte'
  import Steps from './Steps.svelte'
  import { actions, countOf, createKinds, optionsOf, placements } from './texts'

  interface Props {
    form: MassEditForm
    found: FoundState | null
    isStale: boolean
    /** What `found.plan` was asked for. */
    about: string
    source: number | null
  }

  let { form, found, isStale, about, source }: Props = $props()

  const api = useProject()
  const view = useView()
  const { job, work, planner } = $derived(form)

  const isFinding = $derived(job.running || !!found?.isRunning)
  const isAboutEvents = $derived(!!found?.isAboutEvents)
  const isCopy = $derived(form.action === 'Create' && !isAboutEvents && form.createKind === 'Copies')
  const placement = $derived(form.placementOf(isAboutEvents))

  // What the lists offer
  const stepFields = resource(async () => {
    void form.finds
    return isFinding || !found?.count ? [] : await api.call('tae/mass-edit/step-fields', { view: view.view })
  })
  const types = resource(() => {
    void source
    return api.call('tae/mass-edit/event-types', { view: view.view })
  })
  const newFields = resource(async () => {
    void source
    const { eventType } = form.create
    return eventType === null ? [] : await api.call('tae/mass-edit/new-event-fields', { view: view.view, eventType })
  })

  const wanted = $derived(
    !found?.count || found.applied || isFinding || work.running ? null : form.editOf(isAboutEvents),
  )
  const wantedPlan = $derived(wanted && JSON.stringify([form.finds, wanted]))
  $effect(() => {
    if (!wanted || !wantedPlan || form.asked === wantedPlan) return
    const edit = wanted
    form.asked = wantedPlan
    void planner.run((options) => api.startTask('tae/mass-edit/plan', { view: view.view, edit }, options))
  })
  const plan = $derived(about === wantedPlan && !planner.running && !planner.error ? found?.plan : undefined)
  const blocked = $derived(isStale ? t('TAE_MassEditTool_Changes_Stale') : work.running || !plan?.count)

  function apply() {
    // With the mouse the last field may not have been left yet, and then the plan is another
    finishEdits()
    if (plan) void work.run((options) => api.startTask('tae/mass-edit/apply', { view: view.view }, options))
  }

  async function remove({ count, eventsInAnimations }: FoundState) {
    // Animations take their events with them
    if (!isAboutEvents) {
      const yes = await confirm({
        title: t('TAE_MassEditTool_Delete_Confirm_Title'),
        text: t('TAE_MassEditTool_Delete_Confirm_Text', count, eventsInAnimations),
        accept: t('TAE_MassEditTool_Delete'),
        cancel: t('TAE_MassEditTool_Delete_Cancel'),
        danger: true,
      })
      if (!yes) return
    }
    await work.run((options) => api.startTask('tae/mass-edit/delete', { view: view.view }, options))
  }

  const appliedTexts: Record<Applied['action'], [text: string, stale: string]> = {
    Edited: ['TAE_MassEditTool_Applied', 'TAE_MassEditTool_Applied_Stale'],
    DeletedEvents: ['TAE_MassEditTool_Deleted_Events', 'TAE_MassEditTool_Deleted_Stale'],
    DeletedAnimations: ['TAE_MassEditTool_Deleted_Animations', 'TAE_MassEditTool_Deleted_Stale'],
    Created: ['TAE_MassEditTool_Created', 'TAE_MassEditTool_Created_Stale'],
    Copied: ['TAE_MassEditTool_Duplicated', 'TAE_MassEditTool_Created_Stale'],
  }
</script>

{#snippet applied({ action, count, animations, stale }: Applied)}
  <p role="status">{t(appliedTexts[action][0], count, animations)}</p>
  {#if stale}<p class="warning">{t(appliedTexts[action][1], stale)}</p>{/if}
  {#if found?.scope === 'AllSources'}
    <p class="warning">{t('TAE_MassEditTool_Applied_Save_All', t('EDITOR_Menubar_Action_SaveAll'))}</p>
  {/if}
  <p>{t('TAE_MassEditTool_Applied_Find_Again')}</p>
{/snippet}

{#snippet changes(header: string, summary: string, button: string, tip: string)}
  {const title = $derived(t(header))}
  <Section {title} tip={t(`${header}_TT`)} fill={!!plan?.lines && form.showChanges} bind:open={form.showChanges}>
    {#if found?.applied}
      {@render applied(found.applied)}
    {:else if planner.error}
      <p class="warning" role="alert">{planner.error.message}</p>
    {:else if plan}
      <p role="status">{summary}</p>
      {#if plan.unchanged}<p>{t('TAE_MassEditTool_Changes_Unchanged', plan.unchanged)}</p>{/if}
      {#if plan.skipped}<Skips count={plan.skipped} {about} />{/if}
      {#if isStale}<p class="warning">{t('TAE_MassEditTool_Changes_Stale')}</p>{/if}
      <div><Button primary disabled={blocked} tip={t(tip)} onclick={apply}>{t(button)}</Button></div>
      {#if plan.lines && form.showChanges}
        <Found source="tae/mass-edit/plan" finder="MassEdit" label={title} bind:filter={form.changeFilter} />
      {/if}
    {:else if planner.running}
      <Progress value={planner.info?.progress ?? null} label={title} />
    {/if}
  </Section>
{/snippet}

{#if isFinding}
  <p>{t('TAE_MassEditTool_Edit_Finding', found?.isRunning ? found.count : 0)}</p>
{:else if !found}
  <p>{t('TAE_MassEditTool_Edit_No_Matches')}</p>
{:else}
  <!-- They are in the other tab -->
  <p>{countOf(found)}</p>
  {#if found.scope === 'AllSources'}<p class="warning">{t('TAE_MassEditTool_Global_Undo_Warning')}</p>{/if}
  <Section title={t('TAE_MassEditTool_Action_Header')} tip={t('TAE_MassEditTool_Action_Header_TT')}>
    <Select
      value={form.action}
      options={optionsOf(actions)}
      onselect={(action) => void (form.action = action as Action)}
      label={t('TAE_MassEditTool_Action_Header')}
      tip={t('TAE_MassEditTool_Action_Header_TT')}
    />
  </Section>

  {#if form.action === 'Delete'}
    {const title = $derived(t('TAE_MassEditTool_Deletions_Header'))}
    <Section
      {title}
      tip={t('TAE_MassEditTool_Deletions_Header_TT')}
      fill={!found.applied && found.count > 0 && form.showChanges}
      bind:open={form.showChanges}
    >
      {#if found.applied}
        {@render applied(found.applied)}
      {:else if !found.count}
        <p>{t('TAE_MassEditTool_Delete_Nothing')}</p>
      {:else}
        <p>
          {isAboutEvents
            ? t('TAE_MassEditTool_Delete_Summary_Events', found.count, found.animations)
            : t('TAE_MassEditTool_Delete_Summary_Animations', found.count, found.eventsInAnimations)}
        </p>
        {#if isStale}<p class="warning">{t('TAE_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button
            disabled={isStale ? t('TAE_MassEditTool_Changes_Stale') : work.running}
            tip={t(isAboutEvents ? 'TAE_MassEditTool_Delete_Events_TT' : 'TAE_MassEditTool_Delete_Animations_TT')}
            onclick={() => remove(found)}
          >
            {t('TAE_MassEditTool_Delete')}
          </Button>
        </div>
        {#if form.showChanges}<Found finder="MassEdit" label={title} bind:filter={form.matchFilter} />{/if}
      {/if}
    </Section>
  {:else if form.action === 'Create'}
    {#if types.value?.length === 0}
      <p>{t('TAE_MassEditTool_No_Template')}</p>
    {:else}
      {#if !isAboutEvents}
        <Section title={t('TAE_MassEditTool_Create_Kind_Header')} tip={t('TAE_MassEditTool_Create_Kind_Header_TT')}>
          <Select
            value={form.createKind}
            options={optionsOf(createKinds)}
            onselect={(kind) => void (form.createKind = kind as 'Events' | 'Copies')}
            label={t('TAE_MassEditTool_Create_Kind_Header')}
            tip={t('TAE_MassEditTool_Create_Kind_Header_TT')}
          />
        </Section>
      {/if}
      {#if isCopy}
        {const offsetTip = $derived(t('TAE_MassEditTool_Duplicate_Offset_Header_TT'))}
        <Section title={t('TAE_MassEditTool_Duplicate_Offset_Header')} tip={offsetTip}>
          <TextField
            value={form.copy.offset}
            oncommit={(typed) => void (form.copy.offset = typed)}
            label={t('TAE_MassEditTool_Duplicate_Offset_Header')}
            placeholder={t('TAE_MassEditTool_Duplicate_Offset_Hint')}
            {@attach tooltip(offsetTip)}
          />
        </Section>
        <Section title={t('TAE_MassEditTool_Options_Header')} tip={t('TAE_MassEditTool_Duplicate_Options_Header_TT')}>
          <Checkbox
            checked={form.copy.takeNextFree}
            onchange={(on) => void (form.copy.takeNextFree = on)}
            tip={t('TAE_MassEditTool_Duplicate_Next_Free_TT')}
          >
            {t('TAE_MassEditTool_Duplicate_Next_Free')}
          </Checkbox>
        </Section>
        {@render changes(
          'TAE_MassEditTool_Duplicates_Header',
          t('TAE_MassEditTool_Duplicate_Summary', plan?.count ?? 0),
          'TAE_MassEditTool_Create',
          'TAE_MassEditTool_Duplicate_TT',
        )}
      {:else}
        {const create = $derived(form.create)}
        {const isOffset = $derived(placement === 'AlongsideEachEvent')}
        {const eventTip = $derived(t('TAE_MassEditTool_Create_Event_Header_TT'))}
        <Section title={t('TAE_MassEditTool_Create_Event_Header')} tip={eventTip}>
          <Combo
            value={create.eventType === null ? '' : `${create.eventType}`}
            options={(types.value ?? []).map(({ eventType, label }) => ({ value: `${eventType}`, label }))}
            text={create.eventType === null ? undefined : `[${create.eventType}]`}
            onselect={(type) => form.setNewType(Number(type))}
            label={t('TAE_MassEditTool_Create_Event_Header')}
            placeholder={t('TAE_MassEditTool_Create_Pick_Event_Type')}
            tip={eventTip}
          />
        </Section>
        <Section title={t('TAE_MassEditTool_Placement_Header')} tip={t('TAE_MassEditTool_Placement_Header_TT')}>
          <Select
            value={placement}
            options={optionsOf(placements).filter(({ value }) => isAboutEvents || value === 'InEachAnimation')}
            onselect={(placement) => form.setPlacement(placement as Placement)}
            label={t('TAE_MassEditTool_Placement_Header')}
            tip={t(`${placements[placement]}_TT`)}
          />
        </Section>
        <Section
          title={t('TAE_MassEditTool_Create_Times_Header')}
          tip={t(isOffset ? 'TAE_MassEditTool_Create_Offsets_Header_TT' : 'TAE_MassEditTool_Create_Times_Header_TT')}
        >
          <div class="line">
            {#each ['start', 'end'] as const as key (key)}
              {const text = $derived(
                `TAE_MassEditTool_Create_${key === 'start' ? 'Start' : 'End'}${isOffset ? '_Offset' : ''}`,
              )}
              <TextField
                value={create[key]}
                oncommit={(typed) => void (create[key] = typed)}
                label={t(`${text}_Hint`)}
                placeholder={t(`${text}_Hint`)}
                {@attach tooltip(t(`${text}_TT`))}
              />
            {/each}
            <Checkbox
              checked={create.inFrames}
              onchange={(on) => void (create.inFrames = on)}
              tip={t('TAE_MassEditTool_Step_Frames_TT')}
            >
              {t('TAE_MassEditTool_Step_Frames')}
            </Checkbox>
          </div>
        </Section>
        <Section title={t('TAE_MassEditTool_Options_Header')} tip={t('TAE_MassEditTool_Create_Options_Header_TT')}>
          <Checkbox
            checked={create.skipExisting}
            onchange={(on) => void (create.skipExisting = on)}
            tip={t(
              isOffset
                ? 'TAE_MassEditTool_Create_Skip_Existing_Same_TT'
                : 'TAE_MassEditTool_Create_Skip_Existing_Type_TT',
            )}
          >
            {t('TAE_MassEditTool_Create_Skip_Existing')}
          </Checkbox>
        </Section>
        {#if create.eventType === null}
          <p>{t('TAE_MassEditTool_Create_Pick_Event')}</p>
        {:else}
          <Section
            title={t('TAE_MassEditTool_Create_Parameters_Header')}
            tip={t('TAE_MassEditTool_Create_Parameters_Header_TT')}
          >
            <Steps steps={create.steps} fields={newFields.value ?? []} />
          </Section>
          {@render changes(
            'TAE_MassEditTool_Creations_Header',
            t('TAE_MassEditTool_Create_Summary', plan?.count ?? 0, plan?.animations ?? 0),
            'TAE_MassEditTool_Create',
            'TAE_MassEditTool_Create_TT',
          )}
        {/if}
      {/if}
    {/if}
  {:else if found.count}
    <Section title={t('TAE_MassEditTool_Steps_Header')} tip={t('TAE_MassEditTool_Steps_Header_TT')}>
      <Steps steps={form.steps} fields={stepFields.value ?? []} total={found.count} />
    </Section>
    {#if form.steps.some(({ field }) => field) || found.applied}
      {@render changes(
        'TAE_MassEditTool_Changes_Header',
        isAboutEvents
          ? t('TAE_MassEditTool_Changes_Summary', plan?.lines ?? 0, plan?.count ?? 0, plan?.animations ?? 0)
          : t('TAE_MassEditTool_Changes_Summary_Animations', plan?.lines ?? 0, plan?.count ?? 0),
        'TAE_MassEditTool_Apply',
        'TAE_MassEditTool_Apply_TT',
      )}
    {:else}
      <Section title={t('TAE_MassEditTool_Changes_Header')} tip={t('TAE_MassEditTool_Changes_Header_TT')}>
        <p>{t('TAE_MassEditTool_Changes_No_Steps')}</p>
      </Section>
    {/if}
  {/if}
{/if}

<style>
  p {
    margin: 0;
  }

  .line {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }
</style>
