<script lang="ts">
  import { Button, Section, tooltip } from '$lib/kit'
  import type { LuaInterruptHistory, LuaInterruptOptions } from '../../../bindings/ed-lua/battle'
  import { l, type Session } from './session.svelte'
  let {
    session,
    options,
    history,
  }: { session: Session; options: LuaInterruptOptions | null; history: LuaInterruptHistory[] } = $props()
  let open = $state(true)
  function owner(target: string | null) {
    if (!target) return l('Interrupt_Not_Observed')
    if (target === 'TARGET_ENE_0') return l('Interrupt_On_Target')
    if (target === 'TARGET_SELF') return l('Interrupt_On_Self')
    return target
  }
  function describe(f: LuaInterruptHistory) {
    let outcome = l('Interrupt_Not_Taken')
    if (f.handled) {
      outcome = f.steps.length
        ? l('Interrupt_Taken_Steps', f.steps.map((s) => s.text).join(' → '))
        : l('Interrupt_Taken_Stop')
      if (f.calls.length) outcome += ' ' + l('Interrupt_Calls', f.calls.join(', '))
      if (f.replans) outcome += ' ' + l('Interrupt_Replans')
    }
    return l('Interrupt_Line', f.at.toFixed(2), f.effect === null ? f.kind : f.kind + ' ' + f.effect, f.by, outcome)
  }
  const fire = (interrupt: string, effect: number | null) => session.perform({ kind: 'Fire', interrupt, effect })
</script>

<Section bind:open title={l('Interrupt_Header')} tip={l('Interrupt_Header_TT')}>
  {#if open}
    {#if !options}<p>{l('Interrupt_None')}</p>
    {:else}
      <div class="row">
        <Button tip={l('Interrupt_Line_TT')} onclick={() => session.show(options.line)}>
          {l('Outline_Line', options.line)}
        </Button>
        {#if options.kinds.length}<span>{l('Interrupt_Fire')}</span>{/if}
        {#each options.kinds as [kind, line]}
          <Button tip={l('Interrupt_Fire_TT', kind, line)} onclick={() => fire(kind, null)}>{kind}</Button>
        {/each}
      </div>
      {#if options.effects.length}
        <div class="effects">
          <table>
            <thead>
              <tr>
                <th>{l('Interrupt_Col_SpEffect')}</th><th>{l('Interrupt_Col_On')}</th><th>
                  {l('Interrupt_Col_Reacts')}
                </th><th></th>
              </tr>
            </thead>
            <tbody>
              {#each options.effects as effect}
                <tr>
                  <td><button type="button" onclick={() => session.show(effect.line)}>{effect.name}</button></td>
                  <td>{owner(effect.target)}</td>
                  <td>{effect.reacts ? l('Interrupt_Yes') : '—'}</td>
                  <td>
                    <Button
                      tip={l('Interrupt_Fire_SpEffect_TT', effect.id)}
                      onclick={() => fire('ActivateSpecialEffect', effect.id)}
                    >
                      {l('Interrupt_Fire_Button')}
                    </Button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
      {#if history.length}
        <div class="row">
          <strong>{l('Interrupt_Fired')}</strong>
          <Button onclick={() => session.perform({ kind: 'ClearInterrupts' })}>{l('TAE_Log_Clear')}</Button>
        </div>
        {#each history as item}
          <p
            class={{ handled: item.handled }}
            {@attach tooltip(
              item.notes.map((n) => l('Outline_Line', n.line) + ' ' + n.message).join('\n') || undefined,
            )}
          >
            {describe(item)}
          </p>
        {/each}
      {:else}<p>{l('Interrupt_None_Fired')}</p>{/if}
    {/if}
  {/if}
</Section>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .effects {
    max-height: 14rem;
    overflow: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  td,
  th {
    text-align: left;
    padding: 0.2rem;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--ImGui_WindowBg);
  }
  td button {
    background: none;
    text-align: left;
    border: 0;
    color: inherit;
    font: inherit;
    overflow-wrap: anywhere;
  }
  td button:hover {
    background: var(--ImGui_Selection_Hover);
  }
  p {
    margin: 0;
    color: var(--ImGui_TextDisabled);
  }
  .handled {
    color: var(--ImGui_Benefit_Text_Color);
  }
</style>
