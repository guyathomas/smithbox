import type { TypedAcDesignId } from '../../../bindings/ed-param/ac_assembly'

/** What was chosen in the tool, beside the designs themselves. */
export class Choices {
  /** The ID that was typed for a new design. */
  typed = $state.raw<TypedAcDesignId>()
  /** The ID of the design to copy, at first the one that the C# program takes. */
  template = $state(1200)
  /** The colours that are shown. */
  record = $state(0)
}

const ofViews = new Map<string, Choices>()

/** Each view has its own. They stay while it shows something else, and while the panel shows another tool. */
export function choicesOf(project: number, view: number): Choices {
  const key = `${project} ${view}`
  const choices = ofViews.get(key) ?? new Choices()
  ofViews.set(key, choices)
  return choices
}
