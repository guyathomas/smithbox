<script lang="ts" generics="Stamp">
  import { Button, NumberField, Section, Select } from '$lib/kit'
  import type { Action, File, Kind, Row } from '../../bindings/ed-maptools/ledges'
  import { report } from '$lib/shell'
  const run = (p: Promise<unknown>) => void p.catch(report)
  import { checked, hint, l, type Point } from './shared'

  type FieldAction = Extract<
    Action,
    {
      kind:
        'Select' | 'Set' | 'Move' | 'Frame' | 'DeletePoint' | 'Duplicate' | 'Delete' | 'Pull' | 'Split' | 'DeleteChain'
    }
  >
  type Edit = (action: FieldAction, stamp?: Stamp) => Promise<void>
  let {
    file,
    stamp,
    row,
    index,
    edit,
    readOnly = false,
  }: {
    file: Pick<File, 'wire' | 'params' | 'picked'>
    stamp: Stamp
    row: Row
    index: number
    edit: Edit
    readOnly?: boolean
  } = $props()
  const kinds: Kind[] = ['Grapple', 'Hang', 'Hug']
  const vectors = ['a', 'b', 'pull'] as const
  type Field = (typeof vectors)[number]
  type Scalar = 'group' | 'variation' | 'unknown' | 'pull_flag'
  const grapple = $derived(row.kind === 'Grapple')
  const hasPull = $derived(row.pull.some((n) => n !== 0))
  const scalars = $derived<{ key: Scalar; label: string; range?: [number, number] }[]>([
    { key: 'group', label: l(grapple ? 'Field_Group' : 'Field_Chain'), range: [-2147483648, 2147483647] },
    { key: 'variation', label: l('Field_Variation'), range: [0, 255] },
    { key: 'unknown', label: l('Field_Unk36'), range: [0, 255] },
    { key: 'pull_flag', label: hint('RawFlag') },
  ])
  const names = $derived({
    a: l(grapple ? 'Field_Grapple_Start' : 'Field_Start'),
    b: l(grapple ? 'Field_Grapple_End' : 'Field_End'),
    pull: l('Field_Pull'),
  })
  const selected = $derived(file.picked?.[1])
  const selectedField = $derived(selected === 3 ? 'pull' : selected === 2 ? 'b' : 'a')
  function vector(text: string, target: { axis: number; field: Field; entry: Row; stamp: Stamp; move: boolean }) {
    const copy: Point = [...target.entry[target.field]]
    copy[target.axis] = checked(text)
    if (target.move) return edit({ kind: 'Move', position: copy }, target.stamp)
    return edit({ kind: 'Set', row: { ...target.entry, [target.field]: copy } }, target.stamp)
  }
  function scalar(text: string, target: { key: Scalar; entry: Row; stamp: Stamp; range?: [number, number] }) {
    const n = checked(text, target.range)
    return edit({ kind: 'Set', row: { ...target.entry, [target.key]: n } }, target.stamp)
  }
</script>

{#snippet coordinates(field: Field, move: boolean)}
  {const title = $derived(move ? hint('Point') : names[field])}
  <div class="line">
    <span>{title}</span>
    {#each row[field] as n, axis (axis)}
      <NumberField
        disabled={readOnly}
        value={String(Number(n.toFixed(5)))}
        label={title + ' ' + 'XYZ'[axis]}
        target={{ axis, field, move, stamp, entry: row }}
        oncommit={vector}
      />
    {/each}
  </div>
{/snippet}
<Section title={l('Entry_Header', index)}>
  <div class="field">
    <span>{l('Field_Type')}</span>
    <Select
      disabled={readOnly}
      label={l('Field_Type')}
      value={row.kind}
      target={{ entry: row, stamp }}
      options={kinds.map((value) => ({ value, label: l('Type_' + value) }))}
      onselect={(kind, held) => edit({ kind: 'Set', row: { ...held.entry, kind: kind as Kind } }, held.stamp)}
    />
  </div>
  {#each vectors as field (field)}
    {#if field !== 'pull' || grapple || hasPull}
      {@render coordinates(field, false)}
    {/if}
  {/each}
  {#each scalars as { key, label, range } (key)}
    <div class="field">
      <span>{label}</span>
      <NumberField
        disabled={readOnly}
        value={String(row[key])}
        {label}
        target={{ key, stamp, entry: row, range }}
        oncommit={scalar}
      />
    </div>
  {/each}
  {#if grapple}
    <p>
      {file.wire
        ? l('Variation_Row', file.wire)
        : file.params
          ? l('Variation_Missing', row.variation)
          : l('Variation_No_Params')}
    </p>
  {/if}
  {#if !readOnly}
    <div class="row">
      {#each vectors as field, at (field)}
        {#if field === 'a' || (field === 'b' && !grapple) || (field === 'pull' && grapple && hasPull)}
          <Button primary={selected === at + 1} onclick={() => run(edit({ kind: 'Select', index, point: at + 1 }))}>
            {hint('SelectPoint', names[field])}
          </Button>
        {/if}
      {/each}
    </div>
    {#if file.picked}
      <p>{l('Picked', l('Handle_' + file.picked[0], index))} · {hint('Handles', file.picked[2])}</p>
      {@render coordinates(selectedField, true)}
      <Button onclick={() => run(edit({ kind: 'DeletePoint' }))}>{l('Delete_Point')}</Button>
    {/if}
  {/if}
  <div class="row">
    <Button onclick={() => run(edit({ kind: 'Frame' }))}>{hint('Frame')}</Button>
    {#if !readOnly}
      <Button onclick={() => run(edit({ kind: 'Duplicate' }))}>{l('Duplicate')}</Button>
      <Button onclick={() => run(edit({ kind: 'Delete' }))}>{l('Delete')}</Button>
      {#if grapple}
        <Button onclick={() => run(edit({ kind: 'Pull', enabled: !hasPull }))}>
          {l(hasPull ? 'Remove_Pull' : 'Add_Pull')}
        </Button>
      {:else}
        <Button onclick={() => run(edit({ kind: 'Split', at: 0.5 }))}>{l('Split')}</Button>
        <Button onclick={() => run(edit({ kind: 'DeleteChain' }))}>{l('Delete_Chain')}</Button>
      {/if}
    {/if}
  </div>
</Section>

<style>
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin: 0.45rem 0;
  }
  .line,
  .field {
    display: grid;
    align-items: center;
    gap: 0.35rem;
    margin: 0.3rem 0;
    grid-template-columns: minmax(4.5rem, 1fr) repeat(3, minmax(0, 1fr));
  }
  .field {
    grid-template-columns: minmax(7rem, 1fr) minmax(5rem, 1.2fr);
  }
  p {
    overflow-wrap: anywhere;
    margin: 0.35rem 0;
  }
</style>
