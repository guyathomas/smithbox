<!-- Whether assistants can reach the program, and what they have to be given for it. -->
<script lang="ts">
  import { callApp, platform, resource } from '$lib/api'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { OwnProps } from './definitions/define'

  let { settings }: OwnProps = $props()

  const server = resource(() => callApp('mcp/status'), { outdated: () => false })
  const status = $derived(server.value)

  // No event tells that the server has started or stopped
  $effect(() => {
    const timer = setInterval(() => server.loading || server.refresh(), 1000)
    return () => clearInterval(timer)
  })

  const copy = (text: string) => platform.writeClipboard(text).catch(report)

  /** For assistants that start a program. They all read this form. */
  const setup = (command: string) =>
    JSON.stringify({ mcpServers: { smithbox: { command, args: ['--port', String(settings.Mcp_Port)] } } }, undefined, 2)
</script>

{#if status}
  {const { running, url, error, bridge } = $derived(status)}
  <p class="kit-selectable" role="status">
    {#if running}
      {t('PREF_Mcp_Status_Running', url)}
    {:else}
      {(settings.Mcp_Enable_Server && error) || t('PREF_Mcp_Status_Stopped')}
    {/if}
  </p>
  <div>
    <Button onclick={() => copy(url)}>{t('PREF_Mcp_Copy_Url')}</Button>
    {#if bridge}<Button onclick={() => copy(setup(bridge))}>{t('PREF_Mcp_Copy_Stdio_Config')}</Button>{/if}
  </div>
{:else if server.error}
  <ErrorPanel error={server.error} compact />
{/if}

<style>
  p {
    margin: 0;
  }

  div {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
