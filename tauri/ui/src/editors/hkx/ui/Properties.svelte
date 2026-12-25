<!-- The fields of the selected object, or of the whole file (`HavokPropertyView.cs`). -->
<script lang="ts">
  import { resource, type PropertyRow } from '$lib/api'
  import { EmptyState, ErrorPanel, Icon, Progress, t, tooltip, type MenuItem } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate, openPanel } from '$lib/shell'
  import Path from '../../behavior/ui/Path.svelte'
  import Mentions from '../../behavior/ui/Mentions.svelte'
  import Uses from '../../behavior/ui/Uses.svelte'
  import Header from './Header.svelte'
  import { item, propertiesCog } from './menus'
  import { copyText, run, useHavok, useSettings, type FieldType } from './shared.svelte'

  const havok = useHavok()
  const { api, view, of, reading } = havok
  const settings = useSettings()
  const title = $derived(t('HAVOK_Window_Properties'))
  const answer = resource(() => api.call('havok/properties/info', of), {
    outdated: (event, value) =>
      havok.isMine(event) ||
      (event.kind === 'files-changed' && event.project === api.id) ||
      (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => value?.docs.includes(doc))),
  })
  const info = $derived(answer.value)
  // What the Behavior Editor has selected in a behavior
  const isBehavior = havok.editor === 'behavior'
  const selected = resource(
    () => (isBehavior ? api.call('behavior/view/selected', { view: view.view }) : Promise.resolve(null)),
    {
      outdated: (event) =>
        isBehavior &&
        (havok.isMine(event) ||
          ((event.kind === 'files-changed' || event.kind === 'doc-changed') && event.project === api.id)),
    },
  )
  const show = (object: number) => run(api.call('behavior/navigate', { view: view.view, object }))
  function follow(command: string) {
    run(navigate(command, api.id))
    if (command.startsWith('behavior/script/')) openPanel('behavior/script', { view: view.view, focus: true })
  }
  const file = $derived(havok.info.value?.file)

  // The game's copy of the file and the animations of its character. Asked for once: a failure isn't tried again and again
  let asked: number | undefined
  const unread = $derived(info?.unread)
  $effect(() => {
    if (unread === asked || unread === undefined) return
    asked = unread ?? undefined
    if (unread !== null) void reading.properties.run((options) => api.startTask('havok/properties/load', of, options))
  })

  // A search opens what it finds. What the user opened before is there again after it
  let open = $state<string[]>([])
  let openFound = $state<string[]>([])
  const isSearched = $derived(!!info?.search.trim())
  async function search(text: string, exact: boolean) {
    openFound = []
    await api.call('havok/properties/search', { ...of, text, exact })
  }

  function menu(row: PropertyRow): MenuItem[] {
    const type = row.decorations.find((item) => item.kind === 'Custom' && item.name === 'havok/type')
    const copy = (text: string, value: string) =>
      item(`HAVOK_PropertyView_Context_Action_Copy_${text}`, () => copyText(value), {
        tip: t(`HAVOK_PropertyView_Context_Action_Copy_${text}_TT`),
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
{:else if info?.target}
  <div class="page">
    <Header
      {title}
      start={{ text: info.search, exact: info.exact }}
      cog={() => propertiesCog(settings)}
      onsearch={(text, exact) => run(search(text, exact))}
    >
      <span
        class="hint"
        role="note"
        aria-label={t('HAVOK_Properties_Search_Hint_TT')}
        {@attach tooltip({ text: t('HAVOK_Properties_Search_Hint_TT'), wide: true })}
      >
        <Icon name="QuestionCircle" />
      </span>
    </Header>
    <div class="file" {@attach tooltip(info.path ? { text: info.path, wide: true } : undefined)}>
      <span class="kit-cut">{`${info.binder} / ${info.file}${info.isUnsaved ? '*' : ''}`}</span>
      <span class="muted kit-cut">{info.class}</span>
    </div>
    {#if selected.value}<Path selected={selected.value} onshow={show} />{/if}
    {#if reading.properties.error}
      <ErrorPanel error={reading.properties.error} compact />
    {/if}
    <div class="grid">
      <PropertyGrid
        target={info.target}
        history={view.history}
        label={title}
        {menu}
        onnavigate={follow}
        bind:open={
          () => (isSearched ? openFound : open), (paths) => (isSearched ? (openFound = paths) : (open = paths))
        }
      />
    </div>
    {#if selected.value}<Uses selected={selected.value} view={view.view} onshow={show} />{/if}
    {#if selected.value?.contents === 'Events'}<Mentions />{/if}
  </div>
{:else if info}
  {#if info.error}
    <ErrorPanel error={info.error} />
  {:else if file && reading.show.running}
    <Progress value={null} label={t('HAVOK_UI_Reading', file.name)} />
  {:else if info.docs.length}
    <EmptyState title={t('HAVOK_BehaviorView_No_Entry_Selected')} />
  {:else if file}
    <EmptyState title={t('HAVOK_PropertyView_File_Not_Loaded')} />
  {:else if havok.info.value?.binder}
    <EmptyState title={t('HAVOK_PropertyView_No_Internal_File_Selected')} />
  {:else}
    <EmptyState title={t('HAVOK_PropertyView_No_Source_File_Selected')} />
  {/if}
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

  .file {
    display: flex;
    flex: none;
    gap: 0.8rem;
    justify-content: space-between;
    padding: 0 0.5rem 0.3rem;
    border-bottom: 1px solid var(--kit-line);
  }

  .muted {
    color: var(--kit-muted);
  }

  .grid {
    flex: 1 1 0;
    min-height: 0;
  }
</style>
