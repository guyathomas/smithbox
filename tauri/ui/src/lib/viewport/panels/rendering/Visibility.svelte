<!-- The three display preferences are shared across tabs and across viewports. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Button, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { report } from '$lib/shell'
  import { render } from './controls'

  interface Props {
    settings: LiveSettings
    section: 'Status' | 'Resolved_Values' | 'Debug'
    active?: boolean
    children: Snippet
  }

  let { settings, section, active = false, children }: Props = $props()
  const key = $derived(`Viewport_Rendering_Show_${section}` as const)
  const title = $derived(render('Section_' + section))
  const shown = $derived(!!settings.value?.[key])
</script>

<div class="header">
  <Button
    plain
    icon={shown ? 'Eye' : 'EyeSlash'}
    tip={t(title + '_TT')}
    aria-pressed={shown}
    onclick={() => settings.change({ [key]: !shown }).catch(report)}
  >
    {t(title)}
  </Button>
</div>
<!-- Keep the active debug selector accessible without changing the user's preference. -->
{#if shown || active}
  {@render children()}
{/if}

<style>
  .header {
    border-bottom: 1px solid var(--kit-line);
  }
</style>
