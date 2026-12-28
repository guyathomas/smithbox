<script lang="ts">
  import { Checkbox, RangeField, Select, t, tooltip } from '$lib/kit'
  import { compare, groups, toggles, type Group, type DisplaySettings } from './display'
  interface Props {
    group: Group
    options: DisplaySettings
    missing?: boolean
  }
  const { group, options, missing = false }: Props = $props()
  const source = $derived(options.settings.values.Interface_AnimationEditor_Compare ?? 0)
</script>

<div class="section">
  {#each toggles as [key, label, tip, , , index] (key)}
    {#if groups[index] === group}
      <Checkbox
        checked={options.checked(key)}
        tip={t(tip)}
        disabled={options.disabled(key)}
        onchange={(value) => options.settings.set({ [key]: value })}
      >
        {t(label)}
      </Checkbox>
    {/if}
  {/each}
  {#each options.sliders(group) as { key, label, value, range, disabled } (key)}
    <div {@attach tooltip(t(label + '_TT'))}>
      <RangeField {range} {disabled} label={t(label)} {value} onchange={(next) => options.adjust(key, next)} />
    </div>
  {/each}
  {#if group === groups[3]}
    <Select
      label={t(group)}
      value={String(source)}
      options={compare.map((text, index) => ({ value: String(index), label: t(text) }))}
      onselect={(value) => options.settings.set({ Interface_AnimationEditor_Compare: Number(value) })}
    />
    <p>{t((compare[source] ?? compare[0]) + '_TT')}</p>
    {#if source !== 0}
      {#if missing}<p>{t('ANIM_Compare_Missing')}</p>{/if}
      {#if !options.checked('Interface_AnimationEditor_Skeleton')}<p>{t('ANIM_Compare_Needs_Skeleton')}</p>{/if}
    {/if}
  {/if}
</div>

<style>
  .section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-width: min(15rem, 50vw);
  }
  p {
    margin: 0;
    color: var(--kit-muted);
    max-width: 25em;
    white-space: normal;
  }
</style>
