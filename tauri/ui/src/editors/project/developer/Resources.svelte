<script lang="ts">
  import { resource, type ProjectApi } from '$lib/api'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import { report } from '$lib/shell'

  let { api }: { api: ProjectApi } = $props()
  const limit = 40
  let meshes = $state(0)
  let textures = $state(0)
  const answer = resource(() => api.call('developer/resources', { meshes, textures, limit }), { outdated: () => false })
  const data = $derived(answer.value)
  $effect(() => {
    const timer = setInterval(() => {
      if (!answer.loading) answer.refresh()
    }, 1500)
    return () => clearInterval(timer)
  })

  async function clear() {
    await api.call('developer/resources/clear')
    meshes = textures = 0
    answer.refresh()
  }
</script>

{#if answer.error}<ErrorPanel error={answer.error} compact />{/if}
{#if data}
  <div class="head">
    <strong>{t('DEV_Tool_Header_Load_Consumption')}</strong>
    <Button onclick={() => void clear().catch(report)}>{t('DEV_Tool_Action_Clear_Tracked_Consumption')}</Button>
  </div>
  {#if data.active}
    <span>{t('DEV_Load_Memory', data.reserved.toLocaleString(), data.peak.toLocaleString())}</span>
    {#if data.loading}<code>{data.session} {data.current}</code>{/if}
  {/if}
  <div class="columns">
    {#each ['meshes', 'textures'] as key}
      {const mesh = $derived(key === 'meshes')}
      {const group = $derived(mesh ? data.meshes : data.textures)}
      {const offset = $derived(mesh ? meshes : textures)}
      <div class="column">
        <strong>
          {t(mesh ? 'DEV_Tool_Header_Mesh_Load_Instances' : 'DEV_Tool_Header_Texture_Load_Instances')} · {group.count}
        </strong>
        <span>
          {t(mesh ? 'DEV_Tool_Mesh_Consumption_B' : 'DEV_Tool_Texture_Consumption_B', group.bytes.toLocaleString())}
        </span>
        {#if group.count > limit || offset}
          <div class="head">
            <Button disabled={!offset} onclick={() => (mesh ? (meshes -= limit) : (textures -= limit))}>
              {t('DEV_Previous')}
            </Button>
            <Button
              disabled={offset + limit >= group.count}
              onclick={() => (mesh ? (meshes += limit) : (textures += limit))}
            >
              {t('DEV_Next')}
            </Button>
          </div>
        {/if}
        <div class="names kit-selectable">
          {#each group.names as name}<code>{name}</code>{/each}
        </div>
      </div>
    {/each}
  </div>
{/if}

<style>
  .head {
    display: flex;
    gap: var(--kit-gap);
    align-items: center;
    flex-wrap: wrap;
  }
  .columns {
    display: grid;
    gap: 1rem;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .names {
    max-height: 21rem;
    overflow: auto;
  }
  code {
    display: block;
    overflow-wrap: anywhere;
  }
</style>
