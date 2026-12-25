<!-- Random values for the selected faces, and variations of the shown one (`FaceGenRandomiseTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, EmptyState, RangeField, Section, t, tooltip } from '$lib/kit'
  import type { FaceLayout } from '../../../bindings/ed-facegen/facegen_core'
  import { outdatedFor, randomiseText, useFaces } from './shared.svelte'

  const faces = useFaces()
  const { api, state: kept } = faces
  const panel = $derived(faces.panel)
  const param = $derived(panel?.param ?? null)
  const face = $derived(panel?.face)
  const options = kept.random
  const count = $derived(panel?.selected.length ?? 0)

  const layout = resource<FaceLayout | undefined>(
    () => (param === null ? Promise.resolve(undefined) : api.call('facegen/layout', { doc: param })),
    { outdated: outdatedFor(api.id) },
  )
  const groups = $derived(layout.value?.groups ?? [])

  function lock(title: string, changes: boolean) {
    options.lockedGroups = options.lockedGroups.filter((other) => other !== title)
    if (!changes) options.lockedGroups.push(title)
  }

  async function vary() {
    if (!face) return
    await api.call('facegen/variations', {
      row: face.row,
      sex: null,
      options: $state.snapshot(options),
      seed: kept.seed,
      count: kept.variations,
    })
    kept.drawSeed()
  }

  const ways = [
    [true, 'FACEGEN_Randomise_Around_Current'],
    [false, 'FACEGEN_Randomise_From_Neutral'],
  ] as const
</script>

{#if panel && !face}
  <EmptyState title={t('FACEGEN_Properties_No_Face')} />
{:else if face}
  <div class="page">
    <p>{t('FACEGEN_Randomise_Hint')}</p>
    <Section title={t('FACEGEN_Randomise_Mode')} tip={t('FACEGEN_Randomise_Mode_TT')}>
      <div class="line" role="radiogroup" aria-label={t('FACEGEN_Randomise_Mode')}>
        {#each ways as [value, text] (value)}
          <label {@attach tooltip(t(`${text}_TT`))}>
            <input type="radio" name="facegen-around-{api.id}" {value} bind:group={options.aroundCurrent} />
            {t(text)}
          </label>
        {/each}
      </div>
      <div class="field">
        <span>{t('FACEGEN_Randomise_Strength_Label')}</span>
        <RangeField
          value={options.strength}
          range={{ min: 0, max: 1, step: 0.01, perUnit: 100 }}
          label={t('FACEGEN_Randomise_Strength_Label')}
          onchange={(value) => void (options.strength = value)}
          live
        />
      </div>
      <div class="line">
        <Checkbox
          checked={options.parts}
          tip={t('FACEGEN_Randomise_Parts_TT')}
          onchange={(on) => void (options.parts = on)}
        >
          {t('FACEGEN_Randomise_Parts')}
        </Checkbox>
        <Checkbox checked={options.colors} onchange={(on) => void (options.colors = on)}>
          {t('FACEGEN_Randomise_Colours')}
        </Checkbox>
      </div>
    </Section>
    <Section title={t('FACEGEN_Randomise_Groups')} tip={t('FACEGEN_Randomise_Groups_TT')}>
      <div class="groups">
        {#each groups as { title }, at (at)}
          <Checkbox checked={!options.lockedGroups.includes(title)} onchange={(on) => lock(title, on)}>
            {title}
          </Checkbox>
        {/each}
      </div>
    </Section>
    <div class="field">
      <span {@attach tooltip(t('FACEGEN_Randomise_Seed_TT'))}>{t('FACEGEN_Randomise_Seed')}</span>
      <RangeField
        value={kept.seed}
        range={{ min: -0x80000000, max: 0x7fffffff, step: 1, perUnit: 1 }}
        label={t('FACEGEN_Randomise_Seed')}
        onchange={(value) => void (kept.seed = value)}
        bare
      />
    </div>
    <div class="line">
      <Button onclick={() => kept.drawSeed()}>{t('FACEGEN_Randomise_New_Seed')}</Button>
      <Button tip={t('FACEGEN_Randomise_Face_TT')} onclick={faces.randomise}>{randomiseText(count)}</Button>
    </div>
    <Section title={t('FACEGEN_Randomise_Variations')} tip={t('FACEGEN_Randomise_Variations_Tip')}>
      <div class="field">
        <span>{t('FACEGEN_Randomise_Variation_Count')}</span>
        <RangeField
          value={kept.variations}
          range={{ min: 1, max: 100, step: 1, perUnit: 1 }}
          label={t('FACEGEN_Randomise_Variation_Count')}
          onchange={(value) => void (kept.variations = value)}
        />
      </div>
      <Button tip={t('FACEGEN_Randomise_Make_Variations_TT')} onclick={vary}>
        {t('FACEGEN_Randomise_Make_Variations', kept.variations)}
      </Button>
    </Section>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 1rem;
  }

  .field {
    display: grid;
    grid-template-columns: 5rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
    margin: 0.3rem 0;
  }

  .groups {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr));
    gap: 0.1rem 0.6rem;
  }
</style>
