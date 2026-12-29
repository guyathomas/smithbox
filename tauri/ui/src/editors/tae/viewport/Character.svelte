<script lang="ts">
  import { useProject } from '$lib/api'
  import { Combo, EmptyState, t } from '$lib/kit'
  import Equipment from '$lib/preview/Equipment.svelte'
  import { useTransport } from './transport.svelte'

  const api = useProject()
  const current = useTransport()
  const picture = $derived(current.active?.picture)
  const owners = async () => [
    { value: '', label: t('TAE_SourceWindow_List_Header') },
    ...(await api.call('tae/viewport/models', null)).map((model) => ({ value: String(model.id), label: model.name })),
  ]
</script>

{#if current.active && picture}
  {const active = $derived(current.active)}
  <div class="character">
    <Combo
      label={t('TAE_SourceWindow_List_Header')}
      value={String(picture.overrideId ?? '')}
      text={picture.model ?? t('TAE_SourceWindow_List_Header')}
      options={owners}
      onselect={(value) => active.choose({ kind: 'Model', source: value ? Number(value) : null })}
    />
    {#if picture.composite}
      <Equipment
        choices={picture.outfit}
        parts={picture.parts}
        onchange={(outfit) => active.choose({ kind: 'Clothes', outfit })}
      />
    {:else}
      <EmptyState title={t('PREVIEW_Equipment_No_Target')} />
    {/if}
  </div>
{:else}
  <EmptyState title={t('MODEL_MaskToggler_No_Model')} />
{/if}

<style>
  .character {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    overflow: auto;
    padding: 0.5rem;
    height: 100%;
    box-sizing: border-box;
  }
</style>
