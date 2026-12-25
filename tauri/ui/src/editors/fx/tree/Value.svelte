<!-- The field of one value of an action, by what it is. -->
<script lang="ts">
  import type { DocId } from '$lib/api'
  import { Checkbox, ColorField, Select, t, tooltip, type Color } from '$lib/kit'
  import type { NewFxValue } from '../../../bindings/ed-fx/edits'
  import type { FxValue } from '../../../bindings/ed-fx/ui_tree'
  import { run, type Effects } from '../ui/shared.svelte'
  import Numbers from './Numbers.svelte'
  import ResourceField from './ResourceField.svelte'

  interface Props {
    effects: Effects
    doc: DocId
    value: FxValue
    onset: (value: NewFxValue, isLive?: boolean) => Promise<unknown>
    /** Shows it in the curve editor. */
    onopen: () => void
  }
  let { effects, doc, value, onset, onopen }: Props = $props()

  const { content, label } = $derived(value)
  const made = (values: number[]): NewFxValue => ({
    kind: 'isCurve' in content && content.isCurve ? 'Constant' : 'Numbers',
    value: values,
  })
  const set = (values: number[]) => onset(made(values))
  const live = (values: number[]) => onset(made(values), true)
  const cancel = () => run(effects.api.call('live/cancel', { editor: 'fx', view: effects.view.view }))
  const channels = ({ r, g, b, a }: Color) => [r, g, b, a]
  const color = ([r = 0, g = 0, b = 0, a = 1]: number[]): Color => ({ r, g, b, a })
  const select = (item: number) => run(effects.api.call('fx/view/select-item', { view: effects.view.view, item }))
</script>

{#if content.kind === 'Flag'}
  <Checkbox checked={content.value} {label} onchange={(on) => set([on ? 1 : 0])} />
{:else if content.kind === 'Choice'}
  {const now = $derived(content.value)}
  <Select
    value={String(now)}
    options={[
      ...content.choices.map(({ name, value, description }) => ({
        value: String(value),
        label: name,
        tip: description ?? undefined,
      })),
      ...(content.choices.some(({ value }) => value === now) ? [] : [{ value: String(now), label: String(now) }]),
    ]}
    {label}
    onselect={(picked) => set([Number(picked)])}
  />
{:else if content.kind === 'Integer'}
  <Numbers values={[content.value]} {label} isInteger onset={set} onlive={live} oncancel={cancel} />
{:else if content.kind === 'Resource'}
  <ResourceField {effects} {doc} {label} value={content.value} resource={content.resource} onset={(id) => set([id])} />
{:else if content.kind === 'Numbers'}
  <div class="numbers">
    <Numbers values={content.values} {label} onset={set} onlive={live} oncancel={cancel} />
    {#if content.isColor && content.values.length === 4}
      <ColorField
        value={color(content.values)}
        alpha
        {label}
        oncommit={(picked) => set(channels(picked))}
        onlive={(picked) => live(channels(picked))}
        oncancel={cancel}
      />
    {/if}
  </div>
{:else if content.kind === 'Curve'}
  <button
    type="button"
    onclick={onopen}
    {@attach tooltip([t('FX_Inspector_Curve_Open_TT'), '', ...content.keys].join('\n'))}
  >
    {content.summary}
  </button>
{:else if content.kind === 'Call'}
  {const { item, name } = $derived(content)}
  <button type="button" onclick={() => select(item)} {@attach tooltip(t('FX_Inspector_Call_TT'))}>{name}</button>
{:else}
  <span {@attach tooltip(content.isWrapped ? t('FX_Inspector_Wrapped_TT') : undefined)}>{content.text}</span>
{/if}
{#if value.modifiers.length}
  <p>{t('FX_Inspector_Modifiers', value.modifiers.join(', '))}</p>
{/if}

<style>
  .numbers {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  .numbers > :global(:first-child) {
    flex: 1;
  }

  button {
    padding: 0.1rem 0.25rem;
    border: 0;
    background: none;
    color: var(--kit-accent);
    font: inherit;
    text-align: start;
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  button:hover {
    text-decoration: underline;
  }

  p {
    margin: 0.2rem 0 0;
    color: var(--kit-muted);
    font-size: var(--kit-small);
  }
</style>
