/** What both components are made of: the text with its keys and marks, and the state of what opens over it. */
import {
  cursorLineBoundaryBackward,
  cursorLineBoundaryForward,
  selectLineBoundaryBackward,
  selectLineBoundaryForward,
  selectLineDown,
  selectLineUp,
  selectPageDown,
  selectPageUp,
} from '@codemirror/commands'
import {
  Compartment,
  EditorSelection,
  EditorState,
  Prec,
  Transaction,
  type Extension,
  type Text,
} from '@codemirror/state'
import {
  drawSelection,
  EditorView,
  highlightWhitespace,
  keymap,
  lineNumbers,
  scrollPastEnd,
  type Command,
  type KeyBinding,
  type ViewUpdate,
} from '@codemirror/view'
import { type Anchor, type MenuItem } from '$lib/kit'
import { leaveField } from '$lib/kit/focus'
import { bracketBoxes, goToBracket } from './brackets'
import { clipboard } from './clipboard'
import { Completion } from './completion.svelte'
import {
  deleteAfter,
  deleteBefore,
  deleteLines,
  deleteWordAfter,
  deleteWordBefore,
  duplicateLines,
  newLine,
  outdent,
  spacesForTab,
  tab,
  toggleComment,
} from './edits'
import { Finder, matchMarks } from './finder.svelte'
import { folding, foldHere, unfoldHere } from './folds'
import { charAt, wordAt } from './hits'
import { Hover } from './hover.svelte'
import { Links, withCtrl } from './links'
import { lineDirections } from './directions'
import { caretNumbers, currentRow, lineNumber, theme } from './look'
import { markers } from './markers'
import { menuItems } from './menu'
import { pressForLines } from './mouse'
import {
  charLeft,
  charRight,
  lineDown,
  lineUp,
  outsideOfFolds,
  pageDown,
  pageUp,
  scrollLines,
  selectAll,
  toEnd,
  wordLeftward,
  wordRightward,
} from './moves'
import { FROM_OUTSIDE, replaceText } from './replace'
import { settings } from './settings.svelte'
import { clamp } from './text'
import { highlighting, languageOf } from './tokens'
import type { CodeEditorProps, Language, Word } from './types'
import { redo, sealStep, undo, undoSteps } from './undo'

/** What can change while the text is shown. */
export interface Given {
  label: string
  language: Language | null
  readonly: boolean
  lineNumbers: boolean
  wrap: boolean
  /** The id of the text that says what is wrong with this one. */
  problem?: string
}

export interface CoreOptions {
  text: string
  given: () => Given
  /** Only for scripts: completion, hover, links, markers and folds, and Tab types one. */
  script?: () => Pick<CodeEditorProps<unknown>, 'complete' | 'hover' | 'link' | 'menu'>
  /** The text or the carets have changed. */
  onupdate: (update: ViewUpdate) => void
  /** The keyboard has come, or gone: elsewhere, or because the editor can't be seen any more. */
  onfocus: (focused: boolean) => void
  /** Escape, once nothing over the text is open. True: that was all. */
  onescape?: () => boolean
}

export class Core {
  readonly view: EditorView
  readonly finder = new Finder(() => this.view)
  readonly completion?: Completion
  readonly hover?: Hover
  menu = $state.raw<{ anchor: Anchor; items: MenuItem[] }>()
  /** The keyboard is in the text or in something that belongs to it. */
  focused = $state(false)
  private readonly links?: Links
  private readonly given = new Compartment()
  private readonly numbers = new Compartment()
  private root?: HTMLElement
  /** Kept here, because it is lost when a panel is taken out of the page while it is hidden. */
  private scrolled = { top: 0, left: 0 }
  /** Waits for the editor to be seen. */
  private whenShown?: () => void
  private readonly sizes = new ResizeObserver(() => this.resized())
  private wasVisible = false

  constructor(private readonly options: CoreOptions) {
    const { script, given } = options
    if (script) {
      this.completion = new Completion(
        () => this.view,
        () => script().complete,
      )
      this.links = new Links(
        () => this.view,
        () => script().link,
      )
      this.hover = new Hover(
        () => this.view,
        () => script().hover,
        () => !!this.menu || !!this.completion?.shown || !!this.links?.hit,
      )
    }
    this.view = new EditorView({
      state: EditorState.create({
        doc: options.text,
        extensions: [
          this.pointer(),
          this.keys(),
          EditorState.allowMultipleSelections.of(true),
          undoSteps,
          clipboard,
          highlighting,
          bracketBoxes,
          matchMarks,
          drawSelection({ cursorBlinkRate: 1000 }),
          currentRow(!!script),
          theme,
          this.numbers.of([]),
          script
            ? [this.links!.extension, markers, folding(pressLine), outsideOfFolds, scrollPastEnd()]
            : lineDirections,
          this.given.of([]),
          EditorView.updateListener.of((update) => this.updated(update)),
        ],
      }),
    })
    this.configure(given())
  }

  configure({ label, language, readonly, lineNumbers: numbered, wrap, problem }: Given) {
    const { Interface_CodeEditor_TabSize: tabSize, Interface_CodeEditor_InsertSpaces: spaces } = settings
    const given: Extension = [
      EditorView.contentAttributes.of({
        'aria-label': label,
        ...(problem && { 'aria-invalid': 'true', 'aria-describedby': problem }),
      }),
      languageOf.of(language),
      EditorState.readOnly.of(readonly),
      EditorState.tabSize.of(clamp(Math.trunc(tabSize) || 4, 1, 16)),
      spacesForTab.of(spaces),
      wrap ? EditorView.lineWrapping : [],
      settings.Interface_CodeEditor_ShowWhitespace ? highlightWhitespace() : [],
    ]
    const numbers = numbered
      ? [
          lineNumbers({
            formatNumber: lineNumber,
            domEventHandlers: { mousedown: (view, _, event) => pressLine(view, event as MouseEvent) },
          }),
          caretNumbers,
        ]
      : []
    this.view.dispatch({ effects: [this.given.reconfigure(given), this.numbers.reconfigure(numbers)] })
    if (readonly) {
      this.completion?.close()
      this.finder.replacing = false
    }
  }

  /** Under the find bar. `root` is around everything that belongs to the editor. */
  attach(root: HTMLElement, place: HTMLElement): () => void {
    this.root = root
    place.append(this.view.dom)
    const { scrollDOM } = this.view
    const scroll = () => {
      if (!this.visible) return
      this.scrolled = { top: scrollDOM.scrollTop, left: scrollDOM.scrollLeft }
      this.hover?.close()
    }
    scrollDOM.addEventListener('scroll', scroll)
    this.sizes.observe(root)
    this.resized()
    return () => {
      this.sizes.disconnect()
      scrollDOM.removeEventListener('scroll', scroll)
    }
  }

  destroy() {
    this.links?.end()
    this.completion?.close()
    this.hover?.close()
    this.finder.end()
    this.view.destroy()
  }

  get visible() {
    return !!this.root?.getClientRects().length && this.view.scrollDOM.clientHeight > 0
  }

  /** Now, or as soon as there is something to be seen. Only the last one counts. */
  once(what: () => void) {
    this.whenShown = undefined
    if (this.visible) return what()
    this.whenShown = what
    // Tells again how large it is, also when it is shown before anybody has noticed that it was hidden
    if (this.root) {
      this.sizes.unobserve(this.root)
      this.sizes.observe(this.root)
    }
  }

  private resized() {
    const { visible, wasVisible, whenShown } = this
    this.wasVisible = visible
    if (visible && !wasVisible) {
      const { scrollDOM } = this.view
      scrollDOM.scrollTop = this.scrolled.top
      scrollDOM.scrollLeft = this.scrolled.left
      this.view.requestMeasure()
    }
    if (visible) {
      this.whenShown = undefined
      whenShown?.()
    }
    // Hidden with the keyboard in it, as a dock does with the panel of another tab
    else if (wasVisible) this.left()
  }

  /** Shows another text. `rewritten`: it is the same document, so that what the user sees shall stay as it is. */
  replace(text: Text, rewritten: boolean) {
    const { scrollTop: top, scrollLeft: left } = this.view.scrollDOM
    this.closeMenu()
    this.closeTips()
    if (!rewritten) {
      this.whenShown = undefined
      this.scrolled = { top: 0, left: 0 }
    } else if (this.visible) this.scrolled = { top, left }
    replaceText(this.view, text, rewritten, this.scrolled)
  }

  // --- The keyboard ---

  /** For the element around everything. */
  readonly onfocusin = (event: FocusEvent) => {
    const target = event.target as HTMLElement
    const came = event.relatedTarget as Node | null
    if (target === this.root || target === this.view.scrollDOM) {
      // A press on what can't take the keyboard itself, such as a scroll bar
      if (this.focused || this.root?.contains(came)) this.view.focus()
      return
    }
    // In the find bar. The list belongs to typing in the text
    if (!this.view.contentDOM.contains(target)) this.closeTips()
    if (this.focused) return
    this.focused = true
    this.options.onfocus(true)
  }

  readonly onfocusout = (event: FocusEvent) => {
    if (this.root?.contains(event.relatedTarget as Node | null)) return
    // The program's window has lost it. It comes back to the same place
    if (!document.hasFocus() || document.activeElement === event.target) return
    this.left()
  }

  private left() {
    if (!this.focused) return
    this.focused = false
    this.menu = undefined
    this.closeTips()
    sealStep(this.view)
    this.options.onfocus(false)
  }

  /** What opens over the text by itself. */
  private closeTips() {
    this.completion?.close()
    this.hover?.close()
  }

  /** Gives the keyboard back to what is around the editor. */
  leave() {
    leaveField(this.view.contentDOM)
  }

  private escape(event: KeyboardEvent) {
    const { view } = this
    const { selection } = view.state
    const { main } = selection
    const done = () => {
      event.preventDefault()
      // Not also the dialog around the editor
      event.stopPropagation()
    }
    if (event.repeat) return done()
    if (this.finder.open) {
      done()
      this.finder.close()
    } else if (this.options.onescape) {
      if (this.options.onescape()) done()
      this.leave()
    } else if (selection.ranges.length > 1) {
      done()
      view.dispatch({ selection: EditorSelection.create([main]), userEvent: 'select' })
    } else if (!main.empty) {
      done()
      view.dispatch({ selection: { anchor: main.head }, userEvent: 'select' })
    } else {
      done()
      this.leave()
    }
  }

  private keys(): Extension {
    const onkeydown = (event: KeyboardEvent) => {
      if (this.completion?.key(event)) {
        event.stopPropagation()
        return true
      }
      if (event.key !== 'Escape' || withCtrl(event)) return false
      this.escape(event)
      return event.defaultPrevented
    }
    const find = (replace: boolean): Command => {
      return () => {
        this.finder.show(replace && !this.view.state.readOnly)
        return true
      }
    }
    const step = (forward: boolean): Command => {
      return () => {
        void this.finder.step(forward)
        return true
      }
    }
    const plain: KeyBinding[] = [
      { key: 'Enter', run: newLine, shift: newLine },
      { key: 'Backspace', run: deleteBefore, shift: deleteBefore },
      { key: 'Delete', run: deleteAfter, shift: deleteAfter },
      { key: 'ArrowLeft', run: charLeft(false), shift: charLeft(true) },
      { key: 'ArrowRight', run: charRight(false), shift: charRight(true) },
      { key: 'ArrowUp', run: lineUp, shift: selectLineUp },
      { key: 'ArrowDown', run: lineDown, shift: selectLineDown },
      { key: 'PageUp', run: pageUp, shift: selectPageUp },
      { key: 'PageDown', run: pageDown, shift: selectPageDown },
      { key: 'Home', run: cursorLineBoundaryBackward, shift: selectLineBoundaryBackward },
      { key: 'End', run: cursorLineBoundaryForward, shift: selectLineBoundaryForward },
    ]
    const all: KeyBinding[] = [
      // Alt does nothing here, and must not go back a page. AltGr, which arrives as Ctrl and Alt, can still be held after a bracket
      ...['', 'Alt-', 'Ctrl-Alt-'].flatMap((held) => plain.map((binding) => ({ ...binding, key: held + binding.key }))),
      { key: 'Mod-Backspace', run: deleteWordBefore, shift: deleteWordBefore },
      { key: 'Mod-Delete', run: deleteWordAfter, shift: deleteWordAfter },
      { key: 'Mod-ArrowLeft', run: wordLeftward(false), shift: wordLeftward(true) },
      { key: 'Mod-ArrowRight', run: wordRightward(false), shift: wordRightward(true) },
      { key: 'Mod-ArrowUp', run: scrollLines(-1) },
      { key: 'Mod-ArrowDown', run: scrollLines(1) },
      { key: 'Mod-Home', run: toEnd(false, false), shift: toEnd(false, true) },
      { key: 'Mod-End', run: toEnd(true, false), shift: toEnd(true, true) },
      { key: 'Mod-a', run: selectAll },
      { key: 'Mod-z', run: undo, shift: redo },
      { key: 'Mod-y', run: redo },
      { key: 'Mod-d', run: duplicateLines },
      { key: 'Mod-Shift-k', run: deleteLines },
      { key: 'Mod-/', run: toggleComment },
      { key: 'Mod-Shift-\\', run: goToBracket },
      { key: 'Mod-f', run: find(false) },
      { key: this.finder.replaceShortcut.key, run: find(true) },
      { key: 'F3', run: step(true), shift: step(false) },
    ]
    if (this.options.script) {
      all.push(
        { key: 'Tab', run: tab, shift: outdent },
        { key: 'Mod-Shift-[', run: foldHere },
        { key: 'Mod-Shift-]', run: unfoldHere },
        {
          key: 'Ctrl-Space',
          run: () => {
            this.completion!.force()
            return true
          },
        },
      )
    }
    return [
      Prec.highest(EditorView.domEventHandlers({ keydown: onkeydown })),
      // Also when there is nothing to undo or to move: no key of the text does something else as well
      keymap.of(all.map((binding) => ({ ...binding, preventDefault: true }))),
      EditorView.domEventHandlers({
        beforeinput({ inputType }, view) {
          if (inputType === 'historyUndo') undo(view)
          if (inputType === 'historyRedo') redo(view)
          // What else the browser would do to the page by itself, and CodeMirror doesn't expect
          return /^(history|format|delete(Entire)?(Soft|Hard)Line)/.test(inputType)
        },
      }),
    ]
  }

  // --- The mouse ---

  private pointer(): Extension {
    /** Shift and Alt only mean something in a text that has the keyboard already. */
    let active = false
    const adds = (event: MouseEvent) => active && event.altKey && !event.ctrlKey && !event.metaKey
    return [
      EditorView.clickAddsSelectionRange.of(adds),
      pressForLines,
      // Selected text can't be dragged: a press in it starts another selection
      EditorView.dragMovesSelection.of(() => false),
      EditorView.domEventHandlers({
        dragstart: () => true,
        drop: () => true,
        mousedown: (event, view) => {
          this.closeTips()
          active = this.focused
          // The caret and what is selected stay
          if (event.button === 2) return true
          if (event.button === 0 && event.shiftKey && !adds(event)) {
            // From the last caret, without the others
            const at = view.posAtCoords({ x: event.clientX, y: event.clientY }, false)
            const { main } = view.state.selection
            view.dispatch({ selection: active ? main : { anchor: at }, userEvent: 'select.pointer' })
          }
          return false
        },
        compositionend: ({ data }) => {
          // What was put together is typed only now. Nothing: it was given up
          if (!data) return
          queueMicrotask(() => {
            const { main } = this.view.state.selection
            this.completion?.typed(this.view.state.sliceDoc(main.head - 1, main.head))
          })
        },
      }),
    ]
  }

  readonly onmousemove = (event: MouseEvent) => {
    if (this.view.dom.contains(event.target as Node)) this.hover?.move(event)
  }

  readonly onmouseleave = () => this.hover?.out()

  /** For the text and the numbers beside it. */
  readonly oncontextmenu = (event: MouseEvent) => {
    const { view } = this
    if (!view.dom.contains(event.target as Node)) return
    event.preventDefault()
    event.stopPropagation()
    this.closeTips()
    const { head } = view.state.selection.main
    // By the menu key: at the caret
    const byKey = event.button !== 2
    const caret = byKey ? view.coordsAtPos(head) : null
    const at = byKey ? head : charAt(view, event.clientX, event.clientY)
    const row = byKey ? head : view.lineBlockAtHeight(event.clientY - view.documentTop).from
    const word: Word | null = (at === null ? null : wordAt(view.state, at)?.word) ?? null
    const line = view.state.doc.lineAt(row).number - 1
    const point = { left: event.clientX, right: event.clientX, top: event.clientY, bottom: event.clientY }
    view.focus()
    this.menu = {
      anchor: caret ?? point,
      items: menuItems(this, { hosts: this.options.script?.().menu?.(word) ?? [], line, folds: !!this.options.script }),
    }
  }

  /** The keyboard goes back to the text, also before a press elsewhere takes it away. */
  readonly closeMenu = () => {
    if (!this.menu) return
    this.view.focus()
    this.menu = undefined
  }

  private updated(update: ViewUpdate) {
    this.completion?.updated(update)
    this.finder.updated(update)
    if (update.docChanged) this.hover?.close()
    if (update.docChanged || update.selectionSet) this.options.onupdate(update)
    // What takes a moment, such as replacing by an expression, can come when the editor was left already
    if (update.docChanged && !this.focused && eventOf(update) !== FROM_OUTSIDE) this.options.onfocus(false)
  }
}

/** A press in the numbers counts as one at the start of the line, with everything that can follow it. */
function pressLine(view: EditorView, event: MouseEvent): boolean {
  if (event.button !== 0) return false
  event.preventDefault()
  const { clientY, button, buttons, detail, shiftKey, altKey } = event
  const clientX = view.contentDOM.getBoundingClientRect().left + 1
  const init = { clientX, clientY, button, buttons, detail, shiftKey, altKey, bubbles: true, cancelable: true }
  view.contentDOM.dispatchEvent(new MouseEvent('mousedown', init))
  return true
}

/** The user's own event of the change, for what follows from it. */
export const eventOf = (update: ViewUpdate) =>
  update.transactions.map((tr) => tr.annotation(Transaction.userEvent)).findLast((event) => event !== undefined)
