<!-- How a value changes over the time: its curve, keys and modifiers (`FxCurveEditor.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, EmptyState, ErrorPanel, IconButton, latest, Section, Select, t, tooltip } from '$lib/kit'
  import type { CurveFunction, FxCurveEdit, FxKeyPart, ShownFxCurve } from '../../../bindings/ed-fx/ui_tree'
  import { run, useEffects } from '../ui/shared.svelte'
  import CurveGraph from './CurveGraph.svelte'
  import Modifiers from './Modifiers.svelte'
  import Numbers from './Numbers.svelte'

  const effects = useEffects()
  const { api, view } = effects
  const at = { view: view.view }
  const answer = resource(() => api.call('fx/curve', { ...at, edit: null }), {
    outdated: (event) =>
      effects.isChange(event) || event.kind === 'settings-changed' || event.kind === 'locale-changed',
  })
  /** What a drag makes of it while the effect isn't changed at once, until the next answer. */
  let preview = $state.raw<{ over: ShownFxCurve; curve: ShownFxCurve }>()
  const shown = $derived(preview && preview.over === answer.value ? preview.curve : answer.value)
  const place = $derived(shown ? `${shown.doc} ${shown.action} ${shown.value}` : '')

  let graph = $state<ReturnType<typeof CurveGraph>>()
  let picked = $state(0)
  const lists = $derived(shown?.curve.componentKeys)
  const component = $derived(Math.min(picked, (shown?.curve.components ?? 1) - 1))
  const keys = $derived((lists ? lists[component] : shown?.curve.keys) ?? [])
  const isKeyed = $derived(shown?.curve.function !== 'Constant')
  const isBezier = $derived(shown?.curve.function === 'Bezier')
  const hasTangents = $derived(isBezier || !!lists || shown?.curve.function === 'Hermite')
  const zeros = $derived(Array.from({ length: lists ? 1 : (shown?.curve.components ?? 1) }, () => 0))

  const send = (edit: FxCurveEdit, isLive: boolean) => {
    const { doc, action, value } = answer.value!
    return api.call('fx/curve/edit', { ...at, doc, action, value, edit, isLive })
  }
  async function set(edit: FxCurveEdit) {
    live.clear()
    try {
      await send(edit, false)
    } finally {
      answer.refresh()
    }
  }
  const live = latest(async (edit: FxCurveEdit) => {
    const over = answer.value
    if (!over) return
    try {
      if ((await send(edit, true)) !== null) return
      const curve = await api.call('fx/curve', { ...at, edit })
      if (curve) preview = { over, curve }
    } catch {
      // The edit at the end says what is wrong
    }
  })
  function cancel() {
    live.clear()
    preview = undefined
    run(api.call('live/cancel', { editor: 'fx', ...at }))
  }

  const functionName = (name: CurveFunction) => t(`FX_Function_${name}`)
</script>

{#snippet numbers(key: number, part: FxKeyPart, values: number[], label: string, tip: string)}
  {const edit = (values: number[]): FxCurveEdit => ({ kind: 'values', component, key, part, values })}
  <Numbers
    {values}
    label={`${label} ${key + 1}`}
    tip={t(tip)}
    onset={(values) => set(edit(values))}
    onlive={(values) => live.call(edit(values))}
    oncancel={cancel}
  />
{/snippet}

{#if answer.error}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if shown}
  {#key place}
    <div class="page">
      <div class="panel">
        <div class="left">
          <div class="title">
            <strong>{shown.title}</strong>
            {#if shown.argument}<span>{t('FX_CurveEditor_Argument', shown.argument)}</span>{/if}
            <IconButton plain icon="ArrowsAlt" label={t('FX_CurveEditor_Graph_Fit')} onclick={() => graph?.fit()} />
          </div>
          <div class="graph" {@attach tooltip(t('FX_CurveEditor_Graph_TT'))}>
            <CurveGraph
              bind:this={graph}
              curve={shown}
              {component}
              onedit={(edit) => run(set(edit))}
              onlive={(edit) => live.call(edit)}
              oncancel={cancel}
            />
          </div>
        </div>
        <div class="right">
          {#if shown.isConverted}<p class="muted">{t('FX_Inspector_Converted')}</p>{/if}
          {#if shown.description}<p class="muted">{shown.description}</p>{/if}
          <Section title={t('FX_CurveEditor_Function_Header')} tip={t('FX_CurveEditor_Function_Header_TT')}>
            <div class="function">
              <Select
                value={shown.curve.function}
                options={shown.functions.map((name) => ({
                  value: name,
                  label: functionName(name),
                  tip: t(`FX_Function_${name}_TT`),
                }))}
                text={functionName(shown.curve.function)}
                label={t('FX_CurveEditor_Function_Header')}
                tip={t('FX_CurveEditor_Function_TT')}
                disabled={shown.isFixed}
                onselect={(name) => {
                  picked = 0
                  return set({ kind: 'function', function: name as CurveFunction })
                }}
              />
              {#if isKeyed}
                <Checkbox
                  checked={shown.curve.repeats}
                  disabled={shown.isFixed}
                  tip={t('FX_CurveEditor_Loop_TT')}
                  onchange={(repeats) => set({ kind: 'loop', repeats })}
                >
                  {t('FX_CurveEditor_Loop')}
                </Checkbox>
              {/if}
              {#if lists}
                <Numbers
                  values={[shown.duration]}
                  label={t('FX_CurveEditor_Position')}
                  tip={t('FX_CurveEditor_Duration_TT')}
                  disabled={shown.isFixed}
                  hasPreview={false}
                  onset={([duration = 0]) => set({ kind: 'duration', duration })}
                />
              {/if}
            </div>
            {#if shown.isFixed}<p class="muted">{t('FX_CurveEditor_Fixed_Shape')}</p>{/if}
          </Section>
          <Section title={t('FX_CurveEditor_Keys_Header')} tip={t('FX_CurveEditor_Keys_Header_TT')}>
            {#if isKeyed}
              {#if lists && lists.length > 1}
                <Select
                  value={String(component)}
                  options={lists.map((_, index) => ({
                    value: String(index),
                    label: t('FX_CurveEditor_Component').replace('%d', String(index)),
                  }))}
                  label={t('FX_CurveEditor_Keys_Header')}
                  tip={t('FX_CurveEditor_Component_TT')}
                  onselect={(index) => void (picked = Number(index))}
                />
              {/if}
              <table>
                <thead>
                  <tr>
                    <th scope="col" class="time">{t('FX_CurveEditor_Position')}</th>
                    <th scope="col">{t('FX_CurveEditor_Value')}</th>
                    {#if hasTangents}
                      <th scope="col">
                        {t(isBezier ? 'FX_CurveEditor_Bezier_Leave' : 'FX_CurveEditor_Hermite_Angle1')}
                      </th>
                      <th scope="col">
                        {t(isBezier ? 'FX_CurveEditor_Bezier_Arrive' : 'FX_CurveEditor_Hermite_Angle2')}
                      </th>
                    {/if}
                    <td class="remove"></td>
                  </tr>
                </thead>
                <tbody>
                  {#each keys as key, index (index)}
                    {const position = (position: number): FxCurveEdit => ({
                      kind: 'position',
                      component,
                      key: index,
                      position,
                    })}
                    <tr>
                      <td>
                        <Numbers
                          values={[key.position]}
                          label={`${t('FX_CurveEditor_Position')} ${index + 1}`}
                          tip={t('FX_CurveEditor_Position_TT')}
                          onset={([time = 0]) => set(position(time))}
                          onlive={([time = 0]) => live.call(position(time))}
                          oncancel={cancel}
                        />
                      </td>
                      <td>
                        {@render numbers(
                          index,
                          'Value',
                          key.value,
                          t('FX_CurveEditor_Value'),
                          'FX_CurveEditor_Value_TT',
                        )}
                      </td>
                      {#if hasTangents}
                        <td>
                          {@render numbers(
                            index,
                            'Before',
                            key.before ?? zeros,
                            t(isBezier ? 'FX_CurveEditor_Bezier_Leave' : 'FX_CurveEditor_Hermite_Angle1'),
                            isBezier ? 'FX_CurveEditor_Bezier_Leave_TT' : 'FX_CurveEditor_Hermite_Angle_TT',
                          )}
                        </td>
                        <td>
                          {@render numbers(
                            index,
                            'After',
                            key.after ?? zeros,
                            t(isBezier ? 'FX_CurveEditor_Bezier_Arrive' : 'FX_CurveEditor_Hermite_Angle2'),
                            isBezier ? 'FX_CurveEditor_Bezier_Arrive_TT' : 'FX_CurveEditor_Hermite_Angle_TT',
                          )}
                        </td>
                      {/if}
                      <td>
                        <IconButton
                          plain
                          icon="Minus"
                          label={t('FX_CurveEditor_Remove_Key_TT')}
                          disabled={keys.length < 2}
                          onclick={() => run(set({ kind: 'removeKey', component, key: index }))}
                        />
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
              <div>
                <Button
                  icon="Plus"
                  tip={t('FX_CurveEditor_Add_Key_TT')}
                  onclick={() => run(set({ kind: 'addKey', component, position: null }))}
                >
                  {t('FX_CurveEditor_Add_Key')}
                </Button>
              </div>
            {:else}
              <Numbers
                values={shown.curve.constant ?? zeros}
                label={t('FX_CurveEditor_Value')}
                tip={t('FX_CurveEditor_Constant_TT')}
                onset={(values) => set({ kind: 'constant', values })}
                onlive={(values) => live.call({ kind: 'constant', values })}
                oncancel={cancel}
              />
            {/if}
          </Section>
          {#if shown.modifiers}
            <Modifiers {effects} curve={shown} modifiers={shown.modifiers} />
          {/if}
        </div>
      </div>
    </div>
  {/key}
{:else if answer.value === null}
  <EmptyState title={t('FX_CurveEditor_No_Property')} />
{/if}

<style>
  .page {
    height: 100%;
    container-type: inline-size;
  }

  .panel {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(18rem, 2fr);
    gap: 0.6rem;
    height: 100%;
    min-height: 0;
    padding: 0.4rem;
    box-sizing: border-box;
  }

  @container (max-width: 40rem) {
    .panel {
      grid-template-rows: minmax(12rem, 2fr) minmax(0, 3fr);
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .left,
  .right {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-width: 0;
    min-height: 0;
  }

  .right {
    overflow: auto;
  }

  .title {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.8rem;
  }

  .title > :global(:last-child) {
    margin-left: auto;
  }

  .title span,
  .muted {
    color: var(--kit-muted);
  }

  .graph {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .function {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(7rem, 1fr));
    align-items: center;
    gap: 0.5rem;
  }

  p {
    margin: 0;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  table {
    width: 100%;
    border-spacing: 0.2rem;
    table-layout: fixed;
  }

  th {
    color: var(--kit-muted);
    font-weight: normal;
    text-align: start;
  }

  td {
    padding: 0;
  }

  .time {
    width: 5rem;
  }

  .remove {
    width: 1.8rem;
  }
</style>
