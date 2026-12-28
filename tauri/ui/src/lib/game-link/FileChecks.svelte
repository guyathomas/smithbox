<!-- Results are a snapshot. A check neither saves the files nor contacts the game. -->
<script lang="ts" generics="Source extends string">
  import { onDestroy } from 'svelte'
  import { ApiError, type Task } from '$lib/api'
  import { Button, ErrorPanel, Progress, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { GameFileChecks } from '../../bindings/ed-text/tools'

  interface Props {
    sources: Source[]
    start: (source: Source) => Task<GameFileChecks>
    hint?: string
  }

  let { sources, start, hint }: Props = $props()
  let running = $state.raw<Task<GameFileChecks>>()
  let error = $state.raw<ApiError>()
  let result = $state.raw<GameFileChecks>()
  let last = $state<Source>()
  const errors = $derived(result?.files.filter((file) => file.error !== null).length ?? 0)

  function cancel() {
    const task = running
    running = undefined
    void task?.cancel().catch(report)
  }

  onDestroy(cancel)

  async function check(source: Source) {
    if (running) return
    result = error = undefined
    const task = start(source)
    running = task
    try {
      const response = await task.done
      if (running === task) {
        last = source
        result = response
      }
    } catch (reason) {
      const failure = ApiError.from(reason)
      if (running === task && failure.code !== 'Cancelled') error = failure
    } finally {
      if (running === task) running = undefined
    }
  }
</script>

<div class="checks">
  <p>{t('GAMELINK_Files_Hint')}</p>
  {#if hint}<p>{hint}</p>{/if}
  <div class="actions">
    {#each sources as source}
      <Button disabled={!!running} onclick={() => check(source)}>{t('GAMELINK_Files_' + source)}</Button>
    {/each}
  </div>
  {#if running}
    <Progress value={null} label={t('GAMELINK_Files_Working')} oncancel={cancel} />
  {:else if error}
    <ErrorPanel {error} compact />
  {:else if result && last}
    <div role="status">
      <b>{t('GAMELINK_Files_' + last)}</b>
      <p>{t('GAMELINK_Files_Snapshot', result.game, result.files.length, errors)}</p>
      {#if !result.supported}<p>{t('GAMELINK_Files_NoProfile')}</p>{/if}
    </div>
    {#each result.files as file}
      <div class="file">
        <strong>{file.name}</strong>
        <p class="path">{file.path}</p>
        <div class="details">
          {#if file.modified}<b>{t('GAMELINK_Files_Dirty')}</b>{/if}
          {#if file.bytes !== null}<span>{t('GAMELINK_Files_Size', file.bytes)}</span>{/if}
          {#if file.range}<span>{t('GAMELINK_Files_Range', ...file.range)}</span>{/if}
          {#if file.error}<span class="problem">{file.error}</span>{/if}
        </div>
      </div>
    {:else}
      <p>{t('GAMELINK_Files_NoFiles')}</p>
    {/each}
  {/if}
</div>

<style>
  .checks {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--kit-gap);
    overflow-wrap: anywhere;
  }

  .file {
    border-top: 1px solid var(--kit-line);
    padding-top: var(--kit-gap);
  }

  p {
    margin: 0;
  }

  .path {
    opacity: 0.78;
  }

  .problem {
    color: var(--kit-error);
  }

  .actions,
  .details {
    display: flex;
    flex-wrap: wrap;
    gap: var(--kit-gap);
  }
</style>
