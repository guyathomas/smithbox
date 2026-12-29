<script lang="ts">
  import { Button, Checkbox, Section, tooltip } from '$lib/kit'
  import type { LuaActReport, LuaBattleState, LuaGoalReport } from '../../../bindings/ed-lua/battle'
  import { l, type Session } from './session.svelte'
  import { number, shortFunction } from './options'
  let { session, goal, data }: { session: Session; goal: LuaGoalReport; data: LuaBattleState } = $props()
  let open = $state(true)
  let hide = $state(false)
  const format = (id: number) => String(id).padStart(2, '0')
  const selected = $derived(data.running ? data.current?.[0] : data.selected)
  const visible = $derived(goal.acts.filter((act) => !hide || act.percent > 0))
  const title = (act: LuaActReport) =>
    [
      l('Battle_Act', act.id, act.function ?? '?'),
      l('Battle_Weight', number(act.weight)),
      ...act.subgoals,
      ...act.cooldowns,
      '',
      l('Battle_Act_Click_TT'),
    ].join('\n')
</script>

<Section title={l('Battle_Acts_Header')} tip={l('Battle_Acts_Header_TT')} bind:open>
  {#if open}
    <div class="row">
      <Button disabled={session.busy || data.loading} tip={l('Simulation_Toggle_TT')} onclick={session.toggle}>
        {l(data.running ? 'Simulation_Stop' : 'Simulation_Play')}
      </Button>
      <Checkbox checked={hide} onchange={(v) => (hide = v)}>{l('Battle_Hide_Zero')}</Checkbox>
    </div>
    {#if data.running}
      <div>
        {data.current
          ? l('Simulation_Now', format(data.current[0]), number(data.current[1], 1))
          : l('Simulation_Now_None')}
      </div>
      {#if data.recent.length}<small>{l('Simulation_History', data.recent.map(format).join(', '))}</small>{/if}
    {/if}
    <div class="list">
      <div class="entry labels">
        {#each ['Act', 'Function', 'Chance', 'Does'] as column (column)}<span>{l('Battle_Col_' + column)}</span>{/each}
      </div>
      {#each visible as act (act.id)}
        <button
          type="button"
          class={['entry', { dim: act.percent <= 0 }]}
          aria-pressed={selected === act.id}
          aria-label={l('Battle_Act', act.id, act.function ?? '?')}
          {@attach tooltip(title(act))}
          onclick={(e) => {
            if (e.detail < 2) session.perform({ kind: 'Play', act: act.id })
          }}
          ondblclick={() => session.show(act.line)}
        >
          <span>{format(act.id)}</span>
          <span>{shortFunction(act.function)}</span>
          <span class="chance">
            <span class="fill" style:width={Math.max(0, Math.min(100, act.percent)) + '%'}></span>
            <span>{number(act.percent, 1)}%</span>
          </span>
          <span
            {@attach tooltip(
              act.steps.map((s) => l('Battle_Step_Line', s.text, s.goal, s.line)).join('\n') || undefined,
            )}
          >
            {act.steps.map((s) => s.text).join(' → ') || l('Battle_No_Steps')}
          </span>
        </button>
      {/each}
    </div>
  {/if}
</Section>

<style>
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.55rem;
  }
  .list {
    max-height: 23rem;
    overflow: auto;
    font-variant-numeric: tabular-nums;
  }
  .entry {
    display: grid;
    grid-template-columns: 2rem minmax(4.6rem, 0.7fr) minmax(3.8rem, 0.72fr) minmax(4rem, 1.65fr);
    align-items: center;
    gap: 0.28rem;
    padding: 0.28rem 0.25rem;
    width: 100%;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .labels {
    position: sticky;
    top: 0;
    font-weight: 600;
    z-index: 1;
    background: var(--ImGui_WindowBg);
  }
  button {
    border: none;
    background: transparent;
    font: inherit;
    color: inherit;
  }
  button:nth-child(even) {
    background: var(--ImGui_TableRowBgAlt);
  }
  button[aria-pressed='true'] {
    background: var(--ImGui_Header);
  }
  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
  small,
  .dim {
    color: var(--ImGui_TextDisabled);
  }
  .chance {
    position: relative;
    background: var(--ImGui_FrameBg);
    border-radius: 2px;
    overflow: hidden;
    text-align: center;
    padding: 0.18rem;
  }
  .chance > span {
    position: relative;
  }
  .chance .fill {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--ImGui_PlotHistogram);
    opacity: 0.5;
  }
</style>
