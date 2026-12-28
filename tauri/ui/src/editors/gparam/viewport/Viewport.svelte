<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { LightingPicture } from '../../../bindings/ed-gparam/viewport'
  import { finish, invalidation, mount, usePreview } from './session.svelte'

  const api = useProject()
  const view = useView()
  const scene = editorViewport<LightingPicture>({
    api,
    open: () => api.startTask('gparam/viewport/open', { view: view.view }).done,
    draw: (viewport, reload) =>
      api.startTask('gparam/viewport/sync', { viewport, reload }).done.finally(finish(viewport)),
    outdated: invalidation(api.id, () => view.view),
  })
  mount(scene)
  const preview = usePreview()
  const shown = $derived(scene.picture)
  function first(): MenuItem[] {
    return [
      { label: t('GPARAM_Viewport_Cog_Header'), items: preview.menu() },
      { label: t('MODEL_Editor_Viewport_Refresh'), icon: 'Refresh', onselect: scene.refresh },
    ]
  }
</script>

{#if scene.id === undefined}
  {#if scene.error}<ErrorPanel error={scene.error} onretry={scene.reopen} />
  {:else}<EmptyState title={t('VIEWPORT_Editor_Loading')} />{/if}
{:else}
  {#key scene.id}
    <Viewport viewport={scene.id} menus={{ first, settings: () => controlMenu('gparam') }} onended={scene.reopen}>
      {#snippet quick()}
        {#each preview.quick() as action (action.label)}
          <IconButton
            plain
            icon={action.icon!}
            label={action.label}
            tip={action.tip}
            disabled={!!action.disabled}
            onclick={action.onselect}
          />
        {/each}
        <IconButton
          plain
          label={t('GPARAM_ToolWindow_View_Toggle_ViewportPreview')}
          icon="MapSigns"
          onclick={preview.panel}
        />
      {/snippet}
      {#snippet lines()}
        {#if preview.loading}
          <p>{t('GPARAM_ViewportPreview_Status_Loading', preview.loading)}</p>
        {:else if shown?.map}
          <p>
            {shown.map}{#if shown.file}
              · {shown.file}{/if} · {t('GPARAM_ViewportPreview_Lit_At', shown.hours.toFixed(2))}
          </p>
        {:else if shown}<p>{t('GPARAM_ViewportPreview_Status_None')}</p>{/if}
      {/snippet}
      {#snippet children()}
        {#if scene.error}<ErrorPanel error={scene.error} compact onretry={scene.refresh} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}
