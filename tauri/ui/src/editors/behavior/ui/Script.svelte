<!--
  The action scripts that go with the behavior, one at a time (`HavokScriptView.cs`). A script is only read until editing is
  turned on. What is typed is applied when the editor is left.
-->
<script lang="ts">
  import { ApiError, callApp, resource, type Event } from '$lib/api'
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
  import {
    Combo,
    EmptyState,
    ErrorPanel,
    finishEdits,
    IconButton,
    Menu,
    Progress,
    Select,
    t,
    tooltip,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, report, settingsOf } from '$lib/shell'
  import type { ScriptSuggestionKind } from '../../../bindings/ed-havok/scripts'
  import { item } from '../../hkx/ui/menus'
  import CheckResult from './CheckResult.svelte'
  import Find from './Find.svelte'
  import { run, useBehavior, useScripts } from './shared.svelte'

  const behavior = useBehavior()
  const { api, of, options } = behavior
  const scripts = useScripts(behavior)
  const settings = settingsOf(['BehaviorEditor_Script_Annotate'])

  interface Target {
    script: number
    name: string
  }

  let editor = $state<ReturnType<typeof CodeEditor<Target>>>()
  let status = $state.raw<EditStatus>()
  const all = $derived(scripts.value?.scripts ?? [])
  const chosen = $derived(all[scripts.value?.shown ?? 0])
  const id = $derived(chosen?.script ?? undefined)
  const ofScript = $derived(id === undefined ? undefined : { ...of, script: id })
  /** What a script says of itself or of the names in the others and the behavior changes with every document. */
  const outdated = (event: Event) => event.kind === 'doc-changed' && event.project === api.id
  const answer = resource(() => (ofScript ? api.call('behavior/script', ofScript) : Promise.resolve(null)), {
    outdated: (event) => outdated(event) || (event.kind === 'files-changed' && event.project === api.id),
  })
  const script = $derived(answer.value?.script === id ? (answer.value ?? undefined) : undefined)
  const checked = $derived(
    script && options.checked?.script === script.script && options.checked.revision === script.revision
      ? options.checked
      : undefined,
  )
  const editing = $derived(options.isEditing)
  const canBack = $derived(scripts.value?.canGoBack ?? false)

  // ---- The text ----

  const lines = $derived(script?.text.split('\n') ?? [])
  const markers = $derived(
    script &&
      checked && {
        version: checked.revision,
        items: checked.problems.flatMap(({ severity, line, message }): CodeMarker[] => {
          const text = line === null ? undefined : lines[line - 1]
          if (line === null || text === undefined) return []
          const column = text.length - text.trimStart().length
          const endColumn = Math.max(column + 1, text.trimEnd().length)
          const kind = severity === 'Error' ? 'error' : 'warning'
          return [{ line: line - 1, column, endColumn, message, severity: kind }]
        }),
      },
  )
  async function commit({ target, text, version, follows }: CodeEdit<Target>): Promise<CommitResult> {
    const args = { ...of, script: target.script, text, revision: version, follows }
    const { isChanged, revision } = await api.call('behavior/script/apply', args)
    return { state: isChanged ? 'applied' : 'unchanged', version: revision }
  }
  function discarded({ target }: CodeEdit<Target>, refused?: Refusal) {
    const message = t('LUA_Script_Discarded', target.name, refused?.message ?? t('CODE_Not_Applied'))
    report(new ApiError({ code: 'Invalid', message, details: null }))
  }

  // ---- Lines ----

  const jump = $derived(scripts.value?.jump ?? undefined)
  const jumpNumber = $derived(jump?.number)
  $effect(() => {
    if (jumpNumber === undefined || !jump || !editor || !script || options.followed === jumpNumber) return
    options.followed = jumpNumber
    editor.goTo(jump.line, { key: String(script.script) })
  })
  /** Remembers where the caret is, for Back. */
  const show = (path: string, line: number | null) =>
    run(api.call('behavior/script/show', { ...of, path, line, from: editor?.caret().line ?? null }))
  const showLine = (line: number) => chosen && show(chosen.path, line)
  const back = () => run(api.call('behavior/script/back', of))

  // ---- What the buttons do ----

  const toggle = () => (options.isEditing = !editing)
  const revert = () => {
    finishEdits()
    if (ofScript) run(api.call('behavior/script/revert', ofScript))
  }
  const nameOfficial = () => {
    finishEdits()
    if (ofScript) run(api.call('behavior/script/name-official', ofScript))
  }
  async function reload() {
    finishEdits()
    const error = await options.scripts.run((more) =>
      api.startTask('behavior/scripts/load', { ...of, again: true }, more),
    )
    if (error) report(error)
  }
  async function annotate() {
    finishEdits()
    const values = { BehaviorEditor_Script_Annotate: !settings.values.BehaviorEditor_Script_Annotate }
    // The scripts are read with it
    await callApp('settings/set', { values })
    await reload()
  }
  async function check() {
    finishEdits()
    if (!ofScript) return
    options.checked = null
    const asked = ofScript
    const error = await options.checking.run((more) => {
      const task = api.startTask('behavior/script/check', asked, more)
      void task.done.then(
        (result) => (options.checked = result),
        () => undefined,
      )
      return task
    })
    if (error) report(error)
  }

  const isChecking = $derived(options.checking.running)
  const editItems = (): MenuItem[] => [
    {
      label: t('HAVOK_Script_Edit'),
      tip: t('HAVOK_Script_Edit_TT'),
      checked: editing,
      disabled: !script,
      onselect: toggle,
    },
    item('HAVOK_Script_Revert', revert, { tip: t('HAVOK_Script_Revert_TT'), disabled: !chosen?.isUnsaved }),
    item('HAVOK_Script_Name_Official', nameOfficial, {
      tip: t('HAVOK_Script_Name_Official_TT', script?.officialNames ?? 0),
      disabled: !script?.officialNames,
    }),
  ]
  const cog = (): MenuItem[] => [
    item('HAVOK_Cog_Back', back, { tip: t('HAVOK_Script_Back_TT'), disabled: !canBack }),
    '-',
    ...editItems(),
    '-',
    item(isChecking ? 'HAVOK_Script_Checking' : 'HAVOK_Script_Check', check, {
      tip: t('HAVOK_Script_Check_TT'),
      disabled: isChecking || !script,
    }),
    item('HAVOK_Script_Reload', reload, { tip: t('HAVOK_Script_Reload_TT') }),
    {
      label: t('HAVOK_Script_Annotate'),
      tip: t('HAVOK_Script_Annotate_TT'),
      checked: settings.values.BehaviorEditor_Script_Annotate ?? false,
      onselect: () => void run(annotate()),
    },
  ]
  defineMenus({ editor: 'behavior', edit: editItems })

  const source = $derived.by(() => {
    if (!script) return ''
    const from = t(script.fromProject ? 'HAVOK_Script_From_Project' : 'HAVOK_Script_From_Game')
    if (script.isText) return from
    return `${from} · ${t(script.isAnnotated ? 'HAVOK_Script_Decompiled_Annotated' : 'HAVOK_Script_Decompiled')}`
  })

  // ---- Names ----

  const known = resource(() => (ofScript ? api.call('behavior/script/suggest', ofScript) : Promise.resolve([])), {
    outdated,
  })
  const kinds: Record<ScriptSuggestionKind, CompletionItem['kind']> = {
    Env: 'constant',
    Act: 'constant',
    Function: 'function',
    Engine: 'function',
    Event: 'constant',
    Variable: 'constant',
  }
  const suggestions = $derived(
    (known.value ?? []).map(({ name, kind, detail, insert }) => ({
      isInString: kind === 'Event' || kind === 'Variable',
      suggestion: { label: name, kind: kinds[kind], detail, ...(insert === null ? {} : { insert }) },
    })),
  )
  const complete = ({ separator, inString, inComment }: CompletionContext) =>
    inComment || (separator && !inString)
      ? []
      : suggestions.filter(({ isInString }) => isInString === inString).map(({ suggestion }) => suggestion)

  async function hover({ from, doc, text, kind }: Word): Promise<HoverDoc | null> {
    const before = doc.line(from.line).slice(0, from.column)
    const found = await api.call('behavior/script/hover', { ...of, before, word: text, isString: kind === 'string' })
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
</script>

{#if scripts.error && !scripts.value}
  <ErrorPanel error={scripts.error} onretry={scripts.refresh} />
{:else if scripts.value && !chosen}
  <EmptyState title={t('HAVOK_Script_None')} />
{:else if chosen}
  <div class="panel">
    <div class="head">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={cog} />
      <IconButton
        icon="ArrowLeft"
        label={t('HAVOK_Cog_Back')}
        tip={t('HAVOK_Script_Back_TT')}
        disabled={!canBack}
        onclick={back}
      />
      <div class="pick">
        <Select
          value={chosen.path}
          options={all.map(({ path, name, isUnsaved }) => ({ value: path, label: isUnsaved ? `${name} *` : name }))}
          label={t('HAVOK_Window_Script')}
          tip={t('HAVOK_Script_Pick_TT')}
          onselect={(path) => show(path, null)}
        />
      </div>
      <IconButton
        icon={editing ? 'Eye' : 'Pencil'}
        label={t(editing ? 'HAVOK_Script_Read' : 'HAVOK_Script_Edit')}
        tip={t('HAVOK_Script_Edit_TT')}
        disabled={!script}
        onclick={toggle}
      />
      <IconButton
        icon="Undo"
        label={t('HAVOK_Script_Revert')}
        tip={t('HAVOK_Script_Revert_TT')}
        disabled={!chosen.isUnsaved}
        onclick={revert}
      />
      <IconButton
        icon="CheckCircle"
        label={t(isChecking ? 'HAVOK_Script_Checking' : 'HAVOK_Script_Check')}
        tip={t('HAVOK_Script_Check_TT')}
        disabled={isChecking || !script}
        onclick={check}
      />
      <IconButton icon="Refresh" label={t('HAVOK_Script_Reload')} tip={t('HAVOK_Script_Reload_TT')} onclick={reload} />
      {#if script}
        <span class="muted" {@attach tooltip(t('HAVOK_Script_Source_TT'))}>{source}</span>
        {#if status?.pending}
          <span class="changed" {@attach tooltip(t('LUA_Script_Not_Applied_TT'))}>{t('LUA_Script_Not_Applied')}</span>
        {:else if chosen.isUnsaved}
          <span class="changed" {@attach tooltip(t('HAVOK_Script_Unsaved_TT'))}>{t('HAVOK_Script_Unsaved')}</span>
        {/if}
      {/if}
    </div>
    {#if chosen.error}
      <EmptyState title={t('HAVOK_Script_Failed', chosen.name, chosen.error)} />
    {:else if answer.error}
      <ErrorPanel error={answer.error} onretry={answer.refresh} />
    {:else if options.scripts.error && id === undefined}
      <ErrorPanel error={options.scripts.error} onretry={reload} />
    {:else if script}
      <div class="head">
        <div class="pick">
          <Combo
            value=""
            options={script.functions.map(({ name }, at) => ({ value: String(at), label: name }))}
            target={script.functions}
            placeholder={t('HAVOK_Script_Functions', script.functions.length)}
            label={t('HAVOK_EventView_Script_Column_Function')}
            tip={t('HAVOK_Script_Functions_TT')}
            onselect={(at, functions) => showLine(functions[Number(at)]!.line)}
          />
        </div>
        <Find {lines} onfound={(line) => editor?.goTo(line)} />
      </div>
      {#if status?.pending && status.refused}
        <p class="problem" role="alert">{t('LUA_Script_Edit_Failed', status.refused.message)}</p>
      {/if}
      {#if isChecking}
        <p class="muted checking">{t('HAVOK_Script_Checking_Name', chosen.name)}</p>
      {:else if checked}
        <CheckResult result={checked} last={lines.length} onshow={showLine} onclose={() => (options.checked = null)} />
      {/if}
      <div class="script">
        <CodeEditor
          bind:this={editor}
          doc={{
            key: String(script.script),
            text: script.text,
            version: script.revision,
            target: { script: script.script, name: script.name },
          }}
          {language}
          label={t('HAVOK_Window_Script')}
          readonly={!editing}
          {markers}
          {complete}
          {hover}
          oncommit={commit}
          onstatus={(now) => (status = now)}
          ondiscard={discarded}
        />
      </div>
    {:else}
      <Progress value={null} label={t('HAVOK_Script_Loading', chosen.name)} />
    {/if}
  </div>
{/if}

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
    gap: 0.3rem 0.5rem;
    padding: 0.3rem;
  }

  .head + .head {
    padding-top: 0;
  }

  .pick {
    flex: 0 1 16rem;
    min-width: 8rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .changed {
    color: var(--ImGui_ModifiedFilter_Text);
  }

  .problem,
  .checking {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
  }

  .problem {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .script {
    display: flex;
    flex: 1;
    min-height: 0;
    border-top: 1px solid var(--kit-line);
  }
</style>
