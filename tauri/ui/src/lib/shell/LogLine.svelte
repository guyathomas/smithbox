<!-- The newest line of a log in the menu bar, until it has faded, with the arrow that opens the log. -->
<script lang="ts">
  import { Icon, t, tooltip } from '$lib/kit'
  import { fileDictionaryWarning, log, type Entry, type LogName } from './log.svelte'
  import { settings, shell } from './state.svelte'

  let { name }: { name: LogName } = $props()

  const title = $derived(t(name === 'actions' ? 'LOG_Action_Log' : 'LOG_Error_Log'))
  // The setting counts frames, 60 a second. Below 0 the line stays
  const time = $derived(
    ((name === 'actions' ? settings.Logger_Action_Fade_Time : settings.Logger_Warning_Fade_Time) * 1000) / 60,
  )
  const last = $derived(
    name === 'warnings' && settings.Logger_Hide_File_Dictionary_Warnings
      ? log.warnings.findLast((entry) => !fileDictionaryWarning(entry))
      : log[name].at(-1),
  )
  let over = $state.raw<Entry>()

  $effect(() => {
    if (!last || time < 0) return
    const mine = last
    const timer = setTimeout(() => (over = mine), Math.max(0, mine.at + time - Date.now()))
    return () => clearTimeout(timer)
  })
  const shown = $derived(last && (time < 0 || over !== last) ? last : undefined)
  const open = $derived(shell.logOpen === name)
</script>

<button
  type="button"
  aria-expanded={open}
  aria-label={t('LOG_Toggle_Display', title)}
  onclick={() => (shell.logOpen = open ? undefined : name)}
  {@attach tooltip(t('LOG_Toggle_Display', title))}
>
  <Icon name={open ? 'CaretDown' : 'CaretRight'} />
</button>
<div class="line" aria-live="polite">
  {#if shown}
    {#key shown}
      <span
        class={['kit-cut', shown.level, { fades: settings.Logger_Enable_Color_Fade && time > 0 }]}
        style:animation-duration="{time}ms"
        {@attach tooltip(shown.text.length > 60 ? shown.text : undefined)}
      >
        {shown.text}{shown.count > 1 ? ` (x${shown.count})` : ''}
      </span>
    {/key}
  {/if}
</div>

<style>
  button {
    flex: none;
    margin: 0;
    padding: 0 0.4rem;
    border: 0;
    background: none;
    color: var(--kit-muted);
    font: inherit;
  }

  button:hover {
    color: var(--kit-text);
  }

  .line {
    display: flex;
    min-width: 0;
  }

  .Information,
  .Debug {
    color: var(--ImGui_Logger_Information_Color);
  }
  .Warning {
    color: var(--ImGui_Logger_Warning_Color);
  }
  .Error {
    color: var(--ImGui_Logger_Error_Color);
  }

  .fades {
    animation: fade linear forwards;
  }

  @keyframes fade {
    to {
      opacity: 0.6;
    }
  }
</style>
