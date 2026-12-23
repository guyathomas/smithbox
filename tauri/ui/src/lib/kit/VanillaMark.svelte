<!-- Text in the colour for what differs from the game's own data, or isn't in it. No icons, by the user's choice; off with
     Interface_Vanilla_Highlight, as in VanillaMarkers.cs. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { VanillaStatus } from '$lib/api'
  import { look, t } from './backend.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    status: VanillaStatus
    /** An editor's own setting. */
    enabled?: boolean
    children: Snippet
  }

  let { status, enabled = true, children }: Props = $props()

  const tips: Partial<Record<VanillaStatus, string>> = {
    Modified: 'EDITOR_Vanilla_Modified_TT',
    Added: 'EDITOR_Vanilla_Added_TT',
    NoVanilla: 'EDITOR_Vanilla_NoVanilla_TT',
  }
  const mark = $derived(look.Interface_Vanilla_Highlight && enabled ? tips[status] : undefined)
</script>

<span class="mark" data-vanilla={mark && status} {@attach tooltip(mark && t(mark))}>{@render children()}</span>

<style>
  [data-vanilla='Modified'] {
    color: var(--ImGui_Vanilla_Modified_Text);
  }

  [data-vanilla='Added'] {
    color: var(--ImGui_Vanilla_Added_Text);
  }
</style>
