<!-- A colour of the settings. The key with `_TT` explains it. -->
<script lang="ts">
  import { ColorField, hasText, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { ColorKey } from './keys'
  import Row from './Row.svelte'

  interface Props {
    settings: LiveSettings
    name: ColorKey
    /** The key of what it is called. */
    text: string
    disabled?: boolean
    /** Instead of the text of the key. */
    tip?: string
  }

  let { settings, name, text, disabled, tip }: Props = $props()
</script>

{#if settings.value}
  {const { X, Y, Z } = $derived(settings.value[name])}
  <Row label={t(text)} tip={tip ?? (hasText(`${text}_TT`) ? t(`${text}_TT`) : undefined)}>
    <ColorField
      value={{ r: X, g: Y, b: Z, a: 1 }}
      label={t(text)}
      {disabled}
      oncommit={({ r, g, b }) => settings.change({ [name]: { X: r, Y: g, Z: b } })}
    />
  </Row>
{/if}
