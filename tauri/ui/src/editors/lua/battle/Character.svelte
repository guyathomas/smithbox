<script lang="ts">
  import { Button, RangeField, Section, Select, tooltip } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { LuaBattleState } from '../../../bindings/ed-lua/battle'
  import { l, type Session } from './session.svelte'
  import { number } from './options'
  import Picker from './Picker.svelte'

  let { data, session }: { data: LuaBattleState; session: Session } = $props()
  const cast = $derived(data.cast)
  const npc = $derived(cast.npc)
  const prefs = settingsOf(['LuaEditor_Team_Role_Mode', 'LuaEditor_Team_Attack_Time', 'LuaEditor_Team_Surround_Time'])
  let open = $state(true)
  const role = $derived(prefs.values.LuaEditor_Team_Role_Mode ?? 0)
  const modes = ['Attacker', 'Rotating', 'Manual']
  const times = [
    ['Attack', 0.5, 8],
    ['Surround', 0, 6],
  ] as const
  const swaps = $derived.by(() => {
    const descriptions = []
    if (npc?.model) {
      if (npc.model !== cast.actor) descriptions.push(l('Npc_Swap_Model', npc.model, npc.model_alias))
      if (npc.animations !== npc.model) descriptions.push(l('Npc_Swap_Animations', npc.animations))
      if (npc.textures !== npc.model) descriptions.push(l('Npc_Swap_Textures', npc.textures))
    }
    return descriptions.join(', ')
  })
  const position = (distance: number, bearing: number) => session.perform({ kind: 'Position', distance, bearing })
</script>

<Section bind:open title={l('Battle_Character_Header')} tip={l('Battle_Character_Header_TT')}>
  {#if open}
    <Picker {session} {data} kind={cast.has_npc ? 'Npc' : 'Character'} />
    {#if cast.has_think}<Picker {session} {data} kind="Think" />{/if}
    <div class="pair">
      <span {@attach tooltip(l('Battle_Team_Role_TT'))}>{l('Battle_Team_Role')}</span>
      <Select
        label={l('Battle_Team_Role')}
        value={String(role)}
        options={modes.map((name, i) => ({ value: String(i), label: l('Battle_Team_Role_' + name) }))}
        onselect={(v) => prefs.set({ LuaEditor_Team_Role_Mode: Number(v) })}
      />
    </div>
    {#if role === 1}
      {#each times as [name, min, fallback] (name)}
        {const field = $derived('Battle_Team_' + name + '_Time')}
        {const key = $derived(('LuaEditor_Team_' + name + '_Time') as `LuaEditor_Team_${typeof name}_Time`)}
        {const title = $derived(
          l(field)
            .replace(/%[.0-9]*f/, '')
            .trim(),
        )}
        <div class="pair">
          <span {@attach tooltip(l(field + '_TT'))}>{title}</span>
          <RangeField
            bare
            label={title}
            range={{ min, max: 120, step: 0.1 }}
            value={prefs.values[key] ?? fallback}
            onchange={(v) => prefs.set({ [key]: v })}
          />
        </div>
      {/each}
      {#if data.changes_in !== null}
        <p>
          {l(
            'Battle_Team_Now',
            l(data.role === 1 ? 'Battle_Team_Now_Surrounding' : 'Battle_Team_Now_Attacking'),
            number(data.changes_in, 1),
          )}
        </p>
      {/if}
    {/if}
    <Picker {session} {data} kind="Target" />
    <div class="pair">
      <span>{l('Battle_Target_Distance')} (m)</span>
      <RangeField
        bare
        disabled={!!data.walk}
        label={l('Battle_Target_Distance')}
        value={cast.distance}
        range={{ min: 0, max: 100, step: 0.05 }}
        onchange={(v) => position(v, cast.bearing)}
      />
    </div>
    <div class="pair">
      <span>{l('Battle_Target_Bearing')} (°)</span>
      <RangeField
        bare
        disabled={!!data.walk}
        label={l('Battle_Target_Bearing')}
        value={cast.bearing}
        range={{ min: -180, max: 180, step: 0.5 }}
        onchange={(v) => position(cast.distance, v)}
      />
    </div>
    {#if npc}
      <p>{l('Npc_Model', cast.actor, cast.actor_alias)}</p>
      {#if swaps}<p>{l('Npc_Swaps', swaps)}</p>{/if}
      {#if npc.masks}<p>{l('Npc_Masks', npc.masks.join(', '))}</p>{/if}
      <p>
        {npc.offsets.length
          ? l('Npc_Offsets', npc.offsets.map(([value, source]) => '+' + value + ' (' + source + ')').join(', '))
          : l('Npc_No_Offsets')}
      </p>
      {#if npc.variation !== null}<p>{l('Npc_Variation', npc.variation)}</p>{/if}
      <p>{npc.turn === null ? l('Npc_No_Turn') : l('Npc_Turn', number(npc.turn))}</p>
      {#if npc.radius !== null}<p>{l('Npc_Hit_Radius', number(npc.radius))}</p>{/if}
      <p {@attach tooltip([l('Npc_Resident_TT'), ...npc.resident].join('\n'))}>
        {l('Npc_Resident', npc.resident.length)}
      </p>
    {/if}
    <Button tip={l('Battle_Reset_Positions_TT')} onclick={() => session.perform({ kind: 'ResetPositions' })}>
      {l('Battle_Reset_Positions')}
    </Button>
    {#if cast.target_loaded}<p>{l('Battle_Gizmo_Hint')}</p>{/if}
    {#if cast.step}
      <p>
        {l('Viewer_Playing_Step', cast.step.text, cast.step.line)}
        {#if cast.turning}
          {l('Viewer_Turning', number(cast.turning[0]), cast.turning[1])}{/if}
      </p>
    {:else}<p>{l('Viewer_Playing_Step_None')}</p>{/if}
    {#each cast.skipped as [goal, clip]}<p class="warning">{l('Viewer_Skipped_Step', goal, clip)}</p>{/each}
  {/if}
</Section>

<style>
  .pair {
    display: grid;
    grid-template-columns: minmax(5rem, 0.8fr) minmax(0, 1.45fr);
    gap: 0.35rem;
    align-items: center;
  }
  p {
    margin: 0.08rem 0;
    color: var(--ImGui_TextDisabled);
    overflow-wrap: anywhere;
  }
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
