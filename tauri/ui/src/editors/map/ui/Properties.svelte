<!-- The properties of the selected map objects (`MapMsbPropertyView.cs`). -->
<script lang="ts">
  import { resource, type PropertyRow } from '$lib/api'
  import { EmptyState, ErrorPanel, Icon, Section, t, tooltip, type MenuItem } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate } from '$lib/shell'
  import type { Saved } from '../../../bindings/ed-map/actions'
  import Compare from './Compare.svelte'
  import Connections from './Connections.svelte'
  import Header from './Header.svelte'
  import { searchField, searchValue } from '../query/find'
  import { fieldMenu, propertiesCog, type FieldAbout } from './menus'
  import References from './References.svelte'
  import { copyText, isOf, run, useMaps, useSettings } from './shared.svelte'
  import Summary from './Summary.svelte'

  const { api, view, shared } = useMaps()
  const settings = useSettings()
  const values = $derived(settings.values)
  const title = $derived(t('MAP_Window_Properties'))
  const answer = resource(() => api.call('map/properties/info', { view: view.view }), {
    outdated: (event, value) =>
      isOf(event, api.id, view.view) ||
      event.kind === 'settings-changed' ||
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => value?.docs.includes(doc))),
  })
  const info = $derived(answer.value)
  const objects = $derived(info?.objects ?? [])
  const target = $derived(
    info?.typeName && !info.isTooMany && objects.length ? { source: 'map/objects', objects, view: view.view } : null,
  )
  const only = $derived(objects.length === 1 ? objects[0] : undefined)

  // A search opens what it finds. What the user opened before is there again after it
  let open = $state<string[]>([])
  let openFound = $state<string[]>([])
  const isSearched = $derived(!!info?.search.trim())
  async function search(text: string, exact: boolean) {
    openFound = []
    await api.call('map/properties/search', { view: view.view, text, exact })
  }

  async function show(visible: boolean) {
    for (const object of objects) {
      await api.call('map/contents/set-visible', { view: view.view, object, sameType: false, visible })
    }
  }
  const cog = () =>
    propertiesCog(settings, objects.length > 0, {
      jump: () => (shared.wanted[view.view] = { object: objects[0] ?? null }),
      show: (visible) => run(show(visible)),
    })

  function menu(row: PropertyRow): MenuItem[] {
    const about = row.decorations.find((one) => one.kind === 'Custom' && 'name' in one && one.name === 'map/field')
    if (about?.kind !== 'Custom') return []
    const keep = (saved: Saved) => {
      const [X = 0, Y = 0, Z = 0] = row.cells[0]!.text.map(Number)
      settings.set({ [`Saved${saved}` as const]: { X, Y, Z } })
    }
    const paste = (value: Saved) => run(api.call('map/object/apply-saved', { objects, value }))
    return fieldMenu(about.data as FieldAbout, {
      copy: copyText,
      keep,
      paste,
      search: (field, value) => run(searchValue(api, view.view, field, value)),
      searchField: (field) => searchField(api.id, view.view, field),
    })
  }

  // Reading the game's map takes a moment, so it waits until it is asked for
  let compares = $state(false)
</script>

{#snippet more()}
  {#if info && only !== undefined}
    {#if values.MapEditor_Properties_Display_Behavior_Information || values.MapEditor_Properties_Display_Reference_Information}
      <Connections object={only} map={info.map} name={info.naming?.name ?? ''} />
    {/if}
    {#if values.MapEditor_Properties_Display_Reference_Information}<References object={only} />{/if}
    {#if info.canCompare}
      <Section title={t('MAP_Vanilla_Compare_Header')} tip={t('MAP_Vanilla_Compare_Header_TT')} bind:open={compares}>
        {#if compares}<Compare object={only} map={info.map} doc={info.docs[0]!} />{/if}
      </Section>
    {/if}
  {/if}
{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info}
  <div class="page">
    <Header
      {title}
      search={{ text: info.search, exact: info.exact }}
      {cog}
      onsearch={(text, exact) => run(search(text, exact))}
    >
      <span
        class="hint"
        role="note"
        aria-label={t('MAP_Properties_Search_Hint_TT')}
        {@attach tooltip({ text: t('MAP_Properties_Search_Hint_TT'), wide: true })}
      >
        <Icon name="QuestionCircle" />
      </span>
    </Header>
    {#if !objects.length}
      <EmptyState title={t('MAP_Properties_None')} />
    {:else}
      {const isAtTop = $derived(values.MapEditor_Properties_Display_Additional_Information_at_Top)}
      <div class="sections">
        <Summary {info} />
        {#if isAtTop}{@render more()}{/if}
      </div>
      {#if info.isTooMany}
        <p class="note">{t('MAP_Properties_Too_Many')}</p>
      {:else if objects.length > 1 && target}
        <p class="note">{t('MAP_Properties_Several')}</p>
      {/if}
      {#if target}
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
      {/if}
      {#if !isAtTop && only !== undefined}<div class="sections bottom">{@render more()}</div>{/if}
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

  .sections {
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    max-height: 60%;
    padding: 0.3rem 0.5rem;
    overflow: auto;
  }

  .bottom {
    max-height: 40%;
    border-top: 1px solid var(--kit-line);
  }

  .bottom:empty {
    display: none;
  }

  .note {
    flex: none;
    margin: 0;
    padding: 0.3rem 0.5rem;
  }

  .grid {
    flex: 1 1 0;
    min-height: 10rem;
    overflow: auto;
  }
</style>
