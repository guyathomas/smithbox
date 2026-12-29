<script lang="ts">
  import { untrack } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { Button, Checkbox, t } from '$lib/kit'
  import type { Set as TextureSet, Shift } from '../../../bindings/ed-maptools/variant'

  let { set, busy, apply }: { set: TextureSet; busy: boolean; apply: (group: TextureSet, shift: Shift) => void } =
    $props()
  const current = untrack(() => set.applied)
  let hue = $state(current?.Hue ?? 0)
  let saturation = $state(current?.Saturation ?? 1)
  let value = $state(current?.Value ?? 1)
  const checked = new SvelteSet<string>(
    untrack(() => current?.Suffixes ?? set.suffixes.filter((s) => s === '' || s === '_a')),
  )
  const l = (key: string, ...args: unknown[]) => t('MODEL_VariantTool_Shift_' + key, ...args)
  const reset = () => apply(set, { Hue: 0, Saturation: 1, Value: 1, Suffixes: ['_a'] })
</script>

<div class="set">
  <b>{set.name}</b>
  <div class="detail">{set.textures.map((pair) => pair[0]).join(', ')}</div>
  <div class="row">
    {#each set.suffixes as part (part)}
      <Checkbox
        disabled={busy}
        checked={checked.has(part)}
        onchange={(v) => {
          if (v) checked.add(part)
          else checked.delete(part)
        }}
      >
        {part || t('MAP_Variant_No_Suffix')}
      </Checkbox>
    {/each}
  </div>
  <label>
    {t('MAP_Variant_Hue')} <input type="range" min="-180" max="180" bind:value={hue} disabled={busy} /><output>
      {hue}°
    </output>
  </label>
  <label>
    {t('MAP_Variant_Saturation')}
    <input type="range" min="0" max="3" step="0.01" bind:value={saturation} disabled={busy} /><output>
      ×{saturation.toFixed(2)}
    </output>
  </label>
  <label>
    {t('MAP_Variant_Brightness')} <input type="range" min="0" max="3" step="0.01" bind:value disabled={busy} /><output>
      ×{value.toFixed(2)}
    </output>
  </label>
  {#if set.applied}
    <div class="detail">
      {l('Applied', set.applied.Hue, set.applied.Saturation, set.applied.Value, set.applied.Suffixes.join(', '))}
    </div>
  {/if}
  <div class="row">
    <Button
      primary
      disabled={busy || !checked.size}
      onclick={() => apply(set, { Hue: hue, Saturation: saturation, Value: value, Suffixes: [...checked] })}
    >
      {l('Apply')}
    </Button>
    <Button disabled={busy || !set.applied} onclick={reset}>{l('Reset')}</Button>
  </div>
</div>

<style>
  .set {
    margin: 0.45rem 0 0.8rem;
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    margin: 0.3rem 0;
  }
  .detail {
    color: var(--kit-muted);
    font-size: 0.9em;
  }
  label {
    display: grid;
    align-items: center;
    grid-template-columns: 6.1rem minmax(0, 1fr) 3.3rem;
    gap: 0.3rem;
  }
  output {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  input {
    width: 100%;
    min-width: 0;
    accent-color: var(--kit-accent);
  }
</style>
