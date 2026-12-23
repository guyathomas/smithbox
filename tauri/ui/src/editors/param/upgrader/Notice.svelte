<!-- In the menu bar while the project's params are older than the game's (`ParamUpgradeWarning`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { t, tooltip } from '$lib/kit'
  import { hasEnded } from './work.svelte'

  const api = useProject()

  const answer = resource(() => api.call('param/upgrade'), { outdated: (event) => hasEnded(event, api.id) })
  const upgrade = $derived(answer.value)
</script>

{#if upgrade?.isNeeded}
  {const text = $derived(t('PARAM_Upgrader_Version_Mismatch_Hint', upgrade.projectVersion, upgrade.gameVersion))}
  <span {@attach tooltip(text)}>{text}</span>
{/if}

<style>
  span {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
