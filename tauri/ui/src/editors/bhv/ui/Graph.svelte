<!-- The states of a file as a graph (`BhvGraphWindow.cs`). The selected state has a port for each of its transitions, in the order in
     which the game tries them; the others have one for all. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, Menu, Select, t, tooltip, type MenuItem } from '$lib/kit'
  import { NodeGraph, type GraphHit, type GraphLink, type GraphNode } from '$lib/node-graph'
  import type { BhvGraphState, BhvGraphTransition } from '../../../bindings/ed-havok/bhv_ui'
  import { useBhv } from './shared.svelte'

  const bhv = useBhv()
  const { api, answer } = bhv
  /** How far around the selected state. Null until it is chosen: small files are shown whole. */
  let steps = $state<number | null>(null)
  const found = resource(() => api.call('bhv/graph', { steps }), {
    outdated: (event, value) =>
      bhv.isMine(event) ||
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id && !!value && event.docs.includes(value.doc)),
  })
  const graph = $derived(found.value)
  const target = $derived(answer.value?.target)

  /** In rem. */
  const [WIDTH, LINE, TITLE, COLUMN, GAP] = [17, 1.5, 1.6, 23, 1.6]
  const CODE = 'var(--ImGui_AliasName_Text)'

  interface Node extends GraphNode {
    state: BhvGraphState
  }
  const middle = (line: number) => TITLE + LINE * (line + 0.5)
  const byIndex = $derived(new Map(graph?.states.map((state) => [state.index, state])))
  const nodes = $derived.by((): Node[] => {
    /** How far down each column is full. */
    const bottoms: number[] = []
    const inOrder = [...(graph?.states ?? [])].sort((a, b) => a.column - b.column || a.row - b.row)
    return inOrder.map((state) => {
      const isSelected = state.index === graph?.selected
      const before = state.isInPreamble ? 2 : 1
      const id = String(state.object)
      const lines = before + (isSelected ? state.transitions.length : 0)
      const ports = isSelected
        ? state.transitions.map((one, at) => ({ id: `t${one.object}`, y: middle(before + at) }))
        : []
      const y = bottoms[state.column] ?? 0
      const height = TITLE + LINE * (lines + 1) + 0.2
      bottoms[state.column] = y + height + GAP
      return {
        id,
        label: state.label,
        x: state.column * COLUMN,
        y,
        width: WIDTH,
        height,
        into: middle(0),
        ports: [...ports, { id: `s${id}`, y: middle(lines) }],
        state,
      }
    })
  })

  interface Link extends GraphLink {
    /** What a click selects: the one that the game tries first. */
    first: BhvGraphTransition
    tip: string
  }
  const line = ({ index, target, conditions }: BhvGraphTransition, state: BhvGraphState) => {
    if (target === state.index) return t('BHV_Graph_Pin_Self', index, conditions)
    const isShown = state.index !== graph?.selected || byIndex.has(target)
    return t(isShown ? 'BHV_Graph_Pin' : 'BHV_Graph_Pin_Hidden', index, target, conditions)
  }
  const links = $derived.by((): Link[] => {
    const selected = byIndex.get(graph?.selected ?? -1)
    const own = selected?.transitions.flatMap((first) => {
      const to = byIndex.get(first.target)
      if (!to || to === selected) return []
      return [{ id: `t${first.object}`, from: `t${first.object}`, to: String(to.object), first, tip: first.tip }]
    })
    const others = graph?.links.flatMap(([from, to]) => {
      const [a, b] = [byIndex.get(from)!, byIndex.get(to)!]
      const transitions = a.transitions.filter(({ target }) => target === to)
      const [first] = transitions
      if (!first) return []
      const tip = [`${a.label} → ${b.label}`, ...transitions.map((one) => line(one, a)), t('BHV_Graph_Pair_TT')]
      return [{ id: `p${from}-${to}`, from: `s${a.object}`, to: String(b.object), first, tip: tip.join('\n') }]
    })
    return [...(own ?? []), ...(others ?? [])]
  })

  const selected = $derived.by(() => {
    const isIn = target?.place.kind === 'Transition' || target?.place.kind === 'Condition'
    const transition = target?.place.kind === 'Condition' ? target.parent : target?.object
    const link = isIn ? links.find(({ first }) => first.object === transition) : undefined
    return link?.id ?? String(byIndex.get(graph?.selected ?? -1)?.object)
  })
  function select(hit: GraphHit | undefined) {
    if (!hit) return
    const object = hit.kind === 'node' ? Number(hit.id) : links.find(({ id }) => id === hit.id)?.first.object
    if (object !== undefined) bhv.select(object)
  }
  function connect(port: string, node: string) {
    const to = graph?.states.find(({ object }) => String(object) === node)
    if (!to) return
    const object = Number(port.slice(1))
    if (port.startsWith('s')) return bhv.edit({ kind: 'AddTransition', state: object, target: to.object })
    const own = byIndex.get(graph?.selected ?? -1)?.transitions.find((one) => one.object === object)
    if (own && own.target !== to.index) bhv.edit({ kind: 'Retarget', transition: object, target: to.index })
  }

  /** So many transitions are in a tip. */
  const MOST = 30
  function tip({ kind, id }: GraphHit): string | undefined {
    if (kind === 'link') return links.find((link) => link.id === id)?.tip
    if (kind === 'node') {
      const state = graph?.states.find(({ object }) => String(object) === id)
      return state && !state.incoming ? t('BHV_StateList_No_Incoming_TT') : undefined
    }
    const object = Number(id.slice(1))
    if (id.startsWith('t')) {
      const own = byIndex.get(graph?.selected ?? -1)?.transitions.find((one) => one.object === object)
      return own && `${own.tip}\n\n${t('BHV_Graph_Pin_TT')}`
    }
    const state = graph?.states.find((state) => state.object === object)
    if (!state) return undefined
    if (state.index === graph?.selected) return t('BHV_Graph_Pin_Add_TT')
    const { transitions } = state
    return [
      t('BHV_Graph_Compact_TT', state.label),
      ...transitions.slice(0, MOST).map((one) => line(one, state)),
      ...(transitions.length > MOST ? [t('BHV_Graph_More', transitions.length - MOST)] : []),
    ].join('\n')
  }

  const STEPS = [0, 1, 2]
  const stepLabel = (steps: number) =>
    steps ? t('BHV_Graph_Focus_Steps', steps) : t('BHV_Graph_Focus_All', graph?.count ?? 0)
  const isTooLarge = $derived(!!graph && graph.count > graph.mostStates)
  const tooLarge = $derived(t('BHV_Graph_Focus_All_Too_Big', graph?.mostStates ?? 0))
  const choose = (chosen: number) => {
    if (chosen || !isTooLarge) steps = chosen
  }

  let plane = $state<ReturnType<typeof NodeGraph<Node>>>()
  const home = $derived(byIndex.get(graph?.selected ?? -1)?.object)
  const frame = () => home !== undefined && plane?.frame(String(home))
  const cog = (): MenuItem[] => [
    {
      label: t('BHV_Graph_Focus'),
      tip: t('BHV_Graph_Focus_TT'),
      items: STEPS.map((steps) => ({
        label: stepLabel(steps),
        checked: steps === graph?.steps,
        disabled: !steps && isTooLarge ? tooLarge : false,
        onselect: () => choose(steps),
      })),
    },
    { label: t('BHV_Graph_Frame'), tip: t('BHV_Graph_Frame_TT'), onselect: () => void frame() },
  ]
</script>

{#snippet node({ state }: Node)}
  <div class="title kit-cut" style:background={state.incoming ? undefined : `color-mix(in srgb, ${CODE} 40%, black)`}>
    {t('BHV_Graph_Node_Title', state.index, state.id)}
  </div>
  <div class="line muted kit-cut">
    {state.animation === null
      ? t('BHV_Graph_Node_Info_No_Anim', state.kind, state.incoming)
      : t('BHV_Graph_Node_Info', state.kind, state.animation, state.incoming)}
  </div>
  {#if state.isInPreamble}<div class="line code kit-cut">{t('BHV_Graph_Node_Preamble')}</div>{/if}
  {#if state.index === graph?.selected}
    {#each state.transitions as one (one.object)}
      <div class={['line port kit-cut', { muted: one.target === state.index, hidden: !byIndex.has(one.target) }]}>
        {line(one, state)}
      </div>
    {/each}
    <div class="line port muted kit-cut">{t('BHV_Graph_Pin_Add')}</div>
  {:else}
    <div class="line port muted kit-cut">{t('BHV_Graph_Pin_Compact', state.transitions.length)}</div>
  {/if}
{/snippet}

{#if found.error && !graph}
  <ErrorPanel error={found.error} onretry={found.refresh} />
{:else if graph === null}
  <EmptyState title={t('BHV_Label_Select_File')} />
{:else if graph}
  <div class="page">
    <div class="top">
      <Menu icon="Cogs" label={t('HAVOK_UI_Options', t('BHV_Window_Graph'))} items={cog} />
      <div class="steps">
        <Select
          value={String(graph.steps)}
          options={STEPS.map((steps) => ({
            value: String(steps),
            label: stepLabel(steps),
            ...(!steps && isTooLarge ? { tip: tooLarge } : {}),
          }))}
          label={t('BHV_Graph_Focus')}
          tip={t('BHV_Graph_Focus_TT')}
          onselect={(steps) => choose(Number(steps))}
        />
      </div>
      <IconButton
        icon="Crosshairs"
        label={t('BHV_Graph_Frame')}
        tip={t('BHV_Graph_Frame_TT')}
        disabled={home === undefined}
        onclick={frame}
      />
      <span class="muted" role="note" {@attach tooltip({ text: t('BHV_Graph_Header_TT'), wide: true })}>
        {t('BHV_Graph_Shown', graph.states.length)}
      </span>
      {#if graph.hiddenStates}
        <span class="warning" role="note" {@attach tooltip(t('BHV_Graph_Hidden_TT', graph.mostStates))}>
          {t('BHV_Graph_Hidden', graph.hiddenStates)}
        </span>
      {/if}
      {#if graph.hiddenLinks}
        <span class="warning" role="note" {@attach tooltip(t('BHV_Graph_Hidden_Links_TT', graph.mostLinks))}>
          {t('BHV_Graph_Hidden_Links', graph.hiddenLinks)}
        </span>
      {/if}
    </div>
    {#if graph.steps && graph.selected === null}
      <EmptyState title={t('BHV_Graph_Select_State')} />
    {:else}
      <NodeGraph
        bind:this={plane}
        label={t('BHV_Window_Graph')}
        {nodes}
        {links}
        {selected}
        scene={`${graph.doc}/${graph.steps}/${graph.steps ? graph.selected : ''}`}
        home={home === undefined ? undefined : String(home)}
        {node}
        {tip}
        onselect={select}
        onconnect={connect}
      />
    {/if}
  </div>
{/if}

<style>
  .page {
    display: flex;
    position: relative;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
    padding: 0.3rem;
  }

  .steps {
    flex: 0 1 15rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .title {
    height: 1.6rem;
    padding: 0 0.6rem;
    background: var(--ImGui_Selection);
    line-height: 1.6rem;
  }

  .line {
    padding: 0 0.6rem;
    line-height: 1.5rem;
  }

  .port {
    text-align: end;
  }

  .code,
  .hidden {
    color: var(--ImGui_AliasName_Text);
  }
</style>
