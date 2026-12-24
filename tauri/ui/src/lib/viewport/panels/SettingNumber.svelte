<!-- A number of the settings with its name before it, in a panel or a menu. The key with `_TT` explains it. -->
<script lang="ts">
  import { RangeField, hasText, t, type Range } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { NumberKey } from './keys'
  import Row from './Row.svelte'

  interface Props {
    settings: LiveSettings
    name: NumberKey
    /** The key of what it is called. */
    text: string
    range: Range
    /** Left out: the setting changes while it is dragged, and the picture with it. */
    late?: boolean
  }

  let { settings, name, text, range, late = false }: Props = $props()
</script>

{#if settings.value}
  <Row label={t(text)} tip={hasText(`${text}_TT`) ? t(`${text}_TT`) : undefined}>
    <RangeField
      value={settings.value[name]}
      {range}
      label={t(text)}
      live={!late}
      bare
      onchange={(value) => settings.change({ [name]: value })}
    />
  </Row>
{/if}
