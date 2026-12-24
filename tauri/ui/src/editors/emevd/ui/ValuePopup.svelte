<!-- The box over a value of a block that was clicked (`DrawArgPopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ProjectApi } from '$lib/api'
  import { Popup, t, type Anchor } from '$lib/kit'
  import type { EmevdCatalog } from '../../../bindings/ed-emevd/emevd_core'
  import ArgFields from './ArgFields.svelte'
  import { panelOutdated } from './shared.svelte'

  interface Props {
    api: ProjectApi
    view: number
    line: number
    offset: number
    anchor: Anchor
    /** The argument of the MustSub event that this one of the call sets. */
    sets?: string
    catalog: EmevdCatalog | undefined
    onclose: () => void
  }

  let { api, view, line, offset, anchor, sets, catalog, onclose }: Props = $props()

  let open = $state(true)
  const answer = resource(() => api.call('emevd/line', { line }), {
    outdated: panelOutdated(
      untrack(() => api.id),
      () => view,
    ),
  })
  const shown = $derived(answer.value)
  const arg = $derived(shown?.args.find((arg) => arg.offset === offset))
  // The line can be gone, by Undo
  $effect(() => {
    if (answer.error || (shown && !arg)) onclose()
  })
</script>

{#if shown && arg}
  <Popup bind:open {anchor} {onclose} role="dialog" aria-label={arg.name}>
    <div class="box">
      <div>
        {arg.name}
        <span class="muted">{arg.type} +{arg.offset.toString(16).toUpperCase().padStart(2, '0')}</span>
      </div>
      {#if sets !== undefined}<div class="muted">{t('EMEVD_Script_Inline_Sets', sets)}</div>{/if}
      {#if shown.kind === 'Skip' || shown.kind === 'Goto'}
        <div class="warning">{t('EMEVD_Edit_Flow_Arg_Warning')}</div>
      {/if}
      <ArgFields {api} {view} line={shown} {arg} {catalog} />
    </div>
  </Popup>
{/if}

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 22rem;
    padding: 0.5rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
