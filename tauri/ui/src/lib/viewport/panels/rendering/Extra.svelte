<!-- A part that is seldom needed. Its eye hides it in all sections, and the settings keep that. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Section } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { text } from './about'

  interface Props {
    settings: LiveSettings
    kind: 'Status' | 'Resolved_Values' | 'Debug'
    /** Shown in any case. */
    isOn?: boolean
    children: Snippet
  }

  const { settings, kind, isOn = false, children }: Props = $props()

  const name = $derived(`Viewport_Rendering_Show_${kind}` as const)
</script>

{#if settings.value}
  <Section
    title={text(`Section_${kind}`)}
    tip={text(`Section_${kind}_TT`)}
    bind:open={() => settings.value?.[name] ?? false, (open) => void settings.change({ [name]: open })}
  >
    {#if isOn || settings.value[name]}{@render children()}{/if}
  </Section>
{/if}
