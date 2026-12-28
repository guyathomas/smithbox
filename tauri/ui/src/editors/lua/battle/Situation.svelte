<script lang="ts">
  import { Button, Checkbox, RangeField, SearchField, Section, Select, tooltip } from '$lib/kit'
  import type { LuaGoalReport, LuaInputReport } from '../../../bindings/ed-lua/battle'
  import { l, type Session } from './session.svelte'
  let { session, goal, running }: { session: Session; goal: LuaGoalReport; running: boolean } = $props()
  let filter = $state('')
  let open = $state(true)
  const shown = $derived(
    goal.inputs.filter(
      (i) => !filter || [i.detail, i.label].some((v) => v.toLowerCase().includes(filter.toLowerCase())),
    ),
  )
  function description(i: LuaInputReport) {
    const origin = i.from_npc ? 'Situation_From_Npc_TT' : i.live ? 'Situation_Live_TT' : undefined
    return l('Situation_Input_TT', i.detail, i.line) + (origin ? '\n' + l(origin) : '')
  }
</script>

<Section title={l('Battle_Situation_Header')} tip={l('Battle_Situation_Header_TT')} bind:open>
  {#if open}
    {#if goal.inputs.length}
      <div class="row">
        <SearchField
          label={l('Situation_Filter')}
          placeholder={l('Situation_Filter')}
          value={filter}
          onfilter={(v) => (filter = v)}
        />
        <Button tip={l('Situation_Reset_TT')} onclick={() => session.perform({ kind: 'ResetInputs' })}>
          {l('Situation_Reset')}
        </Button>
      </div>
      <div class="inputs">
        {#each shown as input (input.key)}
          {const value = $derived(input.value)}
          {const disabled = $derived(input.from_npc || (input.live && running))}
          <button type="button" {@attach tooltip(description(input))} onclick={() => session.show(input.line)}>
            {input.label}
            {#if disabled}<small>{l(input.from_npc ? 'Situation_From_Npc' : 'Situation_Live')}</small>{/if}
          </button>
          {#if value.kind === 'Boolean'}
            <Checkbox
              {disabled}
              label={input.label}
              checked={value.value}
              onchange={(v) => session.perform({ kind: 'Boolean', key: input.key, value: v })}
            />
          {:else if value.kind === 'Number'}
            <RangeField
              {disabled}
              bare
              label={input.label}
              value={value.value}
              range={{ step: 0.1 }}
              onchange={(v) => session.perform({ kind: 'Number', key: input.key, value: v })}
            />
          {:else}
            <Select
              {disabled}
              label={input.label}
              value={value.value ?? ''}
              options={[
                ...value.choices.map((choice) => ({ value: choice, label: choice })),
                { value: '', label: l('Situation_Other') },
              ]}
              onselect={(v) => session.perform({ kind: 'Choice', key: input.key, value: v || null })}
            />
          {/if}
        {/each}
      </div>
    {:else}
      <p>{l('Situation_No_Inputs')}</p>
    {/if}
    {#if goal.last_weight > 0}
      <div class="row">
        {l('Situation_Set_By')}
        <Button onclick={() => session.show(goal.last_weight)}>{l('Outline_Line', goal.last_weight)}</Button>
      </div>
    {/if}
    {#each goal.notes as note}
      <button class="note" type="button" onclick={() => session.show(note.line)}>
        {l('Outline_Line', note.line)} · {note.message}
      </button>
    {/each}
  {/if}
</Section>

<style>
  .row {
    display: flex;
    gap: 0.35rem;
    align-items: center;
  }
  .inputs {
    display: grid;
    grid-template-columns: minmax(5rem, 1.5fr) minmax(4rem, 1fr);
    gap: 0.28rem;
    align-items: center;
    max-height: 21rem;
    overflow: auto;
  }
  button {
    border: 0;
    text-align: left;
    padding: 0.18rem 0.28rem;
    background: transparent;
    color: inherit;
    font: inherit;
    overflow-wrap: anywhere;
  }
  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
  .note {
    color: var(--ImGui_Warning_Text_Color);
  }
  small,
  p {
    margin: 0;
    color: var(--ImGui_TextDisabled);
  }
</style>
