<!-- Loads the world of the running game again, where the game can. How it went stays below the buttons. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import { useGameLink } from './link'

  interface Props {
    /** Also offers to quit to the title screen, in games that can. */
    quitOut?: boolean
  }

  let { quitOut = false }: Props = $props()

  const api = useProject()
  const link = useGameLink()
  const info = $derived(link.value)
  const quits = $derived(quitOut && !!info?.offersQuitOut)

  const running = $derived.by(() => {
    if (!info?.activity) return ''
    if (info.activity === 'ReloadingWorld') return t('GAMELINK_World_Running')
    if (info.activity === 'QuittingOut') return t('GAMELINK_QuitOut_Running')
    return t('MAP_WorldReloader_Busy')
  })

  /** From the press on. The state follows a moment later. */
  let started = $state(false)
  let error = $state.raw<unknown>()
  const disabled = $derived(info?.available ? running || started : (info?.message ?? true))

  /** What goes wrong in the game is in the state. Only a refusal comes from the task. */
  async function run(task: 'game-link/reload-world' | 'game-link/quit-out') {
    error = undefined
    started = true
    try {
      await api.startTask(task).done
    } catch (reason) {
      error = reason
    } finally {
      started = false
    }
  }
</script>

{#if info && (info.offersWorldReload || quits)}
  <div class="actions">
    {#if info.offersWorldReload && !info.worldReloadSaves}
      <p class="warning">{t('GAMELINK_World_No_Save_Warning')}</p>
    {/if}
    <div class="buttons">
      {#if info.offersWorldReload}
        <Button
          {disabled}
          tip={t(info.worldReloadSaves ? 'GAMELINK_World_Reload_TT' : 'GAMELINK_World_Reload_No_Save_TT')}
          onclick={() => run('game-link/reload-world')}
        >
          {t('GAMELINK_World_Reload')}
        </Button>
      {/if}
      {#if quits}
        <Button {disabled} tip={t('GAMELINK_QuitOut_TT')} onclick={() => run('game-link/quit-out')}>
          {t('GAMELINK_QuitOut')}
        </Button>
      {/if}
    </div>
    <div class="outcome kit-selectable" role="status">
      {#if running}<p>{running}</p>{/if}
      {#if info.lastWorldReload}<p>{info.lastWorldReload}</p>{/if}
      {#if quits && info.lastQuitOut}<p>{info.lastQuitOut}</p>{/if}
    </div>
    {#if error}<ErrorPanel compact {error} />{/if}
  </div>
{:else if link.error && !info}
  <ErrorPanel compact error={link.error} />
{/if}

<style>
  .actions,
  .outcome {
    display: flex;
    flex-direction: column;
    gap: var(--kit-gap);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--kit-gap);
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .outcome:empty {
    display: none;
  }
</style>
