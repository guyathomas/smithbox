<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, Section, tooltip } from '$lib/kit'
  import { l, sessionFor } from './session.svelte'
  import Acts from './Acts.svelte'
  import Character from './Character.svelte'
  import Interrupts from './Interrupts.svelte'
  import Situation from './Situation.svelte'
  import TimeAct from './TimeAct.svelte'
  const api = useProject()
  const session = $derived(sessionFor(api.id))
  const data = $derived(session?.data)
  const goal = $derived(data?.goal)
  const tableName = (name: string) => (name.startsWith('Goal.') ? name.slice(5) : name)
  const title = (name: string) =>
    name === 'Activate'
      ? l('Battle_Table_Battle')
      : name === 'Goal.Kengeki_Activate'
        ? l('Battle_Table_Kengeki')
        : tableName(name)
  const tip = (name: string) =>
    name === 'Activate'
      ? l('Battle_Table_Battle_TT')
      : name === 'Goal.Kengeki_Activate'
        ? l('Battle_Table_Kengeki_TT')
        : l('Battle_Table_Called_TT', tableName(name))
</script>

<div class="battle">
  {#if session?.error}<ErrorPanel compact error={session.error} onretry={session.retry} />{/if}
  {#if session && data && goal}
    <Section title={l('Battle_Header')} tip={l('Battle_Header_TT')}>
      <div class="heading">
        <strong>{goal.name}</strong>
        <Button tip={l('Outline_Line', goal.activate)} onclick={() => session.show(goal.activate)}>
          {tableName(goal.table)}
        </Button>
        {#if goal.kind}
          <span {@attach tooltip(l('Battle_Kind_' + goal.kind + '_TT'))}>{l('Battle_Kind_' + goal.kind)}</span>
        {/if}
      </div>
      {#if goal.tables.length > 1}
        <div class="heading">
          {#each goal.tables as name (name)}
            <button
              type="button"
              aria-pressed={goal.table === name}
              {@attach tooltip(tip(name))}
              onclick={() => session.perform({ kind: 'Table', name })}
            >
              {title(name)}
            </button>
          {/each}
        </div>
      {/if}
      {#if data.status}<p>{data.status}</p>{/if}
      {#if data.problem}<p class="warning">{data.problem}</p>{/if}
    </Section>
    <Character {session} {data} />
    <TimeAct {session} {data} />
    <Situation {session} {goal} running={data.running} />
    <Acts {session} {goal} {data} />
    <Interrupts {session} options={goal.interrupts} history={data.history} />
  {:else if data?.why}
    <EmptyState title={data.why} />
  {:else if !session?.error}
    <EmptyState title={l('Script_None_Selected')} />
  {/if}
</div>

<style>
  .battle {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    overflow: auto;
    padding: 0.45rem;
    height: 100%;
    overflow-wrap: anywhere;
  }
  .heading {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
  p {
    margin: 0;
  }
  span {
    color: var(--ImGui_TextDisabled);
  }
  button {
    font: inherit;
    color: inherit;
    border: 1px solid var(--ImGui_Border);
    border-radius: 0.2rem;
    padding: 0.25rem 0.45rem;
    background: var(--ImGui_FrameBg);
  }
  button[aria-pressed='true'] {
    background: var(--ImGui_Header);
  }
  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
