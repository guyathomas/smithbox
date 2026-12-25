<!-- What varies a curve: random ranges, or a factor by a value that the game gives. -->
<script lang="ts">
  import { IconButton, Section, Select, t } from '$lib/kit'
  import type { CurveData, FxModifier, ShownFxCurve } from '../../../bindings/ed-fx/ui_tree'
  import type { ModifierEdit } from '../../../bindings/ed-fx/edits'
  import { run, type Effects } from '../ui/shared.svelte'
  import Numbers from './Numbers.svelte'

  interface Props {
    effects: Effects
    curve: ShownFxCurve
    modifiers: FxModifier[]
  }
  let { effects, curve, modifiers }: Props = $props()

  function change(edit: ModifierEdit, isLive = false) {
    const { doc, action, value } = curve
    const path = { index: value, inner: 0 }
    return effects.api.call('fx/value/modifier', { view: effects.view.view, doc, action, path, edit, isLive })
  }
  const cancel = () => run(effects.api.call('live/cancel', { editor: 'fx', view: effects.view.view }))
  const withKey = (curve: CurveData, index: number, [position = 0, ...value]: number[]): CurveData => ({
    ...curve,
    keys: curve.keys
      .map((key, at) => (at === index ? { ...key, position: Math.max(position, 0), value } : key))
      .sort((a, b) => a.position - b.position),
  })
  const isRandom = ({ external }: FxModifier) => external === null
</script>

<Section title={t('FX_CurveEditor_Modifiers_Header')} tip={t('FX_CurveEditor_Modifiers_Header_TT')}>
  {#each modifiers as modifier, index (index)}
    {const { name, ranges, seeds, external, factor } = $derived(modifier)}
    <section aria-label={name}>
      <div class="heading">
        <strong>{name}</strong>
        <IconButton
          plain
          icon="Minus"
          label={t('FX_CurveEditor_Remove_Modifier_TT')}
          onclick={() => run(change({ kind: 'remove', index }))}
        />
      </div>
      <p>{t(`FX_Modifier_${name}_TT`)}</p>
      {#if isRandom(modifier)}
        <div class="fields">
          {#each ranges as { name, values }, range (range)}
            <span>{name}</span>
            <Numbers
              {values}
              label={name}
              tip={t('FX_CurveEditor_Modifier_Range_TT')}
              onset={(values) => change({ kind: 'range', index, range, values })}
              onlive={(values) => change({ kind: 'range', index, range, values }, true)}
              oncancel={cancel}
            />
          {/each}
          <span>{t('FX_CurveEditor_Modifier_Seeds')}</span>
          <Numbers
            values={seeds}
            label={t('FX_CurveEditor_Modifier_Seeds')}
            tip={t('FX_CurveEditor_Modifier_Seed_TT')}
            isInteger
            high={0xffffffff}
            hasPreview={false}
            onset={(values, component) =>
              change({ kind: 'seed', index, component, seed: (values[component] ?? 0) >>> 0 })}
          />
        </div>
      {:else}
        <div class="fields">
          <span>{t('FX_CurveEditor_Modifier_External')}</span>
          <Numbers
            values={[external ?? 0]}
            label={t('FX_CurveEditor_Modifier_External')}
            tip={t('FX_CurveEditor_Modifier_External_TT')}
            isInteger
            hasPreview={false}
            onset={([id = 0]) => change({ kind: 'externalValue', index, id: Math.max(id, 0) })}
          />
        </div>
        {#if factor}
          <span class="muted">{t('FX_CurveEditor_Modifier_Factor')}</span>
          {#if factor.constant}
            <Numbers
              values={factor.constant}
              label={t('FX_CurveEditor_Modifier_Factor')}
              onset={(constant) =>
                change({ kind: 'factor', index, curve: { ...factor, function: 'Constant', constant } })}
            />
          {:else if factor.componentKeys}
            <span class="muted">
              {t('FX_Inspector_Curve_Summary', factor.function, factor.componentKeys.flat().length, '')}
            </span>
          {:else}
            {#each factor.keys as key, at (at)}
              <Numbers
                values={[key.position, ...key.value]}
                label={`${t('FX_CurveEditor_Modifier_Factor')} ${at + 1}`}
                tip={t('FX_CurveEditor_Modifier_Factor_Key_TT')}
                hasPreview={false}
                onset={(values) => change({ kind: 'factor', index, curve: withKey(factor, at, values) })}
              />
            {/each}
          {/if}
        {/if}
      {/if}
    </section>
  {:else}
    <p>{t('FX_CurveEditor_No_Modifiers')}</p>
  {/each}
  <Select
    value=""
    placeholder={t('FX_CurveEditor_Add_Modifier')}
    options={curve.modifierTypes.map(({ type, name }) => ({
      value: String(type),
      label: name,
      tip: t(`FX_Modifier_${name}_TT`),
    }))}
    label={t('FX_CurveEditor_Add_Modifier')}
    tip={t('FX_CurveEditor_Add_Modifier_TT')}
    onselect={(type) => change({ kind: 'add', modifierType: Number(type) })}
  />
</Section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0.4rem;
    border: 1px solid var(--kit-line);
    border-radius: 3px;
  }

  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.6rem;
  }

  p {
    margin: 0;
  }

  p,
  .muted,
  .fields > span {
    color: var(--kit-muted);
  }
</style>
