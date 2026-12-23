/** An editor on a page, driven by real keys and a real pointer. */
import { EditorView } from '@codemirror/view'
import { vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type CodeEditor from '../CodeEditor.svelte'
import type { CodeEditorProps, CodeTextBoxProps, CommitResult } from '../types'
import BoxHost from './BoxHost.svelte'
import Host from './Host.svelte'
import { marked } from './states'

// The names stand for themselves, but where a number is put in
setTexts({
  CODE_Find_Status_Current: '{0} of {1}',
  CODE_Find_Status_Found: '{0} found',
  CODE_Find_Status_Replaced: '{0} replaced',
  CODE_Hover_Returns: 'Returns: {0}',
  CODE_Hover_Failed: 'No description of {0}',
})
mockBackend({ 'settings/get': () => ({}) as never })

export type Target = { id: number }
type Handle = ReturnType<typeof CodeEditor<Target>>
type Props = Partial<CodeEditorProps<Target>> & {
  mounted?: boolean
  hidden?: boolean
  height?: string
  onkey?: (key: string) => void
}

/** Text, key and version of a document. */
export const doc = (text: string, version = 1, key = 'a') => ({
  key,
  text,
  version,
  target: { id: key.charCodeAt(0) },
})

/** An answer the test gives when it wants to. */
export function later<T>() {
  let give!: (value: T) => void
  let fail!: (error: unknown) => void
  const promise = new Promise<T>((resolve, reject) => ((give = resolve), (fail = reject)))
  return { promise, give, fail }
}

const viewIn = (container: Element) => EditorView.findFromDOM(container.querySelector<HTMLElement>('.cm-editor')!)!

export const keys = (what: string) => userEvent.keyboard(what)

/** Mouse and keys for what is on the page, found by its `EditorView`. */
function pointer(container: Element) {
  const view = () => viewIn(container)
  const at = (offset: number) => {
    const box = view().coordsForChar(offset) ?? view().coordsAtPos(offset)!
    const { left, top } = view().contentDOM.getBoundingClientRect()
    // Left of the middle, so that a click goes before the character
    return { x: box.left - left + 2, y: (box.top + box.bottom) / 2 - top }
  }
  type Click = Parameters<typeof userEvent.click>[1]
  return {
    /** As in `stateOf`: with the carets in it. */
    shown: () => marked(view().state),
    click: (offset: number, options: Click = {}) =>
      userEvent.click(view().contentDOM, { position: at(offset), ...options }),
    hover: (offset: number) => userEvent.hover(view().contentDOM, { position: at(offset) }),
    view,
  }
}

export async function open(props: Props = {}) {
  await page.viewport(900, 700)
  const oncommit = vi.fn(props.oncommit ?? ((): Promise<CommitResult> => new Promise(() => {})))
  const all = { doc: doc('one\ntwo'), language: null, label: 'Script', ...props, oncommit }
  const screen = await render(Host<Target>, all)
  const text = screen.getByRole('textbox', { name: 'Script' })
  return {
    ...pointer(screen.container),
    screen,
    text,
    oncommit,
    handle: () => (screen.component as unknown as { handle: () => Handle }).handle(),
    set: (changed: Props) => screen.rerender(changed),
    other: () => screen.getByRole('button', { name: 'Other' }).click(),
  }
}

export async function openBox(props: Partial<CodeTextBoxProps<Target>> & { mounted?: boolean } = {}) {
  await page.viewport(900, 700)
  const oncommit = vi.fn(props.oncommit ?? (() => {}))
  const oninput = vi.fn(props.oninput ?? (() => {}))
  const onkey = vi.fn()
  const all = { value: 'one', target: { id: 1 }, label: 'Box', ...props, oncommit, oninput, onkey }
  const screen = await render(BoxHost<Target>, { props: all })
  return {
    ...pointer(screen.container),
    screen,
    text: screen.getByRole('textbox', { name: 'Box' }),
    oncommit,
    oninput,
    onkey,
    set: (changed: Partial<CodeTextBoxProps<Target>> & { mounted?: boolean }) => screen.rerender(changed),
    press: (name: string) => screen.getByRole('button', { name }).click(),
  }
}
