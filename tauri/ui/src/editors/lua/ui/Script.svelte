<!--
  The script that is shown, as text, with what is wrong with it above (`LuaScriptView.cs`). It is only read until editing is
  turned on. What is typed is applied when the editor is left.
-->
<script lang="ts" module>
  import type { ProjectId } from '$lib/api'

  /** The last jump of each project that was followed, so that the panel doesn't go there again when it is made anew. */
  const followed = new Map<ProjectId, number>()
</script>

<script lang="ts">
  import { ApiError, resource } from '$lib/api'
  import {
    CodeEditor,
    lua as language,
    type CodeEdit,
    type CodeMarker,
    type CommitResult,
    type CompletionContext,
    type CompletionItem,
    type EditStatus,
    type HoverDoc,
    type Refusal,
    type Word,
  } from '$lib/code-editor'
  import { EmptyState, ErrorPanel, Icon, IconButton, Menu, Progress, t, tooltip, type MenuItem } from '$lib/kit'
  import { defineMenus, Job, report, settingsOf } from '$lib/shell'
  import type { LuaSuggestionKind } from '../../../bindings/ed-lua/editor'
  import { searchFor } from '../tools/state.svelte'
  import Dialogs, { type Asked } from './Dialogs.svelte'
  import { binderItems, scriptItems, scriptSettings, settingKeys } from './menus'
  import { isEditing, run, scriptOutdated, setEditing, useLua } from './shared.svelte'

  const lua = useLua()
  const { api, answer, view } = lua
  const panel = $derived(lua.panel)
  const settings = settingsOf(settingKeys)
  let editor = $state<ReturnType<typeof CodeEditor<Target>>>()
  let dialogs = $state<ReturnType<typeof Dialogs>>()
  let status = $state.raw<EditStatus>()

  interface Target {
    script: number
    title: string
  }

  /** The one to show, once it is text. */
  const id = $derived(panel?.script?.read ? panel.script.script : undefined)
  const text = resource(() => (id === undefined ? Promise.resolve(null) : api.call('lua/script', { script: id })), {
    outdated: scriptOutdated(api.id),
  })
  const script = $derived(text.value?.script === id ? (text.value ?? undefined) : undefined)
  const editing = $derived(isEditing(api.id))
  $effect(() => view.describe(panel?.script?.name ?? panel?.container?.name ?? ''))

  const markers = $derived(
    script && {
      version: script.revision,
      items: script.problems.map((problem): CodeMarker => ({ ...problem, severity: 'error' })),
    },
  )
  const refused = $derived(status?.pending ? status.refused : undefined)
  const problem = $derived(script?.problems[0])

  async function commit({ target, text, version, follows }: CodeEdit<Target>): Promise<CommitResult> {
    const done = await api.call('lua/script/apply', { script: target.script, text, revision: version, follows })
    return { state: done.state === 'Applied' ? 'applied' : 'unchanged', version: done.revision }
  }
  function discarded({ target }: CodeEdit<Target>, refused?: Refusal) {
    const message = t('LUA_Script_Discarded', target.title, refused?.message ?? t('CODE_Not_Applied'))
    report(new ApiError({ code: 'Invalid', message, details: null }))
  }

  const jump = $derived(panel?.jump ?? undefined)
  const jumpNumber = $derived(jump?.number)
  $effect(() => {
    if (jumpNumber === undefined || !jump || !editor || followed.get(api.id) === jumpNumber) return
    if (jump.script !== panel?.script?.script) return
    followed.set(api.id, jumpNumber)
    editor.goTo(jump.line - 1, { key: String(jump.script) })
  })

  // ---- Names ----

  /** Reads what the binder and the library define. Until then suggestions and explanations know less. */
  const reading = new Job()
  $effect(() => {
    if (id === undefined) return
    void reading.run((options) => api.startTask('lua/names/read', { script: id }, options))
    return () => reading.cancel()
  })
  const known = resource(
    () => {
      void reading.round
      return id === undefined ? Promise.resolve([]) : api.call('lua/suggest', { script: id })
    },
    { outdated: scriptOutdated(api.id) },
  )
  const kinds: Record<LuaSuggestionKind, CompletionItem['kind']> = {
    Method: 'method',
    Function: 'function',
    Constant: 'constant',
  }
  const suggestions = $derived(
    (known.value ?? []).map(({ name, kind, detail }): CompletionItem => ({ label: name, kind: kinds[kind], detail })),
  )
  const methods = $derived(suggestions.filter(({ kind }) => kind === 'method'))
  const globals = $derived(suggestions.filter(({ kind }) => kind !== 'method'))
  /** What the engine offers after `ai:`. Fields of tables come from the words of the script. */
  function complete({ separator, inString, inComment }: CompletionContext) {
    if (inString || inComment || separator === '.') return []
    return separator === ':' ? methods : globals
  }

  async function hover({ from, to, doc }: Word): Promise<HoverDoc | null> {
    const found = await api.call('lua/hover', { line: doc.line(from.line), start: from.column, end: to.column })
    if (!found) return null
    const filled = (text: string) => text || undefined
    return {
      signature: filled(found.signature),
      description: filled(found.description),
      params: found.params.map(({ name, format, description, optional }) => ({
        name,
        format: filled(format),
        description: filled(description),
        optional,
      })),
      returns: filled(found.returns),
      notes: found.notes,
      unverified: found.unverified,
    }
  }

  const isName = ({ isWord, kind }: Word) =>
    isWord && (kind === 'default' || kind === 'function' || kind === 'constant' || kind === 'builtin')
  const link = {
    test: isName,
    open(word: Word) {
      if (id !== undefined) run(api.startTask('lua/definition/go', { script: id, name: word.text }).done)
    },
  }

  /** What a word is searched for as. */
  function searched(word: Word): string | undefined {
    if (word.kind === 'string') return word.text.replace(/^["'[=]+|["'\]=]+$/g, '')
    return word.kind === 'number' || isName(word) ? word.text : undefined
  }
  function wordMenu(word: Word | null): MenuItem[] {
    const what = word && searched(word)
    if (!what) return []
    return [
      {
        label: t('LUA_Script_Search_All', what),
        tip: t('LUA_Script_Search_All_TT'),
        onselect: () => searchFor(api, what),
      },
      '-',
    ]
  }

  // ---- Menus ----

  const toggleEditing = () => setEditing(api.id, !editing)
  const toProblem = () => problem && editor?.goTo(problem.line, { column: problem.column, focus: true })

  const deletion = resource(
    () => (panel?.script ? api.call('lua/delete/plan', { script: panel.script.script }) : Promise.resolve(undefined)),
    { outdated: scriptOutdated(api.id) },
  )
  const ask = (what: Asked) => run(dialogs!.ask(what))
  function structure(): MenuItem[] {
    const binder = panel?.container
    if (!binder) return binderItems({ name: '', kind: 'Other' }, ask)
    if (!panel.script) return binderItems(binder, ask)
    return scriptItems(binder, { kind: panel.script.kind, refusal: deletion.value?.refusal }, ask)
  }
  const editItem = (): MenuItem => ({
    label: t('LUA_Edit_Toggle_Editing'),
    tip: t('LUA_Edit_Toggle_Editing_TT'),
    checked: editing,
    disabled: !script,
    onselect: toggleEditing,
  })
  defineMenus({ editor: 'lua', edit: () => [editItem(), '-', ...structure()] })
</script>

{#snippet problems()}
  {#if refused}
    <p class="problem" role="alert">{t('LUA_Script_Edit_Failed', refused.message)}</p>
  {:else if problem}
    <p class="problem" {@attach tooltip(t('LUA_Script_Problem_TT'))}>
      <button type="button" onclick={toProblem}>{problem.message}</button>
    </p>
  {/if}
{/snippet}

<div class="panel">
  <div class="head">
    <Menu
      icon="Cogs"
      label={t('EDITOR_CogMenu_TT')}
      items={() => [editItem(), '-', ...structure(), '-', ...scriptSettings(settings)]}
    />
    <IconButton
      icon={editing ? 'Book' : 'Pencil'}
      label={t(editing ? 'LUA_Script_Button_Read' : 'LUA_Script_Button_Edit')}
      tip={t('LUA_Edit_Toggle_Editing_TT')}
      disabled={!script}
      onclick={toggleEditing}
    />
    {#if script}
      <span>{script.title}</span>
      <span
        class="muted"
        {@attach tooltip(t(script.isBytecode ? 'LUA_Script_State_Bytecode_TT' : 'LUA_Script_State_Text_TT'))}
      >
        {t(script.isBytecode ? 'LUA_Script_State_Bytecode' : 'LUA_Script_State_Text')}
      </span>
      {#if status?.pending}
        <span class="changed" {@attach tooltip(t('LUA_Script_Not_Applied_TT'))}>{t('LUA_Script_Not_Applied')}</span>
      {:else if script.isUnsaved}
        <span class="changed">{t('LUA_Script_State_Unsaved')}</span>
      {/if}
      {#if script.isIncomplete}
        <span class="warning" {@attach tooltip({ text: t('LUA_Script_State_Incomplete_TT'), wide: true })}>
          <Icon name="ExclamationTriangle" />
          {t('LUA_Script_State_Incomplete')}
        </span>
      {/if}
      {#if reading.running && reading.info?.message}<span class="muted">{reading.info.message}</span>{/if}
    {/if}
  </div>
  {#if (answer.error && !panel) || text.error}
    <ErrorPanel error={answer.error ?? text.error} onretry={() => (answer.refresh(), text.refresh())} />
  {:else if panel?.container?.problem}
    <EmptyState title={t('LUA_Binder_Not_Read')} text={panel.container.problem} />
  {:else if panel?.script?.problem}
    <EmptyState title={t('LUA_Script_Not_Read')} text={panel.script.problem} />
  {:else if script}
    {@render problems()}
    <div class="script">
      <CodeEditor
        bind:this={editor}
        doc={{
          key: String(script.script),
          text: script.text,
          version: script.revision,
          target: { script: script.script, title: script.title },
        }}
        {language}
        label={t('LUA_Window_Script')}
        readonly={!editing}
        lineNumbers={settings.values.LuaEditor_Show_Line_Numbers ?? true}
        {markers}
        {complete}
        {hover}
        {link}
        menu={wordMenu}
        oncommit={commit}
        onstatus={(now) => (status = now)}
        ondiscard={discarded}
      />
    </div>
  {:else if panel?.container && (!panel.container.read || panel.script)}
    <Progress value={null} label={panel.script?.name ?? panel.container.name} />
  {:else if panel}
    <EmptyState title={t('LUA_Script_None_Selected')} />
  {/if}
</div>

<Dialogs bind:this={dialogs} {api} />

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.3rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .changed {
    color: var(--ImGui_ModifiedFilter_Text);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .problem {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
    color: var(--ImGui_Invalid_Text_Color);
  }

  .problem button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .problem button:hover {
    text-decoration: underline;
  }

  .script {
    display: flex;
    flex: 1;
    min-height: 0;
    border-top: 1px solid var(--kit-line);
  }
</style>
