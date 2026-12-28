/** Unseen rows use the single-line estimate. A sparse Fenwick tree adds only the extra
 * height of rows that wrapped. Index, offset and update each take logarithmic time. */
export class RowHeights {
  readonly #count: number
  readonly #line: number
  readonly #extra = new Map<number, number>()
  readonly #tree = new Map<number, number>()
  #version = $state(0)

  constructor(count: number, line: number) {
    // The low-bit steps in the tree use the same unsigned 32-bit range as array lengths.
    if (count !== count >>> 0) throw new RangeError('Invalid row count')
    this.#count = count
    this.#line = line
  }

  /** Returns the change to the height of everything below this row. */
  measure(index: number, measured: number): number {
    if (!Number.isInteger(index) || index < 0 || index >= this.#count || !Number.isFinite(measured) || measured <= 0)
      return 0
    const extra = Math.max(measured - this.#line, 0)
    const change = extra - (this.#extra.get(index) ?? 0)
    if (Math.abs(change) < 0.001) return 0
    if (extra) this.#extra.set(index, extra)
    else this.#extra.delete(index)
    for (let i = index + 1; i <= this.#count; i += (i & -i) >>> 0) {
      const next = (this.#tree.get(i) ?? 0) + change
      if (next) this.#tree.set(i, next)
      else this.#tree.delete(i)
    }
    this.#version++
    return change
  }

  height(index: number): number {
    void this.#version
    return this.#line + (this.#extra.get(index) ?? 0)
  }

  offset(index: number): number {
    void this.#version
    let y = index * this.#line
    for (let i = Math.min(Math.trunc(index), this.#count); i > 0; i -= (i & -i) >>> 0) y += this.#tree.get(i) ?? 0
    return y
  }

  /** Positions below the list follow the estimated row height, as during a drag past its end. */
  indexAt(y: number): number {
    void this.#version
    let index = 0
    let extra = 0
    for (let step = 2 ** Math.floor(Math.log2(this.#count)); step >= 1; step /= 2) {
      const next = index + step
      if (next > this.#count) continue
      const amount = extra + (this.#tree.get(next) ?? 0)
      if (next * this.#line + amount <= y) {
        index = next
        extra = amount
      }
    }
    return index === this.#count ? Math.max(0, Math.floor((y - extra) / this.#line)) : index
  }
}
