<!--
  A file of the game as a script, with what is wrong with it above. What is typed is applied when the editor is left. The texts are
  `<texts>_Window_Code` and `<texts>_Code_...`.
-->
<script lang="ts">
  import { ApiError } from '$lib/api'
  import {
    CodeEditor,
    type CaretLine,
    type CodeEdit,
    type CodeMarker,
    type CommitResult,
    type CompletionContext,
    type CompletionItem,
    type EditStatus,
    type HoverDoc,
    type Language,
    type Refusal,
    type Word,
  } from '$lib/code-editor'
  import { HelpButton, Icon, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { AppliedScript, ScriptEdit, ScriptText } from './types'

  interface Target {
    file: number
    name: string
  }

  interface Props {
    /** What the keys of its texts begin with: `EMEVD`. */
    texts: string
    script: ScriptText
    /** Beside the name: how much is in the file. */
    count: string
    language: Language
    apply: (edit: ScriptEdit) => Promise<AppliedScript>
    complete: (context: CompletionContext) => readonly CompletionItem[]
    hover: (word: Word) => HoverDoc | null | Promise<HoverDoc | null>
    link: { test(word: Word): boolean; open(word: Word): void }
    oncaretline: (caret: CaretLine) => void
  }
  let { texts, script, count, language, apply, complete, hover, link, oncaretline }: Props = $props()

  let editor = $state<ReturnType<typeof CodeEditor<Target>>>()
  let status = $state.raw<EditStatus>()
  const said = (key: string, ...args: (string | number)[]) => t(`${texts}_Code_${key}`, ...args)

  const markers = $derived({
    version: script.version,
    items: script.warnings.map((warning): CodeMarker => ({ ...warning, severity: 'warning' })),
  })
  const refused = $derived(status?.pending ? status.refused : undefined)
  const warning = $derived(refused ? undefined : script.warnings[0])

  /** Shows a line, once the script of this file is there. Does nothing while the user is in the editor. */
  export function show(line: number, file: number) {
    editor?.goTo(line, { key: String(file), unlessFocused: true })
  }

  /** The caret goes to a line. */
  export function goTo(line: number) {
    editor?.goTo(line)
  }

  async function commit({ target, text, version, follows }: CodeEdit<Target>): Promise<CommitResult> {
    const done = await apply({ file: target.file, text, version, follows })
    if (done.problem) {
      const { line, column, message } = done.problem
      return { state: 'refused', message, at: { line, column } }
    }
    return { state: done.state === 'Applied' ? 'applied' : 'unchanged', version: done.version }
  }

  function discarded({ target }: CodeEdit<Target>, refused?: Refusal) {
    const { message, at } = refused ?? { message: t('CODE_Not_Applied') }
    const told = at ? said('Discarded', target.name, at.line + 1, message) : message
    report(new ApiError({ code: 'Invalid', message: told, details: null }))
  }
</script>

<div class="panel">
  <div class="head">
    <span>{script.name}</span>
    <span class="muted">{count}</span>
    <HelpButton title={t(`${texts}_Window_Code`)} texts={[said('Help_TT')]} />
    {#if status?.pending}
      <span class="pending" {@attach tooltip(said('Not_Applied_TT'))}>{said('Not_Applied')}</span>
    {/if}
  </div>
  {#if script.inexact !== null}
    {const why = $derived(said('Inexact_TT', script.inexact))}
    <p class="warning" role="status" {@attach tooltip({ text: why, wide: true })}>
      <Icon name="ExclamationTriangle" />
      {said('Inexact')}
    </p>
  {/if}
  {#if refused}
    {const { message, at } = $derived(refused)}
    <p class="problem" role="alert" {@attach tooltip({ text: said('Problem_TT'), wide: true })}>
      {#if at}
        <button type="button" onclick={() => editor?.goTo(at.line, { column: at.column, focus: true })}>
          {said('Problem', at.line + 1, at.column + 1, message)}
        </button>
      {:else}{message}{/if}
    </p>
  {:else if warning}
    <p class="warning">
      <button type="button" onclick={() => editor?.goTo(warning.line, { focus: true })}>
        {said('Warning', warning.line + 1, warning.message)}
      </button>
    </p>
  {/if}
  <div class="script">
    <CodeEditor
      bind:this={editor}
      doc={{
        key: String(script.file),
        text: script.text,
        version: script.version,
        target: { file: script.file, name: script.name },
      }}
      {language}
      label={t(`${texts}_Window_Code`)}
      readonly={script.inexact !== null}
      {markers}
      {complete}
      {hover}
      {link}
      oncommit={commit}
      onstatus={(now) => (status = now)}
      {oncaretline}
      ondiscard={discarded}
    />
  </div>
</div>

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
    padding: 0.2rem 0.5rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .pending {
    color: var(--ImGui_ModifiedFilter_Text);
  }

  p {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .problem {
    color: var(--ImGui_Invalid_Text_Color);
  }

  p button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  p button:hover {
    text-decoration: underline;
  }

  .script {
    display: flex;
    flex: 1;
    min-height: 0;
    border-top: 1px solid var(--kit-line);
  }
</style>
