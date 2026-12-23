<!-- The log under the editors, with the edge that changes its height. -->
<script lang="ts">
  import { drag, t } from '$lib/kit'
  import { logShare, saveLogShare } from './layout'
  import LogWindow from './LogWindow.svelte'

  let share = $state(logShare())
  let box: HTMLElement
  let start = 0

  const whole = () => box.parentElement!.clientHeight || 1
  const set = (to: number) => (share = Math.min(Math.max(to, 0.1), 0.8))

  function key(event: KeyboardEvent) {
    const step = event.key === 'ArrowUp' ? 0.03 : event.key === 'ArrowDown' ? -0.03 : 0
    if (!step) return
    set(share + step)
    saveLogShare(share)
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<div class="drawer" style:height="{share * 100}%" bind:this={box}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="edge"
    role="separator"
    aria-orientation="horizontal"
    aria-label={t('SHELL_Log_Height')}
    aria-valuenow={Math.round(share * 100)}
    tabindex="0"
    onkeydown={key}
    {@attach drag({
      threshold: 1,
      cursor: 'row-resize',
      start: () => void (start = share),
      move: ({ dy }) => set(start - dy / whole()),
      end: () => saveLogShare(share),
      cancel: () => set(start),
    })}
  ></div>
  <LogWindow />
</div>

<style>
  .drawer {
    position: relative;
    display: flex;
    flex: none;
    flex-direction: column;
    border-top: 1px solid var(--kit-line);
  }

  .edge {
    position: absolute;
    top: -0.2rem;
    left: 0;
    right: 0;
    z-index: 2;
    height: 0.4rem;
    cursor: row-resize;
  }

  .edge:hover,
  .edge:focus-visible {
    outline: none;
    background: var(--kit-accent);
  }
</style>
