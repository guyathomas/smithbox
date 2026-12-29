<!-- Both logs, under the editors. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { platform } from '$lib/api'
  import { Button, IconButton, Rows, t, Tabs } from '$lib/kit'
  import { clearLog, fileDictionaryWarning, lineText, log, type LogName } from './log.svelte'
  import { report } from './report'
  import { settings, shell } from './state.svelte'

  const name = $derived<LogName>(shell.logOpen ?? 'actions')
  const entries = $derived(
    name === 'warnings' && settings.Logger_Hide_File_Dictionary_Warnings
      ? log.warnings.filter((entry) => !fileDictionaryWarning(entry))
      : log[name],
  )
  let picked = $state<number>()
  const detail = $derived(entries.find((entry) => entry.key === picked))

  let rows = $state<Rows>()
  let element = $state<HTMLDivElement>()
  /** It follows new lines unless the user has scrolled up. */
  let follows = true

  $effect(() => {
    void [name, entries.length]
    if (!rows) return
    // After the list has its new height
    void tick().then(() => follows && element && (element.scrollTop = element.scrollHeight))
  })

  const copy = () => {
    const text = entries.map((entry) => lineText(entry, settings.Logger_Enable_Scope_Logging)).join('\n')
    platform.writeClipboard(text).catch(report)
  }

  function choose(event: MouseEvent) {
    const key = (event.target as Element).closest<HTMLElement>('[data-line]')?.dataset.line
    if (key !== undefined) picked = Number(key) === picked ? undefined : Number(key)
  }

  function move(event: KeyboardEvent) {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (!step || !entries.length) return
    const at = entries.findIndex((entry) => entry.key === picked)
    const next = at < 0 ? entries.length - 1 : Math.min(Math.max(at + step, 0), entries.length - 1)
    picked = entries[next]!.key
    rows?.scrollTo(next)
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<section class="log" aria-label={t(name === 'actions' ? 'LOG_Action_Log' : 'LOG_Error_Log')}>
  <Tabs
    label={t('SHELL_Logs')}
    tabs={[
      { id: 'actions', label: t('LOG_Action_Log') },
      { id: 'warnings', label: t('LOG_Error_Log') },
    ]}
    selected={name}
    onselect={(id) => {
      shell.logOpen = id as LogName
      picked = undefined
      follows = true
    }}
  >
    {#snippet end()}
      <span class="buttons">
        <Button plain tip={t('LOG_Clear_Log_TT')} onclick={() => clearLog(name)}>{t('LOG_Clear_Log')}</Button>
        <Button plain tip={t('LOG_Copy_To_Clipboard_TT')} onclick={copy}>{t('LOG_Copy_To_Clipboard')}</Button>
        <IconButton plain icon="Times" label={t('KIT_Close')} onclick={() => (shell.logOpen = undefined)} />
      </span>
    {/snippet}
  </Tabs>
  <Rows
    bind:this={rows}
    bind:element
    class="log-rows"
    count={entries.length}
    key={(index) => entries[index]!.key}
    rowHeight={1.4}
    tabindex={0}
    role="log"
    onclick={choose}
    onkeydown={move}
    onscrollcapture={() => element && (follows = element.scrollHeight - element.scrollTop - element.clientHeight < 8)}
  >
    {#snippet row(index)}
      {const entry = $derived(entries[index])}
      {#if entry}
        <div class={['line', entry.level, { picked: entry.key === picked }]} data-line={entry.key}>
          <span class="time">{entry.time}</span>
          {#if settings.Logger_Enable_Scope_Logging && entry.source}<span class="time">{entry.source}</span>{/if}
          <span class="kit-cut">{entry.text}</span>
          {#if entry.count > 1}<span class="time">x{entry.count}</span>{/if}
        </div>
      {/if}
    {/snippet}
  </Rows>
  {#if detail}
    <pre class="kit-selectable">{lineText(detail, true)}</pre>
  {/if}
</section>

<style>
  .log {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--ImGui_ChildBg);
  }

  .log > :global(.tabs) {
    flex: none;
  }

  .log > :global(.log-rows) {
    flex: 1;
  }

  .buttons {
    display: flex;
    align-items: center;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    height: 100%;
    padding: 0 0.6rem;
  }

  .line:hover {
    background: color-mix(in srgb, var(--ImGui_Selection_Hover) 40%, transparent);
  }

  .picked {
    background: var(--ImGui_Selection);
  }

  .time {
    flex: none;
    color: var(--kit-muted);
    font-variant-numeric: tabular-nums;
  }

  .Warning {
    color: var(--ImGui_Logger_Warning_Color);
  }
  .Error {
    color: var(--ImGui_Logger_Error_Color);
  }

  pre {
    flex: none;
    max-height: 45%;
    margin: 0;
    padding: 0.5rem 0.6rem;
    overflow: auto;
    border-top: 1px solid var(--kit-line);
    font: var(--kit-small) / 1.4 var(--kit-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
