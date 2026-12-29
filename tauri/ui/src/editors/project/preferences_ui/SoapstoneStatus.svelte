<script lang="ts">
  import { ApiError, callApp, resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, t } from '$lib/kit'
  import type { OwnProps } from './definitions/define'

  let {}: OwnProps = $props()

  const service = resource(() => callApp('soapstone/status'), { outdated: () => false })
  const status = $derived(service.value)
  let pending = $state(false)
  let failure = $state.raw<ApiError>()
  async function enable(on: boolean) {
    if (pending) return
    pending = true
    failure = undefined
    try {
      await callApp('soapstone/enable', on)
      service.refresh()
    } catch (reason) {
      failure = ApiError.from(reason)
    } finally {
      pending = false
    }
  }
  $effect(() => {
    const timer = setInterval(() => {
      if (!service.loading && !pending) service.refresh()
    }, 1000)
    return () => clearInterval(timer)
  })
</script>

{#if status}
  <Checkbox checked={status.enabled} disabled={pending} onchange={enable}>{t('PREF_Soapstone_Enable')}</Checkbox>
  <p class="kit-selectable" aria-live="polite">
    {#if status.enabled && status.error}
      {status.error}
    {:else if status.running && status.enabled}
      {t('PREF_Soapstone_Running', status.port)}
    {:else if status.enabled}
      {t('PREF_Soapstone_Starting')}
    {:else}
      {t('PREF_Soapstone_Stopped')}
    {/if}
  </p>
  {#if status.enabled && status.error}
    <div><Button disabled={pending} onclick={() => enable(true)}>{t('PREF_Soapstone_Retry')}</Button></div>
  {/if}
{/if}
{#if failure || service.error}
  <ErrorPanel error={failure ?? service.error!} compact onretry={service.refresh} />
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
