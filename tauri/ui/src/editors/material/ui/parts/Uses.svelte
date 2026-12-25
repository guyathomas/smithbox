<!-- What the shader uses a param or texture for. -->
<script lang="ts">
  import { t, tooltip } from '$lib/kit'
  import type { PartProps } from '$lib/props'

  const { data }: PartProps = $props()
  const uses = $derived(data as { text: string; all: string[] })
</script>

<span {@attach tooltip({ text: t('MAT_Properties_Uses_TT', uses.all.join('\n')), wide: true })}>{uses.text}</span>

<style>
  span {
    color: var(--kit-muted);
  }
</style>
