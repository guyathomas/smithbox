<!-- One field for each number of a value, up to four in a row. The whole value is given on, also for one changed number. -->
<script lang="ts">
  import { NumberField, tooltip } from '$lib/kit'
  import { readInteger, readNumber, stepped } from './numbers'

  interface Props {
    values: readonly number[]
    /** The name for all, to which the number of the field is added if there are several. */
    label: string
    tip?: string
    isInteger?: boolean
    /** The most that a whole number can be. */
    high?: number
    /** Whether the fields have a grip to drag. */
    hasPreview?: boolean
    disabled?: boolean
    /** Also which of them was changed. */
    onset: (values: number[], index: number) => unknown
    onlive?: (values: number[]) => unknown
    oncancel?: () => unknown
  }
  let {
    values,
    label,
    tip,
    isInteger = false,
    high,
    hasPreview = true,
    disabled = false,
    onset,
    onlive,
    oncancel,
  }: Props = $props()

  /** A second field can be left before the answer for the first is here. */
  let sent: { over: readonly number[]; values: number[] } | undefined
  const now = () => (sent?.over === values ? sent.values : values)

  function withNumber(index: number, number: number) {
    const next = [...now()]
    next[index] = number
    return next
  }
  async function commit(index: number, number: number) {
    const mine = { over: values, values: withNumber(index, number) }
    sent = mine
    try {
      await onset(mine.values, index)
    } catch (error) {
      if (sent === mine) sent = undefined
      throw error
    }
  }
  function step(steps: number, index: number, phase: 'live' | 'done' | 'cancel') {
    if (phase === 'cancel') return oncancel?.()
    const number = stepped(now()[index] ?? 0, steps, isInteger)
    return phase === 'live' ? onlive?.(withNumber(index, number)) : commit(index, number)
  }
</script>

<span class="numbers" style:--columns={Math.min(values.length, 4)} {@attach tooltip(tip)}>
  {#each values as value, index (index)}
    <NumberField
      value={String(value)}
      target={index}
      label={values.length > 1 ? `${label} ${index + 1}` : label}
      {disabled}
      oncommit={async (text, index) =>
        commit(index, isInteger ? readInteger(text, high ? 0 : undefined, high) : readNumber(text))}
      onstep={hasPreview ? step : undefined}
    />
  {/each}
</span>

<style>
  .numbers {
    display: grid;
    /* Fewer in a row where they would be too narrow to read */
    grid-template-columns: repeat(
      auto-fit,
      minmax(max(min(4.5rem, 100%), (100% - (var(--columns) - 1) * 0.25rem) / var(--columns)), 1fr)
    );
    gap: 0.25rem;
    min-width: 0;
  }
</style>
