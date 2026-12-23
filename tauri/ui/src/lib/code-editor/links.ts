/** Words that Ctrl+click follows. */
import { StateEffect, StateField } from '@codemirror/state'
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view'
import { charAt, sameHit, wordAt, type Hit } from './hits'
import type { CodeEditorProps } from './types'

type Link = CodeEditorProps<unknown>['link']

const setLink = StateEffect.define<Hit | null>()
const mark = Decoration.mark({ class: 'code-link' })

const linkMark = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    let next = tr.docChanged ? Decoration.none : value
    for (const { value: hit } of tr.effects.filter((effect) => effect.is(setLink))) {
      next = hit ? Decoration.set(mark.range(hit.from, hit.to)) : Decoration.none
    }
    return next
  },
  provide: (field) => EditorView.decorations.from(field),
})

/** Ctrl, but not AltGr, which arrives as Ctrl and Alt. */
export const withCtrl = (event: MouseEvent | KeyboardEvent) => (event.ctrlKey || event.metaKey) && !event.altKey

export class Links {
  /** The one under the mouse, while Ctrl is held. */
  hit: Hit | null = null
  private mouse?: { x: number; y: number }

  constructor(
    private readonly view: () => EditorView,
    private readonly link: () => Link,
  ) {}

  readonly extension = [
    linkMark,
    EditorView.domEventHandlers({
      mousemove: (event) => {
        // Only then, because the key can also be pressed while the mouse rests
        if (!this.mouse) this.watch(true)
        this.mouse = { x: event.clientX, y: event.clientY }
        this.show(withCtrl(event) && !event.buttons)
      },
      mouseleave: () => this.end(),
      mousedown: (event, view) => {
        if (event.button !== 0 || !withCtrl(event)) return false
        this.mouse = { x: event.clientX, y: event.clientY }
        this.show(true)
        const { hit } = this
        if (!hit) return false
        const caret = view.posAtCoords({ x: event.clientX, y: event.clientY }, false)
        view.focus()
        view.dispatch({ selection: { anchor: caret }, userEvent: 'select.link' })
        this.show(false)
        this.link()?.open(hit.word)
        return true
      },
    }),
  ]

  /** The mouse is gone, or the editor is. */
  end() {
    this.watch(false)
    this.mouse = undefined
    this.show(false)
  }

  private readonly key = (event: KeyboardEvent) => this.show(withCtrl(event))
  private readonly blur = () => this.show(false)

  private watch(on: boolean) {
    const change = on ? window.addEventListener : window.removeEventListener
    change('keydown', this.key as EventListener, true)
    change('keyup', this.key as EventListener, true)
    change('blur', this.blur)
  }

  private show(on: boolean) {
    const view = this.view()
    const link = this.link()
    const at = on && link && this.mouse ? charAt(view, this.mouse.x, this.mouse.y) : null
    const word = at === null ? null : wordAt(view.state, at)
    const hit = word && link!.test(word.word) ? word : null
    if (sameHit(hit, this.hit)) return
    this.hit = hit
    view.dispatch({ effects: setLink.of(hit) })
  }
}
