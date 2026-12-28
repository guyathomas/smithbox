<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, t, type MenuItem } from '$lib/kit'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { BehaviorPicture } from '../../../bindings/ed-havok/viewport'
  import Quick from './Quick.svelte'
  import { invalidation, mount, useCharacter } from './session.svelte'

  const api = useProject()
  const scene = editorViewport<BehaviorPicture>({
    api,
    open: () => api.startTask('behavior/viewport/open', { view: 0 }).done,
    draw: (viewport, reload) => api.startTask('behavior/viewport/sync', { viewport, reload }).done,
    outdated: invalidation(api.id),
  })
  mount(api, scene)
  const viewer = useCharacter()
  const shown = $derived(scene.picture)
  function first(): MenuItem[] {
    return [
      { label: t('BHV_Viewport_Menu'), items: viewer.menu() },
      { label: t('MODEL_Editor_Viewport_Refresh'), icon: 'Refresh', onselect: scene.refresh },
    ]
  }
</script>

{#if scene.id === undefined}
  {#if scene.error}<ErrorPanel error={scene.error} onretry={scene.reopen} />
  {:else}<EmptyState title={t('VIEWPORT_Editor_Loading')} />{/if}
{:else}
  {#key scene.id}
    <Viewport viewport={scene.id} menus={{ first, settings: () => controlMenu('behavior') }} onended={scene.reopen}>
      {#snippet quick()}<Quick {viewer} />{/snippet}
      {#snippet lines()}
        {#if shown?.character}
          <p>
            {shown.character}{#if viewer.player?.current}
              · {viewer.player.current.animation}{/if}
          </p>
        {/if}
        {#if shown?.warning}<p class="warning">{shown.warning}</p>{/if}
      {/snippet}
      {#snippet children()}
        {#if scene.error}<ErrorPanel error={scene.error} compact onretry={scene.refresh} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}

<style>
  .warning {
    color: var(--kit-warning);
    overflow-wrap: anywhere;
    max-width: 25em;
  }
</style>
