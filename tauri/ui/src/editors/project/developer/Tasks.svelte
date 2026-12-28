<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { ErrorPanel, Progress, t } from '$lib/kit'

  const tasks = resource(() => callApp('task/list'), { outdated: () => false })
  const soap = resource(() => callApp('soapstone/status'), { outdated: () => false })
  const live = $derived(tasks.value?.filter((task) => task.state === 'Waiting' || task.state === 'Running') ?? [])
  $effect(() => {
    const timer = setInterval(() => {
      if (!tasks.loading) tasks.refresh()
      if (!soap.loading) soap.refresh()
    }, 1000)
    return () => clearInterval(timer)
  })
</script>

<strong>{t('DEV_Tool_Header_Task_Viewer')}</strong>
{#each live as task (task.id)}
  <Progress
    value={task.progress}
    label={'#' + task.id + ' · ' + (task.title || task.command)}
    message={task.message || task.command}
  />
{:else}
  <span>{t('DEV_No_Tasks')}</span>
{/each}
<strong>{t('DEV_Tool_Header_Soapstone_Server')}</strong>
{#if soap.value}
  <span>{soap.value.running ? t('DEV_Tool_Running_On_Port', soap.value.port) : t('DEV_Tool_Not_Running')}</span>
  {#if soap.value.error}<span class="kit-selectable">{soap.value.error}</span>{/if}
{/if}
{#if tasks.error || soap.error}<ErrorPanel error={tasks.error || soap.error} compact />{/if}
