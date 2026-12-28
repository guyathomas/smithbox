<script lang="ts">
  import { resource } from '$lib/api'
  import { Checkbox, ErrorPanel, IconButton, SearchField, tooltip } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type {
    LuaBattleChoices,
    LuaBattleOptions,
    LuaBattlePicker,
    LuaBattleState,
  } from '../../../bindings/ed-lua/battle'
  import { l, type Session } from './session.svelte'
  import { tip } from './filters'
  type Kind = LuaBattlePicker | 'Target'
  let { session, data, kind }: { session: Pick<Session, 'api' | 'perform'>; data: LuaBattleState; kind: Kind } =
    $props()
  const prefs = settingsOf(['LuaEditor_Limit_To_Script_Character'])
  let expanded = $state(false)
  let filter = $state('')
  let offset = $state(0)
  const family = $derived(data.character?.length === 5 ? data.character.slice(0, 4) : undefined)
  const canLimit = $derived(!!family && (kind === 'Npc' || kind === 'Think'))
  const limited = $derived(canLimit && (prefs.values.LuaEditor_Limit_To_Script_Character ?? true))
  const cast = $derived(data.cast)
  const name = $derived('Battle_Character_' + (kind === 'Character' ? 'Self' : kind))
  const placeholder = $derived(l('Battle_' + (kind === 'Think' || kind === 'Npc' ? kind : 'Character') + '_Filter'))
  const empty = $derived(
    l(kind === 'Think' ? 'Battle_Think_Automatic' : kind === 'Target' ? 'Battle_Target_None' : 'Battle_Character_None'),
  )
  const selected = $derived.by(() => {
    if (kind === 'Think') return cast.automatic ? null : cast.think?.[0]
    if (kind === 'Npc') return cast.npc?.row
    if (kind === 'Target') return cast.target
    return cast.actor
  })
  const label = $derived.by(() => {
    if (kind === 'Think') {
      const value = cast.think?.[1]
      return value && cast.automatic ? l('Battle_Think_Automatic_Row', value) : (value ?? empty)
    }
    if (kind === 'Npc') return cast.npc?.label ?? (cast.actor ? l('Battle_Npc_Model_Only', cast.actor) : empty)
    if (kind === 'Target') return cast.target ? [cast.target, cast.target_alias].join(' ') : empty
    return cast.actor ? [cast.actor, cast.actor_alias].join(' ') : empty
  })
  const stamp = $derived(data.stamp)
  // Blurring the search can send its filter between mouse down and click.
  // The keyed choices stay valid while filtering the same page and battle.
  const picker = $derived(kind === 'Target' ? 'Character' : kind)
  const answer = resource(
    async () => {
      if (!expanded) return null
      const query: LuaBattleChoices = { stamp, kind: picker, filter, limit: limited, offset }
      const result = await session.api.call('lua/battle/choices', query)
      return { query, result }
    },
    { outdated: () => false },
  )
  const page = $derived.by(() => {
    if (!answer.value) return
    const { query, result } = answer.value
    if (query.stamp === stamp && query.kind === picker && query.limit === limited && query.offset === offset)
      return result
  })
  const last = $derived(offset + (page?.items.length ?? 0))
  function choose(item?: LuaBattleOptions['items'][number]) {
    expanded = false
    if (kind === 'Npc' || kind === 'Think') session.perform({ kind, row: item?.row ?? null })
    else session.perform({ kind, name: item?.character ?? null })
  }
</script>

<div class="pair">
  <span {@attach tooltip(tip(name))}>{l(name)}</span>
  <button
    class="picker"
    type="button"
    aria-label={l(name)}
    aria-expanded={expanded}
    onclick={() => {
      offset = 0
      expanded = !expanded
    }}
  >
    {label}
  </button>
</div>
{#if expanded}
  <div class="results">
    {#if canLimit && family}
      <Checkbox
        checked={limited}
        tip={l('Battle_Limit_To_Character_TT', data.character, family + '0', family + '9')}
        onchange={(v) => {
          offset = 0
          prefs.set({ LuaEditor_Limit_To_Script_Character: v })
        }}
      >
        {l('Battle_Limit_To_Character', family + 'x')}
      </Checkbox>
    {/if}
    <SearchField
      value={filter}
      label={placeholder}
      {placeholder}
      onfilter={(v) => {
        offset = 0
        filter = v
      }}
    />
    {#if answer.error}<ErrorPanel error={answer.error} onretry={answer.refresh} compact />{/if}
    {#if page}
      <div class="items" aria-busy={answer.loading}>
        {#if kind !== 'Character'}<button type="button" aria-pressed={selected == null} onclick={() => choose()}>
            {empty}
          </button>{/if}
        {#each page.items as item (item.row ?? item.character)}
          <button type="button" aria-pressed={selected === (item.row ?? item.character)} onclick={() => choose(item)}>
            {item.text}{item.uses_goal ? ' ' + l('Battle_Think_Uses_Goal') : ''}
          </button>
        {/each}
      </div>
      <div class="pages">
        {#if offset > 0}
          <IconButton
            plain
            icon="ChevronLeft"
            label={String(Math.max(1, offset - 127)) + ' – ' + String(offset)}
            onclick={() => (offset = Math.max(0, offset - 128))}
          />
        {/if}
        <small>{page.total ? offset + 1 + ' – ' + last + ' / ' : ''}{page.total}</small>
        {#if last < page.total}
          <IconButton
            plain
            icon="ChevronRight"
            label={String(last + 1) + ' – ' + Math.min(page.total, last + 128)}
            onclick={() => (offset = last)}
          />
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .pair {
    display: grid;
    grid-template-columns: minmax(5rem, 0.8fr) minmax(0, 1.45fr);
    align-items: center;
    gap: 0.35rem;
  }
  .picker,
  .items button {
    display: block;
    text-align: left;
    font: inherit;
    color: inherit;
    background: transparent;
    border: none;
    padding: 0.2rem 0.4rem;
    width: 100%;
  }
  .picker {
    background: var(--ImGui_FrameBg);
    text-overflow: ellipsis;
    overflow: hidden;
    white-space: nowrap;
    border-radius: 3px;
  }
  .picker:after {
    content: ' ▾';
  }
  .results {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0.3rem 0.25rem;
    border: 1px solid var(--ImGui_Border);
  }
  .items {
    overflow: auto;
    max-height: 14rem;
  }
  .items button {
    overflow-wrap: anywhere;
  }
  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
  button[aria-pressed='true'],
  .picker[aria-expanded='true'] {
    background: var(--ImGui_Header);
  }
  .pages {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }
</style>
