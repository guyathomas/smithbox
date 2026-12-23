<script lang="ts">
  import { ApiError } from '$lib/api'
  import { Button, Checkbox, Dialog, Select, setLook, setTheme, TextArea, TextField, type MenuItem } from '$lib/kit'
  import { themes } from '$lib/kit/gallery/assets'
  import Section from '$lib/kit/gallery/Section.svelte'
  import { CodeEditor, CodeTextBox, html, lua } from '..'
  import { emevd } from '../tests/languages'
  import type { CodeDoc, CodeEdit, CommitResult, EditStatus, TextView, Word } from '../types'
  import { check, describe, event, eventMarkers, items, letter, other, page, script } from './samples'

  interface Props {
    set: (changed: {
      Interface_CodeEditor_TabSize?: number
      Interface_CodeEditor_InsertSpaces?: boolean
      Interface_CodeEditor_ShowWhitespace?: boolean
    }) => void
  }

  let { set }: Props = $props()

  let theme = $state('')
  let scale = $state('1')
  let signs = $state(false)
  let spaces = $state(false)
  let log = $state('')

  /** The scripts as Rust would have them. */
  let docs = $state.raw<Record<string, CodeDoc<string>>>({
    guard: { key: 'guard', text: script, version: 1, target: 'guard' },
    hound: { key: 'hound', text: other, version: 1, target: 'hound' },
  })
  let selected = $state('guard')
  let readonly = $state(false)
  let status = $state.raw<EditStatus>()
  let editor = $state<ReturnType<typeof CodeEditor<string>>>()

  /** The versions that the editor's own edits made last. */
  const own: Record<string, number> = {}

  const change = (key: string, text: string) => {
    const doc = { ...docs[key]!, text, version: docs[key]!.version + 1 }
    docs = { ...docs, [key]: doc }
    return doc.version
  }

  async function commit({ text, target, version, follows }: CodeEdit<string>): Promise<CommitResult> {
    const lines = text.split('\n')
    const view: TextView = { lineCount: lines.length, line: (at) => lines[at]!, toString: () => text }
    await new Promise((resolve) => setTimeout(resolve, 200))
    const now = docs[target]!.version
    if (version !== now && !(follows && own[target] === now)) {
      return { state: 'refused', message: 'Somebody else has changed the script.' }
    }
    const refused = check(view)
    log = refused ? `Refused: ${target}` : `Applied: ${target}`
    return refused ?? { state: 'applied', version: (own[target] = change(target, text)) }
  }

  const isFunction = ({ text }: Word) => script.includes(`function ${text}(`)
  const menu = (word: Word | null): MenuItem[] => [
    { label: 'Reload the script', icon: 'Refresh', onselect: () => (log = 'Reload') },
    { label: `Search all scripts for "${word?.text}"`, disabled: !word?.isWord, onselect: () => (log = word!.text) },
  ]

  let note = $state('Meet me at the <b>gate</b>.\nBring the key.')
  let arabic = $state(letter)
  let wide = $state(false)
  let dialog = $state(false)
  let draft = $state('')

  const shorten = async (text: string) => {
    if (text.length > 60) {
      throw new ApiError({ code: 'Invalid', message: `${text.length} letters, but 60 is the most.`, details: null })
    }
    note = text
  }

  const large = Array.from(
    { length: 60_000 },
    (_, at) => `${at}\t{ "id": ${at * 10}, "name": "Entry ${at}", "on": true },`,
  ).join('\n')
  let showLarge = $state(false)
</script>

<main>
  <header>
    <span class="setting">
      Theme
      <Select
        label="Theme"
        value={theme}
        options={['', ...Object.keys(themes)].map((value) => ({ value, label: value || 'Default' }))}
        onselect={(value) => {
          theme = value
          setTheme(themes[value] ?? {})
        }}
      />
    </span>
    <span class="setting">
      Scale
      <Select
        label="Scale"
        value={scale}
        options={['0.8', '1', '1.25', '1.5', '2'].map((value) => ({ value, label: value }))}
        onselect={(value) => {
          scale = value
          setLook({ Interface_UI_Scale: Number(value) })
        }}
      />
    </span>
    <Checkbox checked={readonly} onchange={(value) => (readonly = value)}>Read-only</Checkbox>
    <Checkbox
      checked={signs}
      onchange={(value) => {
        signs = value
        set({ Interface_CodeEditor_ShowWhitespace: value })
      }}
    >
      Spaces and tabs
    </Checkbox>
    <Checkbox
      checked={spaces}
      onchange={(value) => {
        spaces = value
        set({ Interface_CodeEditor_InsertSpaces: value })
      }}
    >
      Tab types spaces
    </Checkbox>
    <output>{log}</output>
  </header>

  <div class="grid">
    <Section title="CodeEditor: what the host adds to a script">
      <div class="line">
        <Select
          label="Script"
          value={selected}
          options={Object.keys(docs).map((value) => ({ value, label: value }))}
          onselect={(value) => (selected = value)}
        />
        <Button onclick={() => change(selected, `-- Changed by somebody else\n${docs[selected]!.text}`)}>
          Change it from outside
        </Button>
        <Button onclick={() => editor?.goTo(17, { focus: true })}>Go to line 18</Button>
      </div>
      <div class="script">
        <CodeEditor
          bind:this={editor}
          doc={docs[selected]!}
          language={lua}
          label="AI script"
          {readonly}
          complete={async ({ separator, inComment, inString }) =>
            inComment || inString || separator === '.' ? [] : items}
          hover={({ text }) => describe(text)}
          link={{ test: isFunction, open: ({ text }) => (log = `Follow ${text}`) }}
          {menu}
          oncommit={commit}
          onstatus={(value) => (status = value)}
          ondiscard={({ target }) => (log = `Lost: ${target}`)}
        />
      </div>
      <div class="status">
        {status?.refused?.message ??
          (status?.sending ? 'Applying...' : status?.pending ? 'Not applied yet' : 'Applied')}
      </div>
    </Section>

    <Section title="CodeEditor: markers">
      <div class="script">
        <CodeEditor
          doc={{ key: 'event', text: event, version: 1, target: '' }}
          language={emevd}
          label="Event script"
          markers={{ version: 1, items: eventMarkers }}
          {readonly}
        />
      </div>
    </Section>

    <Section title="CodeEditor: HTML, without line numbers">
      <div class="low">
        <CodeEditor
          doc={{ key: 'page', text: page, version: 1, target: '' }}
          language={html}
          label="Page"
          lineNumbers={false}
          {readonly}
        />
      </div>
    </Section>

    <Section title="CodeTextBox">
      <div class="form">
        <span>TextField</span>
        <TextField value="Beside it" label="Beside it" />
        <span>CodeTextBox</span>
        <CodeTextBox value={note} language={html} label="Note" wrap rows={{ min: 3 }} oncommit={shorten} {readonly} />
        <span>TextArea</span>
        <TextArea value={note} label="The same note" rows={3} oncommit={(text) => (note = text)} />
        <span>Arabic</span>
        <CodeTextBox
          value={arabic}
          language={html}
          label="Letter"
          wrap
          rows={{ min: 2, max: '10rem' }}
          oncommit={(text) => (arabic = text)}
        />
        <span>With line numbers</span>
        <CodeTextBox value="1 0 0 1&#10;0 1 0 0" label="Matrix" lineNumbers rows={{ min: 2 }} />
      </div>
      <div class="line">
        <Button onclick={() => ((draft = note), (dialog = true))}>In a dialog...</Button>
      </div>
    </Section>

    <Section title="CodeTextBox that fills its place">
      <Checkbox checked={wide} onchange={(value) => (wide = value)}>Wrap</Checkbox>
      <div class="low">
        <CodeTextBox value={`${script}\n-- ${'A long line. '.repeat(20)}`} label="Everything" wrap={wide} readonly />
      </div>
    </Section>

    <Section title="CodeEditor: 60,000 lines">
      <div class="line"><Button onclick={() => (showLarge = !showLarge)}>Show</Button></div>
      {#if showLarge}
        <div class="low">
          <CodeEditor
            doc={{ key: 'large', text: large, version: 1, target: '' }}
            language={null}
            label="Large text"
            readonly
          />
        </div>
      {/if}
    </Section>
  </div>
</main>

<Dialog bind:open={dialog} title="Edit the note" onapply={() => (note = draft)} oncancel={() => (log = 'Cancelled')}>
  <CodeTextBox
    value={draft}
    language={html}
    label="New note"
    wrap
    rows={{ min: 6 }}
    oninput={(text) => (draft = text)}
  />
</Dialog>

<style>
  main {
    padding: 0.8rem;
  }

  header,
  .setting,
  .line {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  header {
    flex-wrap: wrap;
    gap: 1.2rem;
    margin-bottom: 0.8rem;
  }

  .setting {
    width: 14rem;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(34rem, 1fr));
    align-items: start;
    gap: 0.8rem;
  }

  .script {
    height: 24rem;
  }

  .low {
    height: 12rem;
  }

  .status {
    color: var(--kit-muted);
  }

  .form {
    display: grid;
    grid-template-columns: 8rem minmax(0, 1fr);
    align-items: center;
    gap: 0.35rem 0.6rem;
  }
</style>
