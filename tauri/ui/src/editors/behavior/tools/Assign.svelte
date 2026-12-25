<!-- Which variable is linked to which field of what was found, with everything it does before it is done. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, finishEdits, NumberField, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import type { BehaviorAssignMember, BehaviorObjectsFound } from '../../../bindings/ed-havok/behavior_tools'
  import type { Behavior } from '../ui/shared.svelte'
  import Choice from './Choice.svelte'
  import Found from './Found.svelte'
  import IntField from './IntField.svelte'
  import { usePlan } from './planning.svelte'
  import type { AssignForm } from './state.svelte'

  interface Props {
    behavior: Behavior
    form: AssignForm
    found: BehaviorObjectsFound | null
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { behavior, form, found, call }: Props = $props()
  const { api, of, info } = untrack(() => behavior)

  const choices = resource(() => {
    void [found?.id, info.value?.doc]
    return api.call('behavior/assign/choices', of)
  })
  const members = $derived(choices.value?.members ?? [])
  const variables = $derived(choices.value?.variables ?? [])
  $effect(() => {
    const now = choices.value
    if (now) untrack(() => form.take(now))
  })

  const planned = usePlan(
    untrack(() => form),
    () => (found?.count && !found.isStale ? found.id : null),
    () => form.settings,
    (found, settings) => api.call('behavior/assign/plan', { ...of, found, settings }),
    (act) => call(act),
  )
  const plan = $derived(planned.plan)

  function apply() {
    // With the mouse the last field may not have been left yet, and then the plan is another
    finishEdits()
    if (!plan || !found || !planned.isReady) return
    const id = found.id
    void call(async () => {
      form.result = { found: id, ...(await api.call('behavior/assign/apply', { ...of, plan: plan.id })) }
    })
  }

  const label = ({ name, ty, count }: BehaviorAssignMember) =>
    count === found?.count ? `m_${name}  (${ty})` : `m_${name}  (${ty}, ${t('HAVOK_VarAssign_Member_Some', count)})`
  const isWord = $derived(
    ['VARIABLE_TYPE_BOOL', 'VARIABLE_TYPE_INT8', 'VARIABLE_TYPE_INT16', 'VARIABLE_TYPE_INT32'].includes(form.ty),
  )
  function setReal(text: string) {
    const value = Number(text.trim() || NaN)
    if (Number.isFinite(value)) form.real = value
  }

  const TONES: Record<string, string> = { Bind: 'good', Replace: 'good', Already: '' }
  /** So many errors are listed. */
  const MOST = 20
</script>

{#snippet status([kind = '', text = '']: string[])}
  <span class={TONES[kind] ?? 'warning'}>{text}</span>
  {' '}
{/snippet}

{#if !found}
  <p>{t('HAVOK_VarAssign_Assign_No_Matches')}</p>
{:else}
  <p>
    {found.query.inBinder
      ? t('HAVOK_VarAssign_Matches_Files', found.count, found.files, found.searched)
      : t('HAVOK_VarAssign_Matches', found.count)}
  </p>
  {#if found.count}
    {#if found.isStale}<p class="warning">{t('HAVOK_VarAssign_Matches_Data_Stale')}</p>{/if}

    <Section title={t('HAVOK_VarAssign_Variable_Header')} tip={t('HAVOK_VarAssign_Variable_Header_TT')}>
      <TextField
        value={form.variable}
        oncommit={(text) => void (form.variable = text)}
        label={t('HAVOK_VarAssign_Variable_Header')}
        placeholder={t('HAVOK_VarAssign_Variable_Hint')}
        {@attach tooltip({ text: t('HAVOK_VarAssign_Variable_TT'), wide: true })}
      />
      {#if variables.length}
        <Combo
          value=""
          options={variables.map(({ name, ty }, index) => ({ value: String(index), label: `${name}  (${ty})` }))}
          text=""
          label={t('HAVOK_VarAssign_Variable_Pick_TT')}
          placeholder={t('HAVOK_VarAssign_Variable_Pick_TT')}
          onselect={(index) => {
            const { name, ty } = variables[Number(index)]!
            form.variable = name
            if (choices.value?.types.includes(ty)) form.ty = ty
          }}
        />
      {/if}
    </Section>

    <Section title={t('HAVOK_VarAssign_New_Variable_Header')} tip={t('HAVOK_VarAssign_New_Variable_Header_TT')}>
      <Checkbox
        checked={form.create}
        onchange={(on) => void (form.create = on)}
        tip={t('HAVOK_VarAssign_Create_Missing_TT')}
      >
        {t('HAVOK_VarAssign_Create_Missing')}
      </Checkbox>
      {#if form.create}
        <Select
          value={form.ty}
          options={(choices.value?.types ?? [form.ty]).map((ty) => ({ value: ty, label: ty }))}
          label={t('HAVOK_VarAssign_New_Variable_Header')}
          tip={t('HAVOK_VarAssign_Variable_Type_TT')}
          onselect={(ty) => void (form.ty = ty)}
        />
        {#if form.ty === 'VARIABLE_TYPE_REAL'}
          <NumberField
            value={String(form.real)}
            oncommit={setReal}
            label={t('HAVOK_VarAssign_Initial_Value')}
            {@attach tooltip({ text: t('HAVOK_VarAssign_Initial_Value_TT'), wide: true })}
          />
        {:else if isWord}
          <IntField
            value={form.int}
            label={t('HAVOK_VarAssign_Initial_Value')}
            tip={t('HAVOK_VarAssign_Initial_Value_TT')}
            onchange={(value) => void (form.int = value)}
          />
        {/if}
      {/if}
    </Section>

    <Section title={t('HAVOK_VarAssign_Member_Header')} tip={t('HAVOK_VarAssign_Member_Header_TT')}>
      {#if members.length}
        <Combo
          value={form.member ?? ''}
          options={members.map((member) => ({ value: member.name, label: label(member) }))}
          label={t('HAVOK_VarAssign_Member_Header')}
          tip={t('HAVOK_VarAssign_Member_TT')}
          onselect={(name) => {
            const member = members.find((member) => member.name === name)
            if (member) form.pick(member)
          }}
        />
      {:else if choices.value}
        <p>{t('HAVOK_VarAssign_No_Members')}</p>
      {/if}
    </Section>

    <Section title={t('HAVOK_VarAssign_When_Bound_Header')} tip={t('HAVOK_VarAssign_When_Bound_Header_TT')}>
      <Choice
        value={form.replace ? 'Replace' : 'Skip'}
        options={(['Skip', 'Replace'] as const).map((value) => ({
          value,
          label: t(`HAVOK_VarAssign_When_Bound_${value}`),
          tip: t(`HAVOK_VarAssign_When_Bound_${value}_TT`),
        }))}
        label={t('HAVOK_VarAssign_When_Bound_Header')}
        onselect={(value) => void (form.replace = value === 'Replace')}
      />
    </Section>

    <div>
      <Button primary disabled={!planned.isReady || !plan?.changes} tip={t('HAVOK_VarAssign_Apply_TT')} onclick={apply}>
        {t('HAVOK_VarAssign_Apply', plan?.changes ?? 0)}
      </Button>
    </div>
    {#if form.result?.found === found.id}
      <p role="status">{form.result.text}</p>
      {#each form.result.errors.slice(0, MOST) as error, index (index)}<p class="warning">{error}</p>{/each}
      {#if form.result.errors.length > MOST}
        <p class="hint">{t('HAVOK_BehaviorActions_And_More', form.result.errors.length - MOST)}</p>
      {/if}
    {/if}

    {#if !found.isStale}
      {const title = $derived(t('HAVOK_VarAssign_Preview_Header'))}
      <Section
        {title}
        tip={t('HAVOK_VarAssign_Preview_Header_TT')}
        fill={!!plan && form.showPlan}
        bind:open={form.showPlan}
      >
        {#if plan}
          {#each plan.files as { label, variable, counts } (label)}
            <div>
              <p class="hint">{label}</p>
              <p>{variable}</p>
              <p>{counts}</p>
            </div>
          {/each}
          {#if form.showPlan}
            <Found
              source="behavior/assign/rows"
              of={{ ...of, tool: 'Assign' }}
              id={plan.id}
              label={title}
              before={status}
              bind:filter={form.planFilter}
            />
          {/if}
        {:else if !form.settings}
          <p>{t('HAVOK_VarAssign_Preview_Needs_Inputs')}</p>
        {/if}
      </Section>
    {/if}
  {/if}
{/if}
