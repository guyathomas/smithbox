import { EditorSelection } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { closed, hiddenAround, unfoldAt } from './folds'

/**
 * A third press takes whole lines, and dragging goes on by them. CodeMirror takes lines as they are drawn, where a closed fold
 * and all that it hides are one.
 */
export const pressForLines = EditorView.mouseSelectionStyle.of((view, start) => {
  if (start.button !== 0 || start.detail < 3) return null
  /** Beside the `...` of a fold is the end of what it hides, but the line that is seen there is meant. */
  const under = ({ clientX: x, clientY: y }: MouseEvent) => {
    const at = view.posAtCoords({ x, y }, false)
    return hiddenAround(view.state, at)?.from ?? at
  }
  let pressed = under(start)
  return {
    get(event) {
      const { doc } = view.state
      const first = doc.lineAt(pressed)
      const here = doc.lineAt(under(event))
      const back = here.from < first.from
      const last = back ? first : here
      // Its line break is taken too, and what comes after that has to be seen
      if (view.state.field(closed, false)?.has(last.number - 1)) unfoldAt(view, last.number - 1)
      const end = Math.min(last.to + 1, doc.length)
      return back ? EditorSelection.single(end, here.from) : EditorSelection.single(first.from, end)
    },
    update({ docChanged, changes }) {
      if (docChanged) pressed = changes.mapPos(pressed)
    },
  }
})
