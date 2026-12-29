<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Section, tooltip } from '$lib/kit'
  import type { LuaBattleState } from '../../../bindings/ed-lua/battle'
  import { filters } from './filters'
  import { l, type Session } from './session.svelte'
  let { data, session }: { data: LuaBattleState; session: Session } = $props()
  let open = $state(true)
  let show = $state(true)
  const { settings } = filters()
  const time = $derived(data.time)
  const current = $derived(time.current)
  const options = [
    ['LuaEditor_TimeAct_Effects', 'TAE_Show_Effects'],
    ['LuaEditor_TimeAct_Bullets', 'TAE_Show_Bullets'],
    ['LuaEditor_TimeAct_Log_All_Events', 'TAE_Log_All'],
  ] as const
  const stamp = $derived(data.stamp)
  const serial = $derived(time.log_revision)
  const log = resource(
    () => {
      void serial
      return open && serial ? session.api.call('lua/battle/log', stamp) : Promise.resolve([])
    },
    { outdated: () => false },
  )
  const records = $derived(log.value?.slice().reverse() ?? [])
</script>

<Section title={l('TAE_Header')} tip={l('TAE_Header_TT')} bind:open>
  {#if open}
    <div class="row">
      {#each options as [key, label] (key)}
        <Checkbox
          checked={settings.values[key] ?? false}
          tip={l(label + '_TT')}
          onchange={(v) => settings.set({ [key]: v })}
        >
          {l(label)}
        </Checkbox>
      {/each}
    </div>
    {#if data.cast.actor && !time.available}<p class="warning">{l('TAE_Why_No_Editor')}</p>{/if}
    {#if settings.values.LuaEditor_TimeAct_Effects && !time.effects}<p class="warning">{l('TAE_No_Fx_Editor')}</p>{/if}
    {#if time.problem}<p class="warning">{time.problem}</p>{/if}
    {#if current}
      <div>
        {l(
          'TAE_Playing',
          current.name,
          current.source ?? '-',
          current.time.toFixed(2),
          current.duration.toFixed(2),
          current.fired,
          current.events.length,
        )}
      </div>
      {#if current.imported}<p>{l('TAE_Imported', current.imported)}</p>{/if}
      {#if !current.source && time.available}<p>{l('TAE_Why_No_Animation', current.name)}</p>{/if}
    {:else}
      <p>{l('TAE_Nothing_Playing')}</p>
    {/if}
    <p>{l('TAE_Counts', time.running, time.bullets)}</p>
    {#if current?.events.length}
      <Checkbox checked={show} onchange={(v) => (show = v)}>{l('TAE_Show_Events')}</Checkbox>
      {#if show}
        <div class="scroll">
          <table>
            <thead>
              <tr><th>{l('TAE_Col_Time')}</th><th>{l('TAE_Col_Event')}</th><th>{l('TAE_Col_State')}</th></tr>
            </thead>
            <tbody>
              {#each current.events as event, i}
                {const fired = $derived(i < current.fired)}
                {const active = $derived(fired && (event.end === null || event.end > current.time))}
                <tr class={{ active, pending: !fired }} {@attach tooltip(event.summary || undefined)}>
                  <td>{event.start.toFixed(2)}–{event.end?.toFixed(2) ?? '∞'}</td>
                  <td>{event.name}</td><td>{l('TAE_State_' + (active ? 'Running' : fired ? 'Done' : 'Pending'))}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    {/if}
    {#if time.active.length}<div {@attach tooltip(l('TAE_SpEffects_On_TT'))}>
        {l('TAE_SpEffects_On', time.active.join(', '))}
      </div>{/if}
    <div class="row">
      <strong {@attach tooltip(l('TAE_Log_TT'))}>{l('TAE_Log')}</strong>
      <Button disabled={!records.length} onclick={() => session.perform({ kind: 'ClearLog' })}>
        {l('TAE_Log_Clear')}
      </Button>
    </div>
    {#if log.error}<ErrorPanel compact error={log.error} onretry={log.refresh} />{/if}
    {#if records.length}
      <div class="scroll">
        {#each records as row}
          <div
            class={{
              warning: row.kind === 'Problem',
              active: row.kind === 'Effect' || row.kind === 'SpEffect',
              pending: row.kind === 'Event',
            }}
          >
            {l('TAE_Log_Line', row.scene.toFixed(2), row.animation, row.time.toFixed(2), row.name, row.detail)}
          </div>
        {/each}
      </div>
    {:else}<p>{l('TAE_Log_Empty')}</p>{/if}
  {/if}
</Section>

<style>
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .scroll {
    overflow: auto;
    max-height: 10.5rem;
    border: 1px solid var(--ImGui_Border);
  }
  .scroll > div {
    padding: 0.25rem;
    overflow-wrap: anywhere;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 0.2rem 0.3rem;
    text-align: left;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--ImGui_WindowBg);
  }
  tr:nth-child(even),
  .scroll > div:nth-child(even) {
    background: var(--ImGui_TableRowBgAlt);
  }
  p,
  .pending {
    margin: 0.04rem 0;
    color: var(--ImGui_TextDisabled);
  }
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
  .active {
    color: var(--ImGui_Benefit_Text_Color);
  }
</style>
