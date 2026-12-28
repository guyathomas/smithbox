<!-- The characters and the objects or assets with animations (`AnimationCharacterListView.cs`). A click opens one. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import { Alias, aliasMode, EmptyState, ErrorPanel, IconButton, Progress, t, Tabs, VirtualList } from '$lib/kit'
  import type { AnimatedKind } from '../../../bindings/ed-animation/bank'
  import Header from '../../hkx/ui/Header.svelte'
  import { modelsCog } from './menus'
  import { useAnimations, useSettings } from './shared.svelte'

  const animations = useAnimations()
  const { api, shared, state: answer } = animations
  const settings = useSettings()
  const title = $derived(t('ANIM_Window_Characters'))
  const open = $derived(animations.open)
  const usesAssets = $derived(answer.value?.usesAssets ?? false)
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })
  let count = $state<number>()

  // What a click here or a link asks for
  $effect(() => {
    const state = answer.value
    if (state?.wanted) void untrack(() => shared.open(api, state, state.wanted!))
  })
  // The tab of the model that was opened last
  $effect(() => {
    if (!open || open.name === shared.shown) return
    ;[shared.shown, shared.tab] = [open.name, open.kind]
  })

  const row = resource(() => api.call('animation/model-row'), { outdated: animations.outdated })
  const active = $derived(open?.kind === shared.tab ? (row.value ?? undefined) : undefined)

  const assets = resource(() => api.call('animation/assets'), { outdated: animations.outdated })
  let isTried = false
  $effect(() => {
    if (shared.tab !== 'Asset' || isTried || !assets.value || assets.value.done) return
    isTried = true
    // What couldn't be read is in the log
    void untrack(() => shared.scan.run((options) => api.startTask('animation/assets/scan', null, options)))
  })

  async function goToOpen() {
    if (!open) return
    shared.tab = open.kind
    const id = await api.call('animation/model-row')
    if (id === null) return
    requestAnimationFrame(async () => {
      // The search hides it
      if (!(await list?.reveal(id)) && search.text) search = { text: '', exact: false }
    })
  }
  const none = $derived(
    shared.tab === 'Character' ? 'ANIM_Characters_None' : usesAssets ? 'ANIM_Assets_None' : 'ANIM_Objects_None',
  )
  const aliasStyle = $derived(aliasMode(settings.values.Interface_AnimationEditor_Characters_Truncate_Aliases))
</script>

{#snippet model(row: ListRow)}
  <span class="name">{row.cells[0]}</span>
  {#if settings.values.Interface_AnimationEditor_Characters_Display_Aliases ?? true}
    <Alias text={row.cells[1] ?? ''} mode={aliasStyle} />
  {/if}
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else}
  <div class="panel">
    <Header
      {title}
      start={search}
      cog={() => modelsCog(settings, open && (() => void goToOpen()))}
      onsearch={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Crosshairs"
        label={t('ANIM_Characters_Go_To_Open')}
        tip={t('ANIM_Characters_Go_To_Open_TT')}
        disabled={!open}
        onclick={() => void goToOpen()}
      />
    </Header>
    {#if shared.opening.running}
      <div class="note"><Progress value={null} label={t('ANIM_Characters_Loading', shared.name)} /></div>
    {:else if shared.failure}
      <p class="note warning" role="alert">{t('ANIM_Characters_Open_Failed', shared.name, shared.failure)}</p>
    {/if}
    <div class="tabs">
      <Tabs
        tabs={[
          { id: 'Character', label: t('ANIM_Tab_Characters') },
          { id: 'Asset', label: t(usesAssets ? 'ANIM_Tab_Assets' : 'ANIM_Tab_Objects') },
        ]}
        selected={shared.tab}
        label={title}
        onselect={(id) => (shared.tab = id as AnimatedKind)}
      />
    </div>
    {#if shared.tab === 'Asset' && shared.scan.running}
      <div class="note">
        <Progress
          value={shared.scan.info?.progress ?? null}
          label={t('ANIM_Assets_Scanning', '', '').replace(/[\s/]+$/, '')}
          oncancel={() => shared.scan.cancel()}
        />
      </div>
    {/if}
    <VirtualList
      wrap={aliasStyle === 'wrap'}
      bind:this={list}
      bind:count
      source="animation/models"
      args={{ kind: shared.tab, filter: search.text, exact: search.exact }}
      label={title}
      row={model}
      multiple={false}
      {active}
      outdated={animations.listOutdated}
    >
      {#snippet empty()}
        {#if search.text}
          <EmptyState title={t('KIT_No_Matches')} />
        {:else if shared.tab === 'Character' || assets.value?.done}
          <EmptyState title={t(none)} />
        {/if}
      {/snippet}
    </VirtualList>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .tabs {
    display: flex;
    flex: none;
  }

  .note {
    flex: none;
    margin: 0;
    padding: 0.3rem 0.5rem;
    overflow-wrap: anywhere;
  }

  .name {
    flex: none;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
