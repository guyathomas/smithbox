<!-- The binders by kind, and the scripts in them, with the character and the params that use each goal (`LuaFileList.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    aliasMode,
    look,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    Menu,
    SearchField,
    t,
    tooltip,
    Tree,
    VanillaMark,
    type MenuItem,
  } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { LuaBinderKind } from '../../../bindings/ed-lua/editor'
  import Dialogs, { type Asked } from './Dialogs.svelte'
  import { binderItems, fileCog, scriptItems, settingKeys } from './menus'
  import { listOutdated, run, useLua } from './shared.svelte'

  const lua = useLua()
  const { api, answer } = lua
  const panel = $derived(lua.panel)
  const settings = settingsOf(settingKeys)
  const withUsers = $derived(settings.values.LuaEditor_File_List_Display_Users)

  let list = $state<ReturnType<typeof Tree>>()
  let dialogs = $state<ReturnType<typeof Dialogs>>()

  /** The row of what is shown: that of a binder when its only script has none. */
  const active = $derived(
    panel?.container?.isLeaf === false && panel.script ? panel.script.script : panel?.container?.container,
  )
  const jump = $derived(active === undefined ? undefined : () => run(list!.reveal(active)))

  const create = () => run(dialogs!.ask('new'))
  /** With what the view shows once a click has arrived. */
  const askAfter = (what: Asked) => run(afterSelecting(() => dialogs!.ask(what)))

  /** What a row's cells hold, as `files.rs` puts them. */
  function read({ cells }: ListRow) {
    const [name = '', unsaved, character, alias, users, allUsers, problem, reverting, refusal, kind] = cells
    return {
      name,
      unsaved,
      character,
      alias,
      users,
      allUsers,
      problem,
      reverting,
      refusal,
      kind: kind as LuaBinderKind,
    }
  }

  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row || row.heading) return []
    const { name, refusal, kind } = read(row)
    if (row.depth === 2) {
      const binder = panel?.container ?? { name: '', kind: 'Other' }
      return scriptItems(binder, { kind, refusal }, askAfter)
    }
    const isScript = row.open === null || kind === 'Battle' || kind === 'Logic'
    return isScript ? scriptItems({ name, kind }, { kind, refusal }, askAfter) : binderItems({ name, kind }, askAfter)
  }

  function toggle(row: ListRow, open: boolean) {
    run(api.call('lua/files/unfold', { row: row.id, open }))
    // The list says why it can't be read
    if (open && !row.heading) void api.startTask('lua/open', { container: row.id }).done.catch(() => {})
  }
  const aliasStyle = $derived(
    aliasMode(settings.values.LuaEditor_File_List_Truncate_Aliases, look.Interface_Alias_Wordwrap_Model_Editor),
  )
</script>

{#snippet file(row: ListRow)}
  {const { name, unsaved, character, alias, users, allUsers, problem, reverting } = $derived(read(row))}
  {#if row.heading}
    {name}
  {:else}
    <span class="name"><VanillaMark status={row.vanilla}>{name}{unsaved}</VanillaMark></span>
    {#if reverting}
      <span class="warning" {@attach tooltip(t('LUA_FileList_Reverting_TT'))}>{reverting}</span>
    {/if}
    {#if character}
      <span class="muted" {@attach tooltip(t('LUA_FileList_Character_TT', character))}>{character}</span>
      {#if alias}
        <Alias text={alias} mode={aliasStyle} />
      {/if}
    {/if}
    {#if users && withUsers}
      <span
        class={['users', { muted: character && alias }]}
        {@attach tooltip(`${t('LUA_FileList_Users_TT')}\n${allUsers}`)}
      >
        {users}
      </span>
    {/if}
    {#if problem}
      <span class="warning" {@attach tooltip(problem)}><Icon name="ExclamationTriangle" /></span>
    {/if}
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <div class="top">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={() => fileCog(settings, create, jump)} />
      <div class="search">
        <SearchField
          value={panel.search.text}
          exact={panel.search.exact}
          onfilter={(text, exact) => api.call('lua/view/search', { text, exact })}
          onleave={() => list?.focus()}
          label={t('LUA_FileList_Header')}
        />
      </div>
      <IconButton icon="Plus" label={t('LUA_FileList_New_TT')} onclick={create} />
      <IconButton icon="Crosshairs" label={t('LUA_FileList_Go_To_Selection_TT')} disabled={!jump} onclick={jump} />
    </div>
    <Tree
      wrap={aliasStyle === 'wrap'}
      bind:this={list}
      source="lua/files"
      label={t('LUA_FileList_Header')}
      row={file}
      multiple={false}
      {active}
      outdated={listOutdated(api.id)}
      ontoggle={toggle}
      {menu}
    >
      {#snippet empty()}
        <EmptyState title={t(panel.search.text ? 'LUA_FileList_No_Match' : 'LUA_FileList_No_Files')} />
      {/snippet}
    </Tree>
  </div>
{/if}

<Dialogs bind:this={dialogs} {api} />

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1 1 6rem;
    min-width: 0;
  }

  .name,
  .muted,
  .warning,
  .users {
    flex: none;
  }

  .users {
    color: var(--ImGui_AliasName_Text);
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
