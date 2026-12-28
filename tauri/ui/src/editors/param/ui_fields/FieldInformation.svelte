<!-- A single field's information is read when the submenu opens. -->
<script lang="ts">
  import { resource, type ProjectApi } from '$lib/api'
  import { ErrorPanel, t } from '$lib/kit'

  let { api, row, path, onName }: { api: ProjectApi; row: number; path: string; onName: boolean } = $props()
  const answer = resource(() => api.call('param/fields/information', { row, path }))
  const info = $derived(answer.value)
  const attributes = $derived(info?.attributes)
</script>

{#if answer.error}
  <ErrorPanel error={answer.error} compact />
{:else if info}
  {#if onName}
    {#if attributes}<p class="name">{info.name}</p>{/if}
    {#if info.description}<p>{info.description}</p>{/if}
  {:else if attributes}
    <p>
      {#if attributes.bits}
        {t('PARAM_FieldInformation_Bits', info.name, attributes.bits)}
      {:else if attributes.length}
        {t('PARAM_FieldInformation_Length', attributes.kind, attributes.length)}
      {:else}
        {attributes.kind}
      {/if}
    </p>
    {#if attributes.range}<p>{t('PARAM_FieldInformation_Range', ...attributes.range)}</p>{/if}
  {/if}
{:else}
  <p>{t('KIT_Loading')}</p>
{/if}

<style>
  p {
    max-width: min(24rem, 70vw);
    margin: 0.25rem 0.45rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .name {
    font-weight: 600;
  }
</style>
