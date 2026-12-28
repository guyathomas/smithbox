<!-- A setting that is on or off. The key with `_TT` explains it. -->
<script lang="ts">
  import { Checkbox, hasText, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { CheckKey } from './keys'

  interface Props {
    settings: LiveSettings
    name: CheckKey
    /** The key of what it is called. */
    text: string
    disabled?: boolean
    /** Instead of the text of the key. */
    tip?: string
  }

  let { settings, name, text, disabled, tip }: Props = $props()
</script>

{#if settings.value}
  <Checkbox
    checked={settings.value[name]}
    tip={tip ?? (hasText(`${text}_TT`) ? t(`${text}_TT`) : undefined)}
    {disabled}
    onchange={(on) => settings.change({ [name]: on })}
  >
    {t(text)}
  </Checkbox>
{/if}
