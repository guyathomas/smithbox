<!-- The fields of what is selected in the model (`ModelPropertyView.cs`). -->
<script lang="ts">
  import { resource, type PropertyRow } from '$lib/api'
  import { EmptyState, ErrorPanel, Icon, Select, t, tooltip, type MenuItem } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate } from '$lib/shell'
  import Header from './Header.svelte'
  import MaterialPreview from './MaterialPreview.svelte'
  import { item, propertiesCog } from './menus'
  import { copyText, isOf, run, useModels, useSettings, type FieldType } from './shared.svelte'

  const { api, view } = useModels()
  const settings = useSettings()
  const title = $derived(t('MODEL_Window_Properties'))
  const answer = resource(() => api.call('model/properties/info', { view: view.view }), {
    outdated: (event, value) =>
      isOf(event, api.id, view.view) ||
      (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => value?.docs.includes(doc))),
  })
  const info = $derived(answer.value)
  const edge = $derived(info?.edge)
  const target = $derived(
    info?.objects.length ? { source: 'model/objects', objects: info.objects, view: view.view } : null,
  )

  // A search opens what it finds. What the user opened before is there again after it
  let open = $state<string[]>([])
  let openFound = $state<string[]>([])
  const isSearched = $derived(!!info?.search.trim())
  async function search(text: string, exact: boolean) {
    openFound = []
    await api.call('model/properties/search', { view: view.view, text, exact })
  }

  function menu(row: PropertyRow): MenuItem[] {
    const type = row.decorations.find(
      ({ kind, ...more }) => kind === 'Custom' && 'name' in more && more.name === 'model/type',
    )
    const copy = (text: string, value: string) =>
      item(`MODEL_PropertyView_Context_Action_Copy_${text}`, () => copyText(value), {
        tip: t(`MODEL_PropertyView_Context_Action_Copy_${text}_TT`),
        disabled: !value,
      })
    return [
      copy('Name', row.label),
      copy('Description', row.help),
      copy('Type', type?.kind === 'Custom' ? (type.data as FieldType).type : ''),
    ]
  }
</script>

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info}
  <div class="page">
    <Header
      {title}
      search={{ text: info.search, exact: info.exact }}
      cog={() => propertiesCog(settings)}
      onsearch={(text, exact) => run(search(text, exact))}
    >
      <span
        class="hint"
        role="note"
        aria-label={t('MODEL_Properties_Search_Hint_TT')}
        {@attach tooltip({ text: t('MODEL_Properties_Search_Hint_TT'), wide: true })}
      >
        <Icon name="QuestionCircle" />
      </span>
    </Header>
    {#if info.mixed.length}
      <p class="note">{t('MODEL_Properties_Mixed_Types', info.mixed.join(', '))}</p>
    {:else if info.collision}
      <p class="note">{t('MODEL_Properties_Collision_Read_Only')}</p>
      <p class="note muted">{info.collision.name}</p>
    {:else if !target}
      <EmptyState title={t('MODEL_Properties_No_Selection')} />
    {:else}
      {#if info.objects.length > 1}<p class="note">{t('MODEL_Properties_Multi_Edit')}</p>{/if}
      {#if edge}
        <div class="note">
          {#if edge.collision === null}
            {t('MODEL_Properties_Edge_Model_Space')}
          {:else}
            <p>{t('MODEL_Properties_Edge_Collision_Space', edge.collision)}</p>
            <p>{t('MODEL_Properties_Edge_Read_Only')}</p>
            {#if edge.placements.length}
              <div {@attach tooltip({ text: t('MODEL_Properties_Edge_Placed_By_TT'), wide: true })}>
                <Select
                  label={t('MODEL_Properties_Edge_Placed_By')}
                  value={String(edge.placement)}
                  options={edge.placements.map((label, index) => ({ value: String(index), label }))}
                  onselect={(value) => run(api.call('model/edge/place', { view: view.view, placement: Number(value) }))}
                />
              </div>
            {:else}
              <p>{t('MODEL_Properties_Edge_No_Placement', edge.collision)}</p>
            {/if}
          {/if}
        </div>
      {/if}
      <p class="note type">
        <span class="muted">{t('MODEL_Properties_Col_Object_Type')}</span>
        {info.typeName}
      </p>
      <div class="grid">
        <PropertyGrid
          {target}
          history={view.history}
          label={title}
          {menu}
          onnavigate={(command) => run(navigate(command, api.id))}
          bind:open={
            () => (isSearched ? openFound : open), (paths) => (isSearched ? (openFound = paths) : (open = paths))
          }
        />
      </div>
      {#if info.material}
        <MaterialPreview path={info.material} model={info.file} />
      {/if}
    {/if}
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .hint {
    align-self: center;
    color: var(--kit-muted);
  }

  .note {
    flex: none;
    margin: 0;
    padding: 0.3rem 0.5rem;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  .note p {
    margin: 0 0 0.3rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .type {
    display: flex;
    gap: 0.6rem;
    border-bottom: 1px solid var(--kit-line);
  }

  .grid {
    flex: 2 1 0;
    min-height: 0;
  }
</style>
