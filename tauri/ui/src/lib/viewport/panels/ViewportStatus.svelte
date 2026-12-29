<script lang="ts">
  import { ApiError } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'

  interface Props {
    scene: { settings: LiveSettings; error: ApiError | undefined; reopen: () => void }
  }

  const { scene }: Props = $props()
  let failure = $state.raw<ApiError>()

  async function enable() {
    failure = undefined
    try {
      await scene.settings.change({ Viewport_Enable_Rendering: true })
    } catch (error) {
      failure = ApiError.from(error)
    }
  }
</script>

{#if scene.settings.value?.Viewport_Enable_Rendering === false}
  <EmptyState title={t('VIEWPORT_Editor_Rendering_Off')}>
    <Button onclick={enable}>{t('VIEWPORT_Menubar_Setting_Enable_Rendering')}</Button>
  </EmptyState>
  {#if failure}<ErrorPanel compact error={failure} />{/if}
{:else if scene.error}
  <ErrorPanel error={scene.error} onretry={scene.reopen} />
{:else}
  <EmptyState title={t('VIEWPORT_Editor_Loading')} />
{/if}
