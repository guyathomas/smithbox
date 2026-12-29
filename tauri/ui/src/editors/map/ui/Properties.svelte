<!-- Summary, fields, comparison and references for the objects selected in one view. -->
<script lang="ts">
  import { callApp, platform, resource, type PropertyRow, type Target } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, Icon, Section, Select, TextField, t, tooltip, type MenuItem } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate } from '$lib/shell'
  import Header from './Header.svelte'
  import { item, propertiesCog } from './menus'
  import { copyText, isOf, run, useMaps, useSettings } from './shared.svelte'
  import PropertyInfo from './PropertyInfo.svelte'
  import LightAtlas from './properties/LightAtlas.svelte'
  import type { ObjectLink } from './properties/reference'
  import { sendSearch } from '../../maptools/query/shared.svelte'
  import { searchField, searchValue } from '../query/find'

  const { api, view, shared } = useMaps()
  const sections = shared.propertySections
  const settings = useSettings()
  const title = $derived(t('MAP_Window_Properties'))
  const answer = resource(() => api.call('map/properties/info', { view: view.view }), {
    outdated: (event, value) =>
      isOf(event, api.id, view.view) ||
      (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => value?.docs.includes(doc))),
  })
  const info = $derived(answer.value)
  const first = $derived(info?.first)
  const follows = $derived(settings.values.MapEditor_Properties_Enable_Referenced_Rename)
  const rename = $derived(info?.rename)
  const renameTip = $derived.by(() => {
    if (!rename?.named.length) return
    const extra = rename.references - rename.named.length
    return [...rename.named, ...(extra > 0 ? [t('MAP_Rename_Preview_More', extra)] : [])].join('\n')
  })
  const single = $derived(info?.objects.length === 1)
  const target = $derived(
    info?.objects.length && !info.mixed ? { source: 'map/entity', objects: info.objects, view: view.view } : null,
  )
  let open = $state<string[]>([])
  let openFound = $state<string[]>([])
  const searched = $derived(!!info?.search.trim())
  function filter(text: string, exact: boolean) {
    openFound = []
    run(api.call('map/properties/search', { view: view.view, text, exact }))
  }

  function cog() {
    const objects = info?.objects ?? []
    const owner = view.view
    async function show(visible: boolean) {
      for (const object of objects) {
        await api.call('map/contents/set-visible', { view: owner, object, sameType: false, visible })
      }
    }
    const viewport = shared.activeViewport[owner]
    return propertiesCog(settings, objects.length > 0, {
      frame:
        viewport === undefined
          ? undefined
          : () => run(api.call('map/viewport/frame', { viewport, scope: 'Selection' })),
      jump: () => (shared.wanted[owner] = { object: objects[0] ?? null }),
      show: (visible) => run(show(visible)),
    })
  }

  async function paste(target: Target, row: PropertyRow) {
    const history = view.history
    const text = (await platform.readClipboard())
      .trim()
      .replace(/^[<(]|[>)]$/g, '')
      .split(/[,;\s]+/)
    if (text.length !== row.cells[0]!.text.length || text.some((s) => !s || !Number.isFinite(Number(s)))) {
      throw new Error(t('MAP_Props_Invalid_Vector', row.cells[0]!.text.length))
    }
    await api.call('props/edit', { target, history, edit: { kind: 'Set', path: row.path, text } })
  }

  function menu(row: PropertyRow): MenuItem[] {
    const field = row.decorations.find((d) => d.kind === 'Custom' && d.name === 'map/field')
    const detail = field?.kind === 'Custom' ? (field.data as { type: string; transform: boolean }) : undefined
    const cell = row.cells[0]
    const value = cell?.text.join(', ') ?? ''
    const selected = target
    const actions: MenuItem[] = [
      item('MAP_Props_Copy_Name', () => copyText(row.name)),
      item('MAP_Props_Copy_Type', () => copyText(detail?.type ?? ''), { disabled: !detail }),
      item('MAP_Props_Filter', () => filter(row.name, true)),
      item('MAP_SearchTool_Search', () => run(searchValue(api, view.view, row.path, value)), {
        tip: t('MAPQRY_Same_Value_TT'),
        disabled: !cell || cell.mixed === true,
      }),
      item('MAPQRY_Add_Field', () => searchField(api.id, view.view, row.path), { tip: t('MAPQRY_Add_Field_TT') }),
      item(
        'MAP_Props_Search_Value',
        () => {
          sendSearch(api.id, row.path, value)
        },
        { disabled: !value || cell?.mixed === true },
      ),
    ]
    for (const link of row.decorations) {
      if (link.kind !== 'Custom' || link.name !== 'map/object-link') continue
      const { info, view: owner, label } = link.data as ObjectLink
      actions.push(
        '-',
        item('', () => run(shared.select(api, owner, info.id)), {
          label: label ?? t('MAP_Props_Select_Reference', info.name),
        }),
      )
      if (label) continue
      actions.push(
        item('', () => run(api.call('map/properties/frame', { view: owner, object: info.id })), {
          label: t('MAP_Props_Frame_Reference', info.name),
        }),
        item('', () => copyText(info.name), { label: t('MAP_Props_Copy_Reference_Name', info.name) }),
      )
      if (info.entityId !== undefined) {
        actions.push(
          item('', () => copyText(String(info.entityId)), { label: t('MAP_Props_Copy_Reference_ID', info.entityId) }),
        )
      }
    }
    if (selected && detail?.transform && row.widget.kind === 'Vector') {
      // Applying a saved transform targets the root field, unlike pasting clipboard
      // text into another vector that the metadata also describes as a transform.
      const path = row.path
      if (path === 'Position' || path === 'Rotation' || path === 'Scale') {
        const numbers = cell?.text.map(Number) ?? []
        const [X = 0, Y = 0, Z = 0] = numbers
        actions.push(
          '-',
          item('', () => run(callApp('settings/set', { values: { [`Saved${path}`]: { X, Y, Z } } })), {
            label: t('MAP_Props_Copy_Vector', row.label),
            disabled: cell?.mixed === true || numbers.length !== 3 || !numbers.every(Number.isFinite),
          }),
          item('', () => run(api.call('map/object/apply-saved', { objects: selected.objects, value: path })), {
            label: t('MAP_Props_Paste_Vector', row.label),
            disabled: row.readOnly,
          }),
        )
      }
      actions.push(
        '-',
        item('', () => copyText(value), {
          label: t('MAP_Props_Copy_Clipboard', row.label),
          disabled: cell?.mixed === true,
        }),
        item('', () => run(paste(selected, row)), {
          label: t('MAP_Props_Paste_Clipboard', row.label),
          disabled: row.readOnly,
        }),
      )
    }
    return actions
  }
</script>

{#if answer.error}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info}
  <div class="page">
    <Header
      {title}
      search={{ text: info.search, exact: info.exact }}
      {cog}
      exactTip={t('MAP_Props_Search_Exact')}
      onsearch={filter}
      onleave={() => {}}
    />
    {#if !first}
      <EmptyState title={t('MAP_Props_No_Selection')} />
    {:else}
      <div class="summary">
        <Section
          title={t('MAP_Properties_Summary_Header')}
          tip={t('MAP_Properties_Summary_Header_TT')}
          bind:open={sections.summary}
        >
          {#if sections.summary}
            <div class="heading">
              <span>{first.typeName}</span>
              <span>{info.mapName} {info.mapAlias}</span>
              {#if !single}<strong>{t('MAP_Props_Selected', info.objects.length)}</strong>{/if}
            </div>
            {#if single && first.alias}<div class="muted">{first.alias}</div>{/if}
            {#if rename}
              <div class="fields">
                <span>{t('MAP_Props_Name')}</span>
                <TextField
                  label={t('MAP_Props_Name')}
                  value={single ? first.name : ''}
                  mixed={!single}
                  target={info.objects}
                  oncommit={(name, objects) => api.call('map/object/rename', { objects, name })}
                />
                {#if rename.hasModels}
                  <span></span>
                  <Button onclick={() => run(api.call('map/object/rename-after-model', { objects: info.objects }))}>
                    {t('MAP_Name_From_Model')}
                  </Button>
                {/if}
                {#if single}
                  <span>{t('MAP_Props_Community')}</span>
                  <TextField
                    label={t('MAP_Props_Community')}
                    value={info.community}
                    target={first.id}
                    oncommit={(name, object) => api.startTask('map/properties/community-name', { object, name }).done}
                  />
                  {#if info.shape}
                    <span>{t('MAP_Props_Shape')}</span>
                    <Select
                      label={t('MAP_Props_Shape')}
                      value={info.shape}
                      options={info.shapes.map((label) => ({ label, value: label }))}
                      onselect={(shape) => run(api.call('map/properties/shape', { object: first.id, shape }))}
                    />
                  {/if}
                {/if}
              </div>
              <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
              <p
                class={{ warning: rename.references > 0 && !follows, muted: !rename.references || follows }}
                tabindex={renameTip ? 0 : undefined}
                {@attach tooltip(renameTip ? { text: renameTip, wide: true } : undefined)}
              >
                {#if !rename.references}
                  {t('MAP_Rename_Preview_None')}
                {:else if follows}
                  {t('MAP_Rename_Preview', rename.references, rename.referrers)}
                {:else}
                  <Icon name="ExclamationTriangle" />
                  <span>{t('MAP_Rename_References_Will_Break', rename.references)}</span>
                {/if}
              </p>
              {#if rename.references && !follows}
                <Button
                  tip={t('MAP_Rename_Enable_Referenced_TT')}
                  onclick={() => settings.set({ MapEditor_Properties_Enable_Referenced_Rename: true })}
                >
                  {t('MAP_Rename_Enable_Referenced')}
                </Button>
              {/if}
            {:else if single}
              <span>{first.shownName}</span>
            {/if}
            {#if single && info.canAddAtlas}
              {#key first.id}
                <LightAtlas part={first.id} map={info.mapName} docs={info.docs} />
              {/key}
            {/if}
          {/if}
        </Section>
      </div>
      {#if target}
        <div class="fields-heading">
          <Section title={t('MAP_Properties_Header')} tip={t('MAP_Properties_Header_TT')} bind:open={sections.fields}>
            {#snippet children()}{/snippet}
          </Section>
        </div>
        {#if sections.fields}
          <div class="grid">
            <PropertyGrid
              {target}
              history={view.history}
              label={title}
              {menu}
              onnavigate={(command) => run(navigate(command, api.id))}
              bind:open={
                () => (searched ? openFound : open), (paths) => (searched ? (openFound = paths) : (open = paths))
              }
            />
          </div>
        {/if}
        {#if single && info.map !== null && info.entry}
          <div
            class={{
              more: true,
              above: settings.values.MapEditor_Properties_Display_Additional_Information_at_Top,
              full: !sections.fields,
            }}
          >
            <PropertyInfo object={first.id} map={info.map} name={info.mapName} {settings} />
          </div>
        {/if}
      {:else}
        <p class="muted">{t('MAP_Props_Mixed')}</p>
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
  .grid {
    display: flex;
    flex-direction: column;
    flex: 1 1 0;
    min-width: 0;
    min-height: 5rem;
    overflow: hidden;
    order: 2;
  }
  .summary,
  .more {
    flex: 0 1 auto;
    overflow: auto;
    padding: 0.3rem 0.5rem;
    max-height: 38%;
  }
  .more {
    order: 3;
  }
  .fields-heading {
    order: 2;
    padding: 0 0.5rem;
  }
  .more.full {
    max-height: none;
    flex: 1;
  }
  .above {
    order: 0;
  }
  .summary {
    order: 1;
  }
  .heading {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .fields {
    display: grid;
    grid-template-columns: minmax(0, auto) minmax(5rem, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }
  .fields span {
    overflow-wrap: anywhere;
  }
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
  .muted {
    color: var(--kit-muted);
    margin: 0.2rem 0.5rem;
    overflow-wrap: anywhere;
  }
</style>
