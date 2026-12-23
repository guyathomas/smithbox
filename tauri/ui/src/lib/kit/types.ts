/** The backgrounds the C# program gives a field, by how its value compares. */
export type Tone = 'conflict' | 'vanilla' | 'default' | 'aux-vanilla' | 'compare' | 'multiple'

/** What every text field takes. */
export interface TextProps<T> {
  /** The text to show. The field never changes it: `oncommit` has to. */
  value: string
  /** What the value belongs to. `oncommit` gets the one from when typing began. */
  target?: T
  /**
   * The field was left after an edit. A promise makes the field show its text until the new value is there, or the
   * reason when it is refused.
   */
  oncommit?: (text: string, target: T) => unknown
  /** Shown under the field. */
  error?: string
  /** The name for screen readers, when there is no `<label>`. */
  label?: string
  tone?: Tone
  /** The objects have different values; shown as a hint while the field is empty. */
  mixed?: boolean
}
