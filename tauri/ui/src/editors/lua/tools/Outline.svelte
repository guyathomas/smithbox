<!--
  Act Outline: what the shown script defines, and the SpEffects and animations that it uses, with links to the Param, Animation and
  Time Act Editor (`LuaOutline.cs`).
-->
<script lang="ts">
  import { resource } from '$lib/api'
  import {
    Checkbox,
    ContextMenu,
    EmptyState,
    ErrorPanel,
    Rows,
    SearchField,
    t,
    Tabs,
    tooltip,
    type MenuItem,
  } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { LuaOutlineDefinition, LuaOutlineReference } from '../../../bindings/ed-lua/editor'
  import { run, scriptOutdated, useLua } from '../ui/shared.svelte'
  import { formsOf } from './state.svelte'

  const lua = useLua()
  const { api } = lua
  const form = $derived(formsOf(api.id).outline)
  const script = $derived(lua.panel?.script?.read ? lua.panel.script.script : undefined)
  const answer = resource(
    () => {
      const { text, exact } = form
      return script === undefined ? Promise.resolve(null) : api.call('lua/outline', { script, text, exact })
    },
    { outdated: scriptOutdated(api.id) },
  )
  const outline = $derived(answer.value)
  const definitions = $derived(outline?.definitions.filter(({ isFunction }) => isFunction || form.withValues) ?? [])
  const isAnimations = $derived(form.page === 'animations')
  const references = $derived((isAnimations ? outline?.animations : outline?.spEffects) ?? [])

  const show = (line: number) => {
    if (script !== undefined) run(api.call('lua/view/show-line', { script, line }))
  }

  /** The use of each ID that a click shows next, so that clicking again walks through them. */
  const next = new Map<string, number>()
  function showNext({ id, uses }: LuaOutlineReference) {
    const key = `${script}/${form.page}/${id}`
    const index = (next.get(key) ?? 0) % uses.length
    next.set(key, index + 1)
    show(uses[index]!.line)
  }

  const useText = ({ line, call }: { line: number; call: string }) => t('LUA_Outline_Use', line, call)
  const go = (command: string) => () => run(navigate(command, api.id))
  function links({ id }: LuaOutlineReference): MenuItem[] {
    if (!isAnimations) {
      return [
        { label: t('LUA_Outline_Go_Param'), onselect: go(`param/select/-1/SpEffectParam/${id}`) },
        { label: t('LUA_Outline_Go_Param_New_View'), onselect: go(`param/select/new/SpEffectParam/${id}`) },
      ]
    }
    const character = outline?.character
    const about = character
      ? { tip: t('LUA_Outline_Character_TT', character) }
      : { disabled: t('LUA_Outline_No_Character_TT') }
    return [
      { label: t('LUA_Outline_Go_Animation'), ...about, onselect: go(`animation/open/${character}/${id}`) },
      { label: t('LUA_Outline_Go_Time_Act'), ...about, onselect: go(`tae/select/${character}/${id}`) },
    ]
  }
  const menu = (of: LuaOutlineReference): MenuItem[] => [
    ...of.uses.map((use) => ({ label: useText(use), onselect: () => show(use.line) })),
    '-',
    ...links(of),
  ]

  const nameOf = ({ name, isFunction }: LuaOutlineDefinition) => (isFunction ? name : `${name} =`)
  const titleOf = ({ id, name, uses }: LuaOutlineReference) =>
    [id, name, uses.length > 1 ? `(${uses.length})` : ''].filter(Boolean).join('  ')
  const none = $derived(
    form.text
      ? 'LUA_Outline_No_Match'
      : { definitions: undefined, effects: 'LUA_Outline_No_SpEffects', animations: 'LUA_Outline_No_Animations' }[
          form.page
        ],
  )
</script>

{#snippet definition(index: number)}
  {const of = $derived(definitions[index]!)}
  <button
    type="button"
    class={{ inner: !of.isTopLevel }}
    onclick={() => show(of.line)}
    {@attach tooltip(t('LUA_Outline_Line', of.line))}
  >
    {nameOf(of)}
  </button>
{/snippet}

{#snippet reference(index: number)}
  {const of = $derived(references[index]!)}
  <ContextMenu label={titleOf(of)} items={() => menu(of)}>
    <button
      type="button"
      onclick={() => showNext(of)}
      {@attach tooltip(`${of.uses.map(useText).join('\n')}\n\n${t('LUA_Outline_Ref_TT')}`)}
    >
      {titleOf(of)}
    </button>
  </ContextMenu>
{/snippet}

{#snippet page()}
  {const isDefinitions = $derived(form.page === 'definitions')}
  {const count = $derived(isDefinitions ? definitions.length : references.length)}
  <div class="page">
    <div class="top">
      <div class="search">
        <SearchField
          value={form.text}
          exact={form.exact}
          onfilter={(text, exact) => void Object.assign(form, { text, exact })}
          label={t('LUA_Outline_Header')}
        />
      </div>
      {#if isDefinitions}
        <Checkbox
          checked={form.withValues}
          onchange={(on) => void (form.withValues = on)}
          tip={t('LUA_Outline_Show_Values_TT')}
        >
          {t('LUA_Outline_Show_Values')}
        </Checkbox>
      {/if}
    </div>
    {#if answer.error}
      <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
    {:else if !outline}
      <EmptyState title={t('LUA_Script_None_Selected')} />
    {:else if !outline.isValid}
      <EmptyState title={t('LUA_Outline_Not_Valid')} />
    {:else if count}
      <div class="list">
        <Rows {count} row={isDefinitions ? definition : reference} role="group" aria-label={t('LUA_Outline_Header')} />
      </div>
    {:else if none}
      <EmptyState title={t(none)} />
    {/if}
  </div>
{/snippet}

<Tabs
  tabs={[
    { id: 'definitions', label: t('LUA_Outline_Tab_Definitions'), tip: t('LUA_Outline_Header_TT') },
    { id: 'effects', label: t('LUA_Outline_Tab_SpEffects'), tip: t('LUA_Outline_Tab_SpEffects_TT') },
    { id: 'animations', label: t('LUA_Outline_Tab_Animations'), tip: t('LUA_Outline_Tab_Animations_TT') },
  ]}
  selected={form.page}
  onselect={(id) => void (form.page = id as typeof form.page)}
  label={t('LUA_Outline_Header')}
  children={page}
/>

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.4rem;
    min-width: 0;
    min-height: 0;
    padding: 0.4rem;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  .search {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .list {
    display: flex;
    flex: 1 0 16rem;
    flex-direction: column;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }

  button {
    flex: 1;
    overflow: hidden;
    min-width: 0;
    padding: 0 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: pre;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .inner {
    padding-left: 1.5rem;
  }
</style>
