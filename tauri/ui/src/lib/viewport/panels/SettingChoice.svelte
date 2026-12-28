<!-- One of a few of the settings, kept as its number. The key with `_TT` explains it. -->
<script lang="ts">
  import { hasText, Select, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { NumberKey } from './keys'
  import Row from './Row.svelte'

  interface Props {
    settings: LiveSettings
    name: NumberKey
    /** The key of what it is called. */
    text: string
    options: { value: number; label: string }[]
    disabled?: boolean
  }

  let { settings, name, text, options, disabled }: Props = $props()
</script>

{#if settings.value}
  <Row label={t(text)} tip={hasText(`${text}_TT`) ? t(`${text}_TT`) : undefined}>
    <Select
      value={String(settings.value[name])}
      options={options.map(({ value, label }) => ({ value: String(value), label }))}
      label={t(text)}
      {disabled}
      onselect={(value) => settings.change({ [name]: Number(value) })}
    />
  </Row>
{/if}
