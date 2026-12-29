<!-- What the game will have trouble with in the files that were saved, and the files that were held back for it. It opens by
     itself when a save finds something new. -->
<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, t, tooltip, VirtualList } from '$lib/kit'
  import { asksAboutHeld, FloatingWindow, report } from '$lib/shell'
  import type { GameReadDecision, GameReadSaves } from '../../../bindings/sb-gameread/guard'
  import { gameFileCheck, known } from './state.svelte'

  const api = useProject()
  const saves = resource(() => api.call('game-read/saves'))
  /** What the last decision led to, which may be there before the event about it. */
  let decided = $state.raw<GameReadSaves>()
  const found = $derived(decided && decided.version >= (saves.value?.version ?? 0) ? decided : saves.value)
  /** The files that are being dropped or written. They are shown until that is done: before, they only seem to be saved. */
  let deciding = $state.raw<GameReadSaves>()
  const shown = $derived(deciding ?? found)
  const held = $derived(shown?.held ?? [])

  let box = $state<ReturnType<typeof FloatingWindow>>()
  /** The last call for attention that was followed. The answer may still have it when the user has closed the window. */
  let noticed = 0

  $effect(() => {
    if (!found) return
    const attention = found.attention ?? 0
    // After the page was loaded again, files may wait that the user has seen before
    const isWaiting = !known.has(api.id) && found.held.length > 0
    known.add(api.id)
    if (attention <= noticed && !isWaiting) return
    untrack(() => {
      gameFileCheck.open = true
      box?.toFront()
    })
    if (attention <= noticed) return
    noticed = attention
    api.call('game-read/noticed', attention).catch(report)
  })

  // A save left files out. None is held any more when the user has decided before the save was over
  async function askAboutHeld() {
    const { held } = await api.call('game-read/saves')
    if (!held.length) return true
    // The event about them may still be on its way
    saves.refresh()
    gameFileCheck.open = true
    await tick()
    return box !== undefined && !saves.error
  }
  $effect(() => asksAboutHeld(api.id, askAboutHeld))

  /** Closes the window, unless there is something new or still to decide. */
  async function decide(run: (decision: GameReadDecision) => Promise<GameReadSaves>) {
    if (!found || deciding) return
    const [files, review, before, hadFocus] = [held, found.review, noticed, box?.hasFocus()]
    deciding = found
    try {
      decided = await run(review === undefined ? files : { files, review })
      if (!decided.held.length && !decided.approved?.length && decided.attention === null && noticed === before) {
        box?.close()
      }
    } catch (error) {
      decided = undefined
      saves.refresh()
      report(error)
    } finally {
      deciding = undefined
    }
    await tick()
    // The button that was pressed may be gone
    if (hadFocus && document.activeElement === document.body) box?.focus()
  }

  const drop = () => decide((files) => api.call('game-read/drop-held', files))
  const saveAnyway = () => decide((files) => api.startTask('game-read/save-held', files).done)
</script>

{#snippet header(key: string)}
  <h3><span {@attach tooltip(t(`${key}_TT`))}>{t(key)}</span></h3>
{/snippet}

{#if gameFileCheck.open && found?.isChecked}
  <FloatingWindow
    bind:this={box}
    bind:place={gameFileCheck.place}
    title={t('PROJECT_GameRead_Window_Title')}
    onclose={() => (gameFileCheck.open = false)}
  >
    <p>{t('PROJECT_GameRead_Hint')}</p>

    {@render header('PROJECT_GameRead_Summary_Header')}
    {#if held.length}
      <p class="held warning kit-selectable" role="alert">{t('PROJECT_GameRead_Summary_Held', held.join(', '))}</p>
      {#if shown?.companions?.length}
        <p class="kit-selectable">{t('PROJECT_GameRead_Companions', shown.companions.join(', '))}</p>
      {/if}
      {#if shown?.retry?.length}
        <p class="kit-selectable">{t('PROJECT_GameRead_Retry', shown.retry.join(', '))}</p>
      {/if}
    {:else if found.count}
      <p>{t('PROJECT_GameRead_Summary_Saved', found.count)}</p>
    {:else if !shown?.approved?.length}
      <p>{t('PROJECT_GameRead_Summary_None')}</p>
    {/if}
    {#if shown?.approved?.length}
      <p class="warning kit-selectable" role="status">{t('PROJECT_GameRead_Approved', shown.approved.join(', '))}</p>
    {/if}

    {@render header('PROJECT_GameRead_Actions_Header')}
    <div class="actions">
      {#if held.length}
        <Button disabled={!!deciding} tip={t('PROJECT_GameRead_Dont_Save_TT')} onclick={drop}>
          {t('PROJECT_GameRead_Dont_Save')}
        </Button>
        {#if shown?.retry?.length}
          <Button disabled={!!deciding} tip={t('PROJECT_GameRead_Approve_TT')} onclick={saveAnyway}>
            {t(shown.retry.length === held.length ? 'PROJECT_GameRead_Approve' : 'PROJECT_GameRead_Approve_Others')}
          </Button>
        {:else}
          <Button disabled={!!deciding} tip={t('PROJECT_GameRead_Save_Anyway_TT')} onclick={saveAnyway}>
            {t('PROJECT_GameRead_Save_Anyway')}
          </Button>
        {/if}
      {:else}
        <Button tip={t('PROJECT_GameRead_Close_TT')} onclick={() => box?.close()}>{t('PROJECT_GameRead_Close')}</Button>
      {/if}
    </div>

    {#if found.count}
      {@render header('PROJECT_GameRead_List_Header')}
      <div>
        <Checkbox
          checked={gameFileCheck.showNotes}
          tip={t('PROJECT_GameRead_Show_Notes_TT')}
          onchange={(checked) => (gameFileCheck.showNotes = checked)}
        >
          {t('PROJECT_GameRead_Show_Notes')}
        </Checkbox>
      </div>
      <div class="findings">
        <div class="columns" aria-hidden="true">
          <span class="effect kit-cut">{t('PROJECT_GameRead_Column_Effect')}</span>
          <span class="file kit-cut">{t('PROJECT_GameRead_Column_File')}</span>
          <span class="problem kit-cut">{t('PROJECT_GameRead_Column_Problem')}</span>
        </div>
        <VirtualList
          source="game-read/findings"
          args={{ showNotes: gameFileCheck.showNotes }}
          label={t('PROJECT_GameRead_List_Header')}
          selectable={false}
        >
          {#snippet row({ cells: [file, problem, severity, wholeFile, explained] })}
            {const effect = $derived(`PROJECT_GameRead_Severity_${severity}`)}
            <span
              class={['effect kit-cut', { warning: severity === 'Fatal', note: severity === 'Notice' }]}
              {@attach tooltip(t(`${effect}_TT`))}
            >
              {t(effect)}
            </span>
            <span class="file kit-cut" {@attach tooltip(wholeFile)}>{file}</span>
            <!-- One line, as the rows have one height -->
            <span class="problem kit-cut" {@attach tooltip({ text: explained ?? '', wide: true })}>{problem}</span>
          {/snippet}
        </VirtualList>
      </div>
    {/if}
  </FloatingWindow>
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  h3 {
    margin: 0.8rem 0 0.4rem;
    padding-bottom: 0.2rem;
    border-bottom: 1px solid var(--kit-line);
    font-size: inherit;
  }

  .held {
    flex: none;
    max-height: 5.5rem;
    overflow: auto;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .note {
    color: var(--kit-muted);
  }

  .actions {
    display: flex;
    flex: none;
    gap: 0.4rem;
  }

  .findings {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 8rem;
    margin-top: 0.3rem;
    border: 1px solid var(--kit-line);
  }

  /* Over the cells, beside which there is always room for the scroll bar */
  .columns {
    display: flex;
    flex: none;
    gap: 0.5rem;
    padding: 0.2rem 1.2rem 0.2rem 0.4rem;
    border-bottom: 1px solid var(--kit-line);
    font-weight: 600;
  }

  .findings :global(.kit-list) {
    scrollbar-gutter: stable;
  }

  .effect {
    flex: none;
    width: 7rem;
  }

  .file {
    flex: 1 1 0;
  }

  .problem {
    flex: 2.5 1 0;
  }
</style>
