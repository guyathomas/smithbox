<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, Tabs, t } from '$lib/kit'
  import Equipment from '$lib/preview/Equipment.svelte'
  import Masks from '$lib/preview/Masks.svelte'
  import { useView } from '$lib/shell'
  import { isOf } from '../ui/shared.svelte'

  const api = useProject()
  const view = useView()
  const subject = resource(() => api.call('model/preview/subject', view.view), {
    outdated: (event) =>
      isOf(event, api.id, view.view) ||
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'settings-changed' && (!event.keys.length || event.keys.includes('ModelEditor_ModelLoad_Parts'))),
  })
  const tabs = $derived([
    { id: 'equipment', label: t('MODEL_CharacterPreview_Tab_Equipment') },
    { id: 'masks', label: t('MODEL_MaskToggler_Header') },
  ])
  let selected = $state('equipment')
</script>

{#if subject.error}
  <ErrorPanel error={subject.error} onretry={subject.refresh} />
{:else}
  <Tabs {tabs} bind:selected label={t('MODEL_CharacterPreview_Header')}>
    {#snippet children(tab)}
      <div class="page">
        {#if subject.value}
          {const target = $derived(subject.value)}
          {#key target.doc}
            {#if tab === 'masks'}
              <Masks
                model={target.name}
                selected={target.masks}
                onchange={(choice) => api.call('model/preview/masks', { view: view.view, doc: target.doc, choice })}
              />
            {:else if target.composite}
              <Equipment
                choices={target.choices}
                parts={target.parts}
                onchange={(choices) => api.call('model/preview/dress', { view: view.view, doc: target.doc, choices })}
              />
            {:else}
              <EmptyState title={t('PREVIEW_Equipment_No_Target')} />
            {/if}
          {/key}
        {:else if subject.value === null}
          <EmptyState title={t(tab === 'masks' ? 'MODEL_MaskToggler_No_Model' : 'PREVIEW_Equipment_No_Target')} />
        {/if}
      </div>
    {/snippet}
  </Tabs>
{/if}

<style>
  .page {
    box-sizing: border-box;
    padding: 0.5rem;
    overflow: auto;
    height: 100%;
  }
</style>
