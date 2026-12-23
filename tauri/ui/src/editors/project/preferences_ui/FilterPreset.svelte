<!-- A named choice of what the viewport shows. -->
<script lang="ts">
  import { callApp } from '$lib/api'
  import { Checkbox, TextField, t } from '$lib/kit'
  import type { RenderFilterPreset } from '../../../bindings/sb-settings/settings'
  import type { OwnProps } from './definitions/define'
  import { filters, hasFilter, withFilter } from './filters'

  let { settings, at = 1 }: OwnProps = $props()

  const key = $derived(`Viewport_Filter_Preset_${at as 1 | 2 | 3 | 4 | 5 | 6}` as const)
  const preset = $derived(settings[key])

  const change = (more: Partial<RenderFilterPreset>) =>
    callApp('settings/set', { values: { [key]: { ...preset, ...more } } })
</script>

<div class="preset">
  <div class="name">
    <TextField
      value={preset.Name}
      maxlength={32}
      label={t('PREF_FilerPreset_Name')}
      placeholder={t('PREF_FilerPreset_Name')}
      oncommit={(Name) => change({ Name })}
    />
  </div>
  <div class="filters" role="group" aria-label={t('PREF_FilterPreset_Filters_to_Set')}>
    {#each filters as filter, bit (filter)}
      <Checkbox
        checked={hasFilter(preset.Filters, bit)}
        onchange={(on) => change({ Filters: withFilter(preset.Filters, bit, on) })}
      >
        {t(`VIEWPORT_ENUM_RenderFilter_${filter}`)}
      </Checkbox>
    {/each}
  </div>
</div>

<style>
  .preset {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    width: 100%;
  }

  .name {
    max-width: 20rem;
  }

  .filters {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr));
    gap: 0 0.6rem;
  }
</style>
