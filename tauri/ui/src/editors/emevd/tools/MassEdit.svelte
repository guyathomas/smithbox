<!-- Mass Edit: other values for many arguments at once, with a list to choose from first (`EmevdMassEditTool.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import { Button, Checkbox, finishEdits, onEnter, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import type { EmevdMassEdit } from '../../../bindings/ed-emevd/tools'
  import { wholeOf } from '../ui/format'
  import { useEmevd } from '../ui/shared.svelte'
  import Result from './Result.svelte'
  import ScopeSelect from './ScopeSelect.svelte'
  import { formsOf, hasScope, isSame, numberError } from './state.svelte'
  import Tool from './Tool.svelte'
  import Working from './Working.svelte'

  const emevd = useEmevd()
  const { api, view } = emevd
  const forms = $derived(formsOf(api.id, view.view))
  const form = $derived(forms.massEdit)
  const job = $derived(forms.massEditing)
  let changed = $state(0)
  const answer = resource(() => {
    void [job.round, changed]
    return api.call('emevd/mass-edit/state', { view: view.view })
  })
  const last = $derived(answer.value)
  let failure = $state.raw<unknown>()

  const ANY = ''
  const kinds = ['None', 'Entity', 'EventFlag', 'Param', 'Text', 'MapId', 'MapPart'] as const
  const roles = $derived([
    { value: ANY, label: t('EMEVD_MassEditTool_Role_Any') },
    ...kinds.map((value) => ({ value, label: t(`EMEVD_MassEditTool_Role_${value}`) })),
  ])
  const ways = $derived(['Set', 'Add'].map((value) => ({ value, label: t(`EMEVD_MassEditTool_Op_${value}`) })))

  /** What the form says, or why it can't be done. The fields say it themselves when they have no number. */
  const wanted = $derived.by((): EmevdMassEdit | string => {
    const [from, to, number] = [wholeOf(form.from), wholeOf(form.to), wholeOf(form.number)]
    if (from === undefined) return numberError(form.from) ?? t('EMEVD_MassEditTool_Need_From')
    if (to === undefined && form.to.trim()) return numberError(form.to)!
    if (to !== undefined && to < from) return t('EMEVD_MassEditTool_Bad_Range')
    if (number === undefined) return numberError(form.number) ?? t('EMEVD_MassEditTool_Need_Operand')
    if (!hasScope(form.scope, emevd.panel)) return t('EMEVD_SearchTool_No_Scope')
    const { role, param, instruction, callTargets, add, scope } = form
    return {
      ...{ from, to: to ?? null, role, param: role === 'Param' ? param.trim() : '', instruction: instruction.trim() },
      ...{ callTargets, add, number, scope },
    }
  })
  const isStale = $derived(!!last && !isSame(last.edit, wanted))

  function preview() {
    // With the mouse the field may not have been left yet
    finishEdits()
    const edit = wanted
    if (typeof edit === 'string') return
    failure = undefined
    void job.run((options) => api.startTask('emevd/mass-edit/preview', { view: view.view, edit }, options))
  }
  async function act(what: () => Promise<unknown>) {
    failure = undefined
    try {
      await what()
    } catch (reason) {
      failure = reason
    }
    changed++
  }
  const include = (changes: number[] | null, included: boolean) =>
    act(() => api.call('emevd/mass-edit/include', { view: view.view, run: last?.run ?? 0, changes, included }))
  function apply() {
    finishEdits()
    // What the list shows is what is changed, and not what was written since
    if (last && isSame(last.edit, wanted)) {
      const { run } = last
      void act(() => api.call('emevd/mass-edit/apply', { view: view.view, run }))
    }
  }
</script>

{#snippet number(field: 'from' | 'to' | 'number', hint: string, tip: string)}
  <TextField
    value={form[field]}
    label={t(hint)}
    placeholder={t(hint)}
    error={numberError(form[field])}
    oncommit={(text) => void (form[field] = text)}
    {@attach tooltip(t(tip))}
  />
{/snippet}

{#snippet text(field: 'param' | 'instruction', key: string)}
  <TextField
    value={form[field]}
    label={t(`${key}_Hint`)}
    placeholder={t(`${key}_Hint`)}
    oncommit={(text) => void (form[field] = text)}
    {@attach tooltip(t(`${key}_TT`))}
  />
{/snippet}

{#snippet change({ id, cells: [where = '', what, old, now, mark] }: ListRow)}
  <Checkbox
    checked={mark === '1'}
    target={id}
    disabled={mark === 'x' && t('EMEVD_MassEditTool_Row_Out_Of_Range_TT')}
    onchange={(on, change) => include([change], on)}
    label={where}
    tip={t('EMEVD_MassEditTool_Row_Include_TT')}
  />
  <span
    class="kit-cut"
    {@attach tooltip({ text: `${where}\n${what}: ${old} → ${now}\n\n${t('EMEVD_Scan_Hit_TT')}`, wide: true })}
  >
    {where} <span class="what">{what}: {old} → {now}</span>
  </span>
{/snippet}

<Tool hint={t('EMEVD_MassEditTool_Hint')}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="fields"
    onkeydowncapture={(event) => (event.target instanceof HTMLInputElement ? onEnter(preview)(event) : undefined)}
  >
    <Section title={t('EMEVD_MassEditTool_Find_Header')} tip={t('EMEVD_MassEditTool_Find_Header_TT')}>
      {@render number('from', 'EMEVD_MassEditTool_From_Hint', 'EMEVD_MassEditTool_From_TT')}
      {@render number('to', 'EMEVD_MassEditTool_To_Hint', 'EMEVD_MassEditTool_To_TT')}
    </Section>
    <Section title={t('EMEVD_MassEditTool_Only_Header')} tip={t('EMEVD_MassEditTool_Only_Header_TT')}>
      <Select
        value={form.role ?? ANY}
        options={roles}
        onselect={(value) => void (form.role = value === ANY ? null : (value as EmevdMassEdit['role']))}
        label={t('EMEVD_MassEditTool_Only_Header')}
        tip={t('EMEVD_MassEditTool_Role_TT')}
      />
      {#if form.role === 'Param'}{@render text('param', 'EMEVD_MassEditTool_Param')}{/if}
      {@render text('instruction', 'EMEVD_MassEditTool_Instruction')}
      <Checkbox
        checked={form.callTargets}
        onchange={(on) => void (form.callTargets = on)}
        tip={t('EMEVD_MassEditTool_Call_Targets_TT')}
      >
        {t('EMEVD_MassEditTool_Call_Targets')}
      </Checkbox>
    </Section>
    <Section title={t('EMEVD_MassEditTool_Change_Header')} tip={t('EMEVD_MassEditTool_Change_Header_TT')}>
      <Select
        value={form.add ? 'Add' : 'Set'}
        options={ways}
        onselect={(value) => void (form.add = value === 'Add')}
        label={t('EMEVD_MassEditTool_Change_Header')}
        tip={t('EMEVD_MassEditTool_Op_TT')}
      />
      {@render number('number', `EMEVD_MassEditTool_${form.add ? 'Add' : 'Set'}_Hint`, 'EMEVD_MassEditTool_Operand_TT')}
    </Section>
  </div>
  <ScopeSelect bind:scope={form.scope} tip={t('EMEVD_MassEditTool_Scope_Header_TT')} />
  {#if typeof wanted === 'string'}<p role="status">{wanted}</p>{/if}
  <div class="buttons">
    <Button primary tip={t('EMEVD_MassEditTool_Preview_TT')} onclick={preview}>
      {t('EMEVD_MassEditTool_Preview')}
    </Button>
    <Button tip={t('EMEVD_MassEditTool_Apply_TT')} disabled={!last?.included || isStale || job.running} onclick={apply}>
      {t('EMEVD_MassEditTool_Apply', last?.included ?? 0)}
    </Button>
    <Button
      tip={t('EMEVD_MassEditTool_Clear_TT')}
      disabled={!last}
      onclick={() => act(() => api.call('emevd/mass-edit/clear', { view: view.view }))}
    >
      {t('EMEVD_SearchTool_Clear')}
    </Button>
  </div>
  <Working {job} label={t('EMEVD_MassEditTool_Header')} error={failure ?? answer.error} />
  {#if last}
    {const title = $derived(t('EMEVD_MassEditTool_Changes_Header'))}
    <Section {title} tip={t('EMEVD_MassEditTool_Changes_Header_TT')} fill={last.found > 0}>
      <p role="status">{t('EMEVD_MassEditTool_Changes_Done', last.found, last.files, last.subject)}</p>
      {#if last.misfits}<p class="warning">{t('EMEVD_MassEditTool_Out_Of_Range', last.misfits)}</p>{/if}
      {#if last.found}
        <div class="buttons">
          <Button tip={t('EMEVD_MassEditTool_Include_All_TT')} onclick={() => include(null, true)}>
            {t('EMEVD_MassEditTool_Include_All')}
          </Button>
          <Button tip={t('EMEVD_MassEditTool_Include_None_TT')} onclick={() => include(null, false)}>
            {t('EMEVD_MassEditTool_Include_None')}
          </Button>
        </div>
        <Result source="emevd/mass-edit" label={title} args={{ run: last.run, round: changed }} row={change} />
      {/if}
    </Section>
  {/if}
</Tool>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .what {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
