<script lang="ts">
  import { ApiError, resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    Combo,
    EmptyState,
    ErrorPanel,
    IconButton,
    NumberField,
    Section,
    confirm,
    t,
    tooltip,
  } from '$lib/kit'
  import type { ComboAction, ComboId, ComboPage, ComboStep } from '../../../bindings/ed-tae/viewport'
  import { exportAnimations } from '../ui/files'
  import NameDialog from '../ui/NameDialog.svelte'
  import { panelOutdated, run, useTimeActs } from '../ui/shared.svelte'
  import { useTransport } from './transport.svelte'

  const words = (name: string, ...values: unknown[]) => t('TAE_ComboBuilder_' + name, ...values)
  const { api, view } = useTimeActs()
  const transport = useTransport()
  const status = $derived(transport.active?.status)
  const current = $derived(status?.combo ?? null)
  const disabledStates = $derived(status?.disabled.join(','))
  const relevant = panelOutdated(api.id, () => view.view)
  const result = resource(
    () => {
      // State-info gates change the cuts shown beside the rows.
      void disabledStates
      return api.call('tae/combo/page', { view: view.view })
    },
    {
      outdated: (event) =>
        relevant(event, undefined) ||
        (event.kind === 'settings-changed' &&
          (!event.keys.length || event.keys.includes('TimeActEditor_Sim_State_Info'))),
    },
  )
  const plan = $derived(result.value)
  const active = $derived(current !== null && plan ? plan.steps[current] : undefined)

  function choices(step: ComboStep) {
    const options = [{ value: '-1', label: words('Cancel_None') }]
    for (const [value, label] of step.choices) options.push({ value: String(value), label })
    if (step.cancel >= 0 && !step.choices.some(([id]) => id === step.cancel))
      options.push({ value: String(step.cancel), label: words('Cancel_Missing', step.cancel) })
    return options
  }
  function edit(id: ComboId, action: ComboAction) {
    return api.call('tae/combo/edit', { id, action })
  }
  function set(
    target: { id: ComboId; index: number; step: ComboStep },
    field: 'start' | 'end' | 'cancel',
    text: string,
  ) {
    const {
      id,
      index,
      step: { start, end, cancel },
    } = target
    const value = Number(text)
    if (!Number.isInteger(value) || !text.trim() || value < -2147483648 || value > 2147483647)
      throw new Error(
        t(
          'TAE_PropertiesWindow_TimeAct_Invalid_Value',
          text,
          words('Column_' + field[0]!.toUpperCase() + field.slice(1)),
        ),
      )
    return edit(id, { kind: 'Set', index, start, end, cancel, [field]: value })
  }
  function start(id: ComboId, index: number) {
    run(api.call('tae/combo/start', { id, index }))
  }

  let baking = $state.raw<ComboPage>()
  let busy = $state(false)
  async function check(id: ComboId, number: string) {
    try {
      const name = await api.call('tae/combo/name', { id, number, replace: null })
      return { isSame: false, refusal: null, note: words('Bake_Becomes', name) }
    } catch (reason) {
      return { isSame: false, refusal: ApiError.from(reason).message }
    }
  }
  async function bake(id: ComboId, number: string) {
    busy = true
    try {
      const submit = (replace: number | null) => api.startTask('tae/combo/bake', { id, number, replace }).done
      let answer = await submit(null)
      if (answer.kind === 'Replace') {
        if (
          !(await confirm({
            title: t('SYS_Warning_Header'),
            text: words('Bake_Replace', answer.name),
            accept: t('INTERFACE_Message_Box_Yes'),
            cancel: t('INTERFACE_Message_Box_No'),
            danger: true,
          }))
        )
          return false
        answer = await submit(answer.version)
      }
      if (answer.kind === 'Added') {
        // Export is optional. Declining it never rolls back the undoable bake.
        baking = undefined
        run(exportAnimations(api, id.view, answer.animation, { text: '', exact: false }))
      }
    } finally {
      busy = false
    }
    return true
  }
</script>

<div class="builder">
  <p>{words('Hint')}</p>
  {#if result.error}
    <ErrorPanel compact error={result.error} onretry={result.refresh} />
  {:else if plan}
    {const id = $derived(plan.id)}
    <Section title={words('Add_Header')} tip={words('Add_Header_TT')}>
      <Button
        tip={words('Add_Selected_TT')}
        disabled={plan.selected === null}
        onclick={() =>
          plan.selected !== null && run(api.call('tae/combo/add', { view: id.view, animation: plan.selected }))}
      >
        {words('Add_Selected')}
      </Button>
    </Section>
    <Section title={words('Steps_Header')} tip={words('Steps_Header_TT')}>
      {#each plan.steps as step, index (index)}
        {const target = $derived({ id, index, step })}
        {const cut = $derived((plan.early ? step.cut.early : null) ?? step.cut.normal)}
        <div class={['step', current === index && 'active', step.animation === null && 'missing']}>
          <div class="row">
            <span>{index + 1}.</span>
            <Button
              plain
              disabled={step.animation === null}
              tip={step.alias || step.name}
              onclick={() => run(api.call('tae/view/select-animation', { view: id.view, animation: step.animation }))}
            >
              {step.name}
            </Button>
            <div class="controls">
              <IconButton
                icon="Play"
                label={words('Play_From_TT')}
                disabled={!transport.active}
                onclick={() => start(id, index)}
              />
              <IconButton
                icon="ArrowUp"
                label={words('Move_Up_TT')}
                disabled={index === 0 || current !== null}
                onclick={() => run(edit(id, { kind: 'Up', index }))}
              />
              <IconButton
                icon="ArrowDown"
                label={words('Move_Down_TT')}
                disabled={index === plan.steps.length - 1 || current !== null}
                onclick={() => run(edit(id, { kind: 'Down', index }))}
              />
              <IconButton
                icon="TrashO"
                label={words('Remove_TT')}
                disabled={current !== null}
                onclick={() => run(edit(id, { kind: 'Remove', index }))}
              />
            </div>
          </div>
          {#if step.alias}<span>{step.alias}</span>{/if}
          <div class="range">
            <div {@attach tooltip(words('Start_TT'))}>
              <span>{words('Column_Start')}</span>
              <NumberField
                label={words('Column_Start')}
                {target}
                value={String(step.start)}
                oncommit={(text, t) => set(t, 'start', text)}
              />
            </div>
            <div {@attach tooltip(words('End_TT'))}>
              <span>{words('Column_End')}</span>
              <NumberField
                label={words('Column_End')}
                {target}
                value={String(step.end)}
                oncommit={(text, t) => set(t, 'end', text)}
                disabled={cut !== null}
              />
            </div>
            <div {@attach tooltip(words('Cancel_TT'))}>
              <span>{words('Column_Cancel')}</span>
              <Combo
                label={words('Column_Cancel')}
                {target}
                options={choices(step)}
                value={String(step.cancel)}
                disabled={!step.choices.length && step.cancel < 0 ? words('Cancel_No_Flags') : false}
                onselect={(text, t) => set(t, 'cancel', text)}
              />
            </div>
          </div>
          <div class="row" {@attach tooltip(words('Cut_TT'))}>
            <span>{words('Column_Cut')}</span>
            {#if step.cut.normal !== null}
              <span class={cut === step.cut.normal ? 'in-use' : ''}>{words('Cut_Normal', step.cut.normal)}</span>
            {/if}
            {#if step.cut.early !== null}
              <span class={cut === step.cut.early ? 'in-use' : ''}>
                {words(
                  'Cut_Early',
                  step.cut.early,
                  step.cut.normal === null ? '' : ' (−' + (step.cut.normal - step.cut.early) + ')',
                )}
              </span>
            {/if}
            {#if cut === null}<span class="in-use">{step.end === -1 ? words('Cut_Clip_End') : step.end}</span>{/if}
          </div>
        </div>
      {:else}<p>{words('Empty')}</p>{/each}
    </Section>
    <Section title={words('Options_Header')} tip={words('Options_Header_TT')}>
      <Checkbox
        checked={plan.looping}
        tip={words('Loop_TT')}
        onchange={(enabled) => edit(id, { kind: 'Loop', enabled })}
      >
        {words('Loop')}
      </Checkbox>
      <Checkbox
        checked={plan.early}
        tip={words('Early_TT')}
        onchange={(enabled) => edit(id, { kind: 'Early', enabled })}
      >
        {words('Early')}
      </Checkbox>
    </Section>
    <Section title={words('Actions_Header')} tip={words('Actions_Header_TT')}>
      <div class="row">
        <Button
          primary
          icon="Play"
          tip={words('Play_TT')}
          disabled={!transport.active || !plan.steps.length}
          onclick={() => start(id, 0)}
        >
          {words('Play')}
        </Button>
        <Button
          icon="Stop"
          tip={words('Stop_TT')}
          disabled={current === null}
          onclick={() => run(api.call('tae/combo/stop', id))}
        >
          {words('Stop')}
        </Button>
        <Button
          tip={words('Clear_TT')}
          disabled={!plan.steps.length || current !== null}
          onclick={() => run(edit(id, { kind: 'Clear' }))}
        >
          {words('Clear')}
        </Button>
        <Button
          tip={words('Bake_TT')}
          disabled={busy || !transport.active || !plan.target || current !== null}
          onclick={() => (baking = plan)}
        >
          {words('Bake')}
        </Button>
      </div>
      {#if current !== null && active}
        <p>
          {words(
            status?.animation !== active.animation || status.pending
              ? 'Status_Loading'
              : status.playing
                ? 'Status_Playing'
                : 'Status_Paused',
            current + 1,
            plan.steps.length,
          )}
        </p>
        {#if status?.comboCut && !status.pending && status.animation === active.animation}
          {const cut = $derived(status.comboCut)}
          <p>
            {cut.earlier !== null ? words('Status_Cut_Early', cut.frame, cut.earlier) : words('Status_Cut', cut.frame)}
          </p>
        {/if}
      {/if}
    </Section>
    {#if baking?.target && baking.id.source === id.source && baking.id.view === id.view}
      {const draft = $derived(baking.id)}
      <NameDialog
        title={words('Bake_Title')}
        text={words('Bake_Text', baking.steps.length, baking.target[0]) + ' ' + words('Bake_Confirm_TT')}
        tip={words('Bake_ID_TT')}
        value={baking.target[1]}
        apply={words('Bake_Confirm')}
        check={(number) => check(draft, number)}
        onapply={(number) => bake(draft, number)}
        onclose={() => (baking = undefined)}
      />
    {/if}
  {:else if plan === null}<EmptyState title={words('No_Source')} />{/if}
</div>

<style>
  .builder {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.5rem;
    height: 100%;
    overflow: auto;
    box-sizing: border-box;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
    color: var(--kit-muted);
  }
  .step {
    display: grid;
    gap: 0.35rem;
    padding: 0.4rem 0.3rem;
    border-bottom: 1px solid var(--kit-line);
    border-left: 2px solid transparent;
  }
  .step.active {
    border-left-color: var(--ImGui_CheckMark);
  }
  .step.missing {
    color: var(--ImGui_Warning_Text_Color);
  }
  .row,
  .controls {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    align-items: center;
  }
  .controls {
    margin-inline-start: auto;
    gap: 0.1rem;
  }
  .range {
    display: grid;
    grid-template-columns: minmax(3.5rem, 1fr) minmax(3.5rem, 1fr) minmax(5.5rem, 2fr);
    gap: 0.35rem;
  }
  .range > div {
    min-width: 0;
  }
  .range span,
  .row span:not(.in-use) {
    color: var(--kit-muted);
  }
  .in-use {
    font-weight: 600;
  }
</style>
