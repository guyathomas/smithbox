<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, RangeField, Section, Select, TextField, tooltip } from '$lib/kit'
  import { keyText, settingsOf } from '$lib/shell'
  import { sessionFor, fp, release } from './session.svelte'
  import { actions, interrupts } from './options'
  const project = useProject()
  const session = $derived(sessionFor(project.id))
  const data = $derived(session?.data)
  const walk = $derived(data?.walk)
  const movement = [
    ['Walk_Speed', 0.1, 30, 0.05, 2.5, 'm/s'],
    ['Run_Speed', 0.1, 30, 0.05, 5.5, 'm/s'],
    ['Eye_Height', 0.1, 20, 0.01, 1.6, 'm'],
    ['Jump_Speed', 0.5, 30, 0.05, 4.5, 'm/s'],
    ['Roll_Distance', 0.1, 20, 0.05, 3, 'm'],
    ['Roll_Time', 0.05, 5, 0.01, 0.6, 's'],
  ] as const
  type Action = (typeof actions)[number]
  type NumberKey = (typeof movement)[number][0]
  type Field =
    NumberKey | `${Action}_${'Interrupt' | 'SpEffects' | 'Duration'}` | 'Crosshair' | 'Attack_Damaged' | 'Attack_Reach'
  const pref = <T extends Field>(key: T) => ('LuaEditor_FirstPerson_' + key) as `LuaEditor_FirstPerson_${T}`
  const options = settingsOf([
    ...movement.map(([name]) => pref(name)),
    ...actions.flatMap((name) => [pref(`${name}_Interrupt`), pref(`${name}_Duration`), pref(`${name}_SpEffects`)]),
    pref('Crosshair'),
    pref('Attack_Damaged'),
    pref('Attack_Reach'),
  ])
  const values = $derived(options.values)
  const tested = $derived(data?.goal?.interrupts?.kinds.map(([name]) => name) ?? [])
  const keys = $derived({
    Attack: fp('Left_Click'),
    Guard: fp('Right_Click'),
    Estus: keyText('LuaEditor_FirstPerson_Estus'),
    Roll: keyText('LuaEditor_FirstPerson_Roll'),
    Jump: keyText('MapEditor_FirstPerson_Jump'),
  })
  function choose(action: Action) {
    const selected = values[pref(`${action}_Interrupt`)] ?? ''
    return interrupts(tested, selected).map((value) => ({
      value,
      label: value ? value + (tested.includes(value) ? ' ' + fp('Tested') : '') : fp('Interrupt_None'),
    }))
  }
</script>

<div class="first">
  <p>{fp('Hint')}</p>
  <Section title={fp('Walk_Header')} tip={fp('Walk_Header_TT')}>
    {#if session?.error}<ErrorPanel error={session.error} compact onretry={session.retry} />{/if}
    {#if walk && session}
      <p class="active">{fp(walk.captured ? 'State_Walking' : 'State_Paused', release())}</p>
      <Button onclick={session.leave}>{fp('Exit')}</Button>
      <p>{fp(walk.guard ? 'Guarding' : 'Not_Guarding')}</p>
      {#if walk.effects.length}<p>{fp('Target_SpEffects', walk.effects.join(', '))}</p>{/if}
    {:else}
      <Button
        onclick={session?.enter}
        disabled={!session || !!session.blocked || session.busy}
        tip={fp('Enter_TT', release())}
      >
        {fp('Enter')}
      </Button>
      {#if !session || session.blocked}<p class="warning">{session?.blocked ?? fp('No_Viewport')}</p>{/if}
    {/if}
    <p>{fp('Keys', keyText('MapEditor_FirstPerson_Run'), keys.Jump, keys.Roll, keys.Estus, release())}</p>
  </Section>
  <Section title={fp('Actions_Header')} tip={fp('Actions_Header_TT')}>
    {#each actions as name (name)}
      {const action = $derived(fp('Action_' + name))}
      {const type = $derived(pref(`${name}_Interrupt`))}
      {const ids = $derived(pref(`${name}_SpEffects`))}
      {const duration = $derived(pref(`${name}_Duration`))}
      <div class="action">
        <span {@attach tooltip(fp('Action_' + name + '_TT'))}>{action}<small>{keys[name]}</small></span>
        <Select
          value={values[type] ?? ''}
          label={action + ' ' + fp('Col_Interrupt')}
          options={choose(name)}
          onselect={(v) => options.set({ [type]: v })}
        />
        <div {@attach tooltip(fp('SpEffects_TT'))}>
          <TextField
            value={values[ids] ?? ''}
            maxlength={128}
            label={action + ' ' + fp('Col_SpEffects')}
            placeholder={fp('SpEffects_Hint')}
            oncommit={(v) => options.set({ [ids]: v })}
          />
        </div>
        <div {@attach tooltip(fp(name === 'Guard' ? 'Duration_Guard_TT' : 'Duration_TT'))} class="seconds">
          <RangeField
            bare
            value={values[duration] ?? 0.5}
            label={action + ' ' + fp('Col_Duration')}
            range={{ min: 0.05, max: 60, step: 0.05 }}
            onchange={(v) => options.set({ [duration]: v })}
          /> s
        </div>
      </div>
    {/each}
    <div class="pair">
      <Checkbox
        checked={values.LuaEditor_FirstPerson_Attack_Damaged ?? true}
        tip={fp('Attack_Damaged_TT')}
        onchange={(v) => options.set({ LuaEditor_FirstPerson_Attack_Damaged: v })}
      >
        {fp('Attack_Damaged')}
      </Checkbox>
      <div {@attach tooltip(fp('Attack_Reach_TT'))} class="seconds">
        <RangeField
          bare
          disabled={!values.LuaEditor_FirstPerson_Attack_Damaged}
          label={fp('Attack_Damaged')}
          value={values.LuaEditor_FirstPerson_Attack_Reach ?? 3}
          range={{ min: 0.1, max: 50, step: 0.05 }}
          onchange={(v) => options.set({ LuaEditor_FirstPerson_Attack_Reach: v })}
        /> m
      </div>
    </div>
  </Section>
  <Section title={fp('Movement_Header')}>
    {#each movement as [name, min, max, step, fallback, unit] (name)}
      <div class="pair">
        <span>{fp(name)}</span>
        <div class="seconds">
          <RangeField
            bare
            label={fp(name)}
            range={{ min, max, step }}
            value={values[pref(name)] ?? fallback}
            onchange={(v) => options.set({ [pref(name)]: v })}
          />
          {unit}
        </div>
      </div>
    {/each}
    <Checkbox
      checked={values.LuaEditor_FirstPerson_Crosshair ?? true}
      onchange={(v) => options.set({ LuaEditor_FirstPerson_Crosshair: v })}
    >
      {fp('Crosshair')}
    </Checkbox>
  </Section>
</div>

<style>
  .first {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.4rem;
    overflow: auto;
    height: 100%;
    container-type: inline-size;
  }
  .pair,
  .action {
    display: grid;
    align-items: center;
    grid-template-columns: minmax(6rem, 1fr) minmax(6rem, 1fr);
    gap: 0.3rem;
  }
  .action {
    grid-template-columns: minmax(4rem, 0.85fr) minmax(4rem, 1.35fr) minmax(4rem, 1fr) minmax(4rem, 0.75fr);
    padding: 0.35rem 0;
    border-bottom: 1px solid var(--ImGui_Border);
  }
  .action > *,
  .pair > * {
    min-width: 0;
  }
  .seconds {
    display: flex;
    gap: 0.25rem;
    align-items: center;
  }
  p,
  small {
    color: var(--ImGui_TextDisabled);
    margin: 0.1rem 0;
    display: block;
  }
  .active {
    color: var(--ImGui_Benefit_Text_Color);
  }
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
  @container (max-width:24rem) {
    .action {
      grid-template-columns: 1fr 1fr;
    }
  }
</style>
