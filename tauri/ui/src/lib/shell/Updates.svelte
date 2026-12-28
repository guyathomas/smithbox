<script lang="ts">
  import { onMount } from 'svelte'
  import { ApiError, platform, startAppTask, type Task } from '$lib/api'
  import { Button, Dialog, ErrorPanel, t } from '$lib/kit'
  import type { Check } from '../../bindings/sb-release/updater'

  let { open = $bindable(true) }: { open?: boolean } = $props()
  let result = $state.raw<Check>()
  let error = $state.raw<ApiError>()
  let active = $state.raw<Task<unknown>>()
  let progress = $state(0)
  let installed = $state<string>()
  let cancelled = $state(false)
  const l = (key: string, ...args: unknown[]) => t('SHELL_Release_' + key, ...args)
  const release = 'https://github.com/vawser/Smithbox/releases/latest'

  async function request<T>(task: Task<T>, done: (value: T) => void) {
    active = task
    error = undefined
    cancelled = false
    try {
      const value = await task.done
      if (active === task) done(value)
    } catch (e) {
      if (active !== task) return
      const failure = ApiError.from(e)
      if (failure.code === 'Cancelled') cancelled = true
      else error = failure
    } finally {
      if (active === task) active = undefined
    }
  }
  function check() {
    if (active) return
    result = undefined
    void request(startAppTask('release/check'), (data) => (result = data))
  }
  function install() {
    if (active || !result?.offer) return
    progress = 0
    void request(
      startAppTask(
        'release/install',
        { offer: result.offer, prompt: l('Pick') },
        {
          onprogress: (info) => (progress = info.progress ?? 0),
        },
      ),
      (path) => {
        if (path) installed = path
      },
    )
  }
  function report(reason: unknown) {
    error = ApiError.from(reason)
  }

  onMount(() => {
    check()
    return () => {
      const task = active
      active = undefined
      if (task) void task.cancel().catch(() => {})
    }
  })
</script>

<Dialog bind:open title={l('Title')} width={35}>
  <div class="content">
    {#if error}<ErrorPanel compact {error} />{/if}
    {#if cancelled}<p role="status">{l('Cancelled')}</p>{/if}
    {#if result && installed}
      <strong>{l('Installed', result.latest)}</strong>
      <code>{installed}</code>
      <p>{l('After')}</p>
      <div>
        <Button primary onclick={() => installed && platform.openFolder(installed).catch(report)}>{l('Open')}</Button>
      </div>
    {:else if result}
      {#if result.status === 'Current'}
        <p>{l('Current', result.current)}</p>
      {:else if result.status === 'Unavailable'}
        <p>{l('Unavailable', result.latest)}</p>
      {:else if result.status === 'NoChecksum'}
        <p>{l('NoChecksum', result.file)}</p>
      {:else if result.offer}
        <strong>{l('Available', result.latest, result.current)}</strong>
        <div>{l('Package', result.file, (result.bytes / 1048576).toFixed(1))}</div>
        <details><summary>{l('Checksum')}</summary><code>{result.offer.checksum}</code></details>
        {#if active}
          <span role="status">{l(progress < 0.65 ? 'Installing' : 'Extracting')}</span>
          <progress max="1" value={progress}></progress>
          <div><Button onclick={() => active?.cancel().catch(report)}>{l('Cancel')}</Button></div>
        {:else}
          <p>{l('Hint')}</p>
          <div><Button primary onclick={install}>{l('Install')}</Button></div>
        {/if}
      {/if}
    {:else if active}
      <span role="status">{l('Checking')}</span>
    {/if}
  </div>
  {#snippet buttons()}
    <Button onclick={() => platform.openLink(release).catch(report)}>{l('Releases')}</Button>
    {#if !installed && !active}<Button onclick={check}>{l('Retry')}</Button>{/if}
  {/snippet}
</Dialog>

<style>
  .content {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
    line-height: 1.45;
  }
  code {
    font-family: var(--kit-mono);
    user-select: text;
  }
  summary {
    cursor: pointer;
  }
  progress {
    width: 100%;
  }
</style>
