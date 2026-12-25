<!-- The instances on the stage, each with those in it. The eye hides one in the preview only. -->
<script lang="ts">
  import { Icon, IconButton, Rows, t, tooltip, type MenuItem } from '$lib/kit'
  import Header from '../ui/Header.svelte'
  import { everything } from '../ui/search'
  import MovieAnswer from './MovieAnswer.svelte'
  import { hiddenOf, namePath, type SceneNode } from './scene'
  import { useMovie } from './shared.svelte'

  const movie = useMovie()
  const { look, state: answer } = movie
  const scene = $derived(movie.scene)
  const selected = $derived(movie.selected)
  const title = $derived(t('TEXVIEW_Movie_Display_List_Header'))
  let search = $state.raw(everything)
  let rows = $state<ReturnType<typeof Rows>>()
  let element = $state<HTMLDivElement>()

  const hidden = $derived(scene ? hiddenOf(scene, look.hidden) : new Set<SceneNode>())
  /** Those that fit the search and what they are in, or undefined without a search. */
  const found = $derived.by(() => {
    const text = search.text.trim().toLowerCase()
    if (!text || !scene) return undefined
    const found = new Set<SceneNode>()
    // From the back, so that each one comes before what it is in
    for (const node of scene.nodes.toReversed()) {
      const isMatch = search.exact
        ? node.name?.toLowerCase() === text
        : node.label.toLowerCase().includes(text) || namePath(node).toLowerCase().includes(text)
      if (isMatch) found.add(node)
      if (found.has(node) && node.parent) found.add(node.parent)
    }
    return found
  })
  /** Closed while there is a search. */
  let closed = $state.raw<ReadonlySet<string>>(new Set())
  const isOpen = (node: SceneNode) => (found ? !closed.has(node.key) : look.open.has(node.key))
  const shown = $derived.by(() => {
    const shown: { node: SceneNode; level: number }[] = []
    const add = (nodes: readonly SceneNode[], level: number) => {
      for (const node of nodes) {
        if (found && !found.has(node)) continue
        shown.push({ node, level })
        if (isOpen(node)) add(node.children, level + 1)
      }
    }
    if (scene) add(scene.roots, 1)
    return shown
  })
  const at = $derived(selected ? shown.findIndex(({ node }) => node === selected) : -1)

  function setOpen(node: SceneNode, open: boolean) {
    const change = (keys: ReadonlySet<string>, has: boolean) => {
      const next = new Set(keys)
      if (has) next.add(node.key)
      else next.delete(node.key)
      return next
    }
    if (found) closed = change(closed, !open)
    else look.open = change(look.open, open)
  }

  // Selected on the stage
  $effect(() => {
    const key = look.reveal
    if (key === undefined || !rows || !scene) return
    const index = shown.findIndex(({ node }) => node.key === key)
    if (index >= 0) rows.scrollTo(index)
    look.reveal = undefined
  })

  function toggle(node: SceneNode, { shiftKey }: MouseEvent) {
    const same = ({ character, shows }: SceneNode) => shows && character === node.character
    const nodes = shiftKey ? scene!.nodes.filter(same) : [node]
    look.setHidden(
      nodes.map(({ key }) => key),
      !look.hidden.has(node.key),
    )
  }
  const showAll = () => look.setHidden(look.hidden, false)
  const hideAll = () =>
    look.setHidden(
      (scene?.roots ?? []).filter(({ shows }) => shows).map(({ key }) => key),
      true,
    )

  function select(index: number) {
    const node = shown[Math.min(shown.length - 1, Math.max(0, index))]?.node
    if (!node) return
    look.select(node)
    rows?.scrollTo(shown.findIndex((row) => row.node === node))
  }
  function key(event: KeyboardEvent) {
    if (event.ctrlKey || event.metaKey || event.altKey) return
    const node = shown[at]?.node
    if (event.key === 'ArrowDown') select(at + 1)
    else if (event.key === 'ArrowUp') select(at - 1)
    else if (event.key === 'Home') select(0)
    else if (event.key === 'End') select(shown.length - 1)
    else if (event.key === 'ArrowRight' && node?.children.length) {
      if (isOpen(node)) select(at + 1)
      else setOpen(node, true)
    } else if (event.key === 'ArrowLeft' && node) {
      if (node.children.length && isOpen(node)) setOpen(node, false)
      else if (node.parent) select(shown.findIndex((row) => row.node === node.parent))
    } else return
    event.preventDefault()
    event.stopPropagation()
  }

  const badges = ({ keyframes, clipDepth, hidden, filters }: SceneNode) =>
    [
      keyframes > 1 && t('TEXVIEW_Movie_Badge_Animated', keyframes),
      clipDepth !== null && t('TEXVIEW_Movie_Badge_Mask'),
      hidden && t('TEXVIEW_Movie_Badge_Hidden'),
      filters && t('TEXVIEW_Movie_Badge_Filters'),
    ].filter((badge) => badge !== false)

  const cog = (): MenuItem[] => [
    { label: t('TEXVIEW_Cog_Movie_Show_All'), tip: t('TEXVIEW_Movie_Show_All_TT'), onselect: showAll },
    { label: t('TEXVIEW_Cog_Movie_Hide_All'), tip: t('TEXVIEW_Movie_Hide_All_TT'), onselect: hideAll },
  ]
</script>

{#snippet row(index: number)}
  {const { node, level } = $derived(shown[index]!)}
  {const isHidden = $derived(look.hidden.has(node.key))}
  <!-- svelte-ignore a11y_click_events_have_key_events: the tree has the keys -->
  <div
    id="movie-node-{movie.view.view}-{index}"
    role="treeitem"
    tabindex="-1"
    aria-level={level}
    aria-selected={node === selected}
    aria-expanded={node.children.length ? isOpen(node) : undefined}
    class={['node', { selected: node === selected, dim: !node.drawn || hidden.has(node) }]}
    onclick={() => (look.select(node), element?.focus({ preventScroll: true }))}
    ondblclick={() => node.children.length && setOpen(node, !isOpen(node))}
    onpointerenter={() => (look.hovered = node.key)}
    onpointerleave={() => look.hovered === node.key && (look.hovered = undefined)}
  >
    {#if node.shows}
      {const isInherited = $derived(!isHidden && hidden.has(node))}
      <button
        type="button"
        tabindex="-1"
        class={['eye', { dim: isInherited }]}
        aria-label={t(isHidden ? 'TEXVIEW_Movie_Show' : 'TEXVIEW_Movie_Hide', node.label)}
        onclick={(event) => (event.stopPropagation(), toggle(node, event))}
        ondblclick={(event) => event.stopPropagation()}
        {@attach tooltip(t(`TEXVIEW_Movie_Visibility${isInherited ? '_Inherited' : ''}_TT`))}
      >
        <Icon name={isHidden ? 'EyeSlash' : 'Eye'} />
      </button>
    {:else}
      <span class="eye"></span>
    {/if}
    <span class="space" style:width="{(level - 1) * 0.9}rem"></span>
    <!-- svelte-ignore a11y_no_static_element_interactions: Left and Right do it too -->
    <span
      class="twisty"
      onclick={(event) => {
        if (!node.children.length) return
        event.stopPropagation()
        setOpen(node, !isOpen(node))
      }}
      ondblclick={(event) => event.stopPropagation()}
    >
      {#if node.children.length}<Icon name={isOpen(node) ? 'CaretDown' : 'CaretRight'} />{/if}
    </span>
    <span class="label">{node.label}</span>
    {#each badges(node) as badge, index (index)}<span class="badge">[{badge}]</span>{/each}
  </div>
{/snippet}

<div class="page">
  <MovieAnswer {movie}>
    {#snippet children(scene)}
      {const [left, top, right, bottom] = $derived(scene.stage)}
      <Header
        {title}
        {cog}
        {search}
        onsearch={(next) => ((search = next), (closed = new Set()))}
        onleave={() => element?.focus()}
      >
        <IconButton
          icon="Eye"
          label={t('TEXVIEW_Cog_Movie_Show_All')}
          tip={t('TEXVIEW_Movie_Show_All_TT')}
          onclick={showAll}
        />
        <IconButton
          icon="EyeSlash"
          label={t('TEXVIEW_Cog_Movie_Hide_All')}
          tip={t('TEXVIEW_Movie_Hide_All_TT')}
          onclick={hideAll}
        />
      </Header>
      <div class="about" {@attach tooltip(t('TEXVIEW_Movie_Display_List_Header_TT'))}>
        <span class="path">{answer.value?.path}</span>
        <span>
          {t(
            'TEXVIEW_Movie_Stage_Info',
            Math.round(right - left),
            Math.round(bottom - top),
            Math.round(scene.frameRate * 100) / 100,
            scene.frameCount,
            scene.version,
          )}
          {#if look.hidden.size}{t('TEXVIEW_Movie_Hidden_Count', look.hidden.size)}{/if}
        </span>
      </div>
      <Rows
        bind:this={rows}
        bind:element
        count={shown.length}
        {row}
        key={(index) => shown[index]!.node.key}
        role="tree"
        tabindex={0}
        aria-label={title}
        aria-activedescendant={at < 0 ? undefined : `movie-node-${movie.view.view}-${at}`}
        onkeydown={key}
      />
    {/snippet}
  </MovieAnswer>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .page :global([role='tree']) {
    flex: 1;
  }

  .about {
    display: flex;
    flex-direction: column;
    padding: 0 0.4rem 0.3rem;
    color: var(--kit-muted);
  }

  .path {
    color: var(--kit-text);
    overflow-wrap: anywhere;
  }

  .node {
    display: flex;
    align-items: center;
    height: 100%;
    white-space: nowrap;
    cursor: default;
  }

  .node:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .node.selected {
    background: var(--ImGui_Selection);
  }

  .dim {
    color: var(--kit-muted);
  }

  .eye {
    flex: none;
    width: 1.6rem;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: center;
    cursor: pointer;
  }

  .space {
    flex: none;
  }

  .twisty {
    flex: none;
    width: 1rem;
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .badge {
    margin-left: 0.5rem;
    color: var(--kit-muted);
  }
</style>
