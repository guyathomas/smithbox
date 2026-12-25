<!-- The states of a state machine, with links for the transitions between them (`HavokStateMachineGraphView.cs`). Wildcard
     transitions lead to nearly every state, so each state lists their events, and only some are links from "Any state". -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, Menu, SearchField, t, tooltip, type MenuItem } from '$lib/kit'
  import { NodeGraph, type GraphHit, type GraphLink, type GraphNode } from '$lib/node-graph'
  import type {
    BehaviorCrumb,
    BehaviorForm,
    BehaviorGraphState,
    BehaviorGraphTransition,
  } from '../../../bindings/ed-havok/behavior_ui'
  import { item } from '../../hkx/ui/menus'
  import { useHavok } from '../../hkx/ui/shared.svelte'
  import Form from './Form.svelte'
  import { run, useBehavior } from './shared.svelte'

  const behavior = useBehavior()
  const { api, of } = behavior
  const havok = useHavok()
  const answer = resource(() => api.call('behavior/graph/view', of), {
    outdated: (event, value) =>
      havok.isMine(event) ||
      (event.kind === 'doc-changed' && event.project === api.id && !!value && event.docs.includes(value.doc)),
  })
  const view = $derived(answer.value)
  const machine = $derived(view?.machine?.object)
  const found = resource(
    async () => (machine === undefined ? null : { machine, ...(await api.call('behavior/graph', { ...of, machine })) }),
    {
      outdated: (event) =>
        event.kind === 'doc-changed' && event.project === api.id && !!view && event.docs.includes(view.doc),
    },
  )
  // That of the last state machine is still there while the next one is asked for
  const graph = $derived(found.value?.machine === machine ? found.value : null)
  const states = $derived(graph?.states ?? [])

  let event = $state({ text: '', exact: false })
  let find = $state('')
  let at = $state(0)
  const matches = $derived(find ? states.filter(({ name }) => name.toLowerCase().includes(find.toLowerCase())) : [])

  const isWanted = (transition: BehaviorGraphTransition) =>
    !!event.text &&
    (event.exact
      ? transition.event.toLowerCase() === event.text.toLowerCase()
      : transition.event.toLowerCase().includes(event.text.toLowerCase()))

  const HIGHLIGHT = 'var(--ImGui_AliasName_Text)'
  /** In rem. All states are as large. */
  const [WIDTH, HEIGHT, COLUMN, ROW] = [15, 4.7, 18.8, 6.6]
  const ANY = 'any'

  interface Link {
    link: GraphLink
    transitions: BehaviorGraphTransition[]
    /** Of a wildcard, which is only a link as long as its state is selected or its event is looked for. */
    isWildcard: boolean
  }
  const links = $derived.by((): Map<string, Link> => {
    const all = new Map<string, Link>()
    const id = (state: number) => String(states[state]!.object)
    for (const { from, to, transitions } of graph?.links ?? []) {
      const link: GraphLink = { id: `${id(from)}-${id(to)}`, from: id(from), to: id(to) }
      if (transitions.some(isWanted)) link.color = HIGHLIGHT
      all.set(link.id, { link, transitions, isWildcard: false })
    }
    for (const { object, wildcards } of states) {
      const transitions = object === view?.state ? wildcards : wildcards.filter(isWanted)
      if (!transitions.length) continue
      const link = { id: `${ANY}-${object}`, from: ANY, to: String(object), color: HIGHLIGHT }
      all.set(link.id, { link, transitions, isWildcard: true })
    }
    return all
  })
  const wanted = $derived(
    new Set([...links.values()].filter(({ transitions }) => transitions.some(isWanted)).map(({ link }) => link.to)),
  )

  interface Node extends GraphNode {
    state?: BehaviorGraphState
  }
  const nodes = $derived.by((): Node[] => {
    const nodes: Node[] = states.map((state) => ({
      id: String(state.object),
      label: state.label,
      x: state.x * COLUMN,
      y: state.y * ROW,
      width: WIDTH,
      height: HEIGHT,
      into: 2.4,
      ports: [{ id: String(state.object), y: 2.4 }],
      state,
    }))
    // Left of what it leads to, and between the rows: its links would look like those of the states in between
    const ends = [...links.values()].flatMap(({ link, isWildcard }) => (isWildcard ? [link.to] : []))
    if (ends.length) {
      const places = new Map(nodes.map(({ id, y }) => [id, y]))
      const y = ends.reduce((sum, id) => sum + (places.get(id) ?? 0), 0) / ends.length + ROW / 2
      const x = Math.min(...nodes.map(({ x }) => x)) - COLUMN * 0.8
      const label = t('HAVOK_GraphView_Any_State')
      nodes.push({ id: ANY, label, x, y, width: 10, height: 3.2, ports: [{ id: ANY, y: 2.4 }] })
    }
    return nodes
  })
  const wildcards = $derived(
    [...links.values()].reduce((sum, { transitions, isWildcard }) => sum + (isWildcard ? transitions.length : 0), 0),
  )

  const selected = $derived.by(() => {
    const [first] = view?.transitions ?? []
    if (first === undefined) return view?.state == null ? undefined : String(view.state)
    return [...links.values()].find(({ transitions }) => transitions.some(({ object }) => object === first))?.link.id
  })
  function select(hit: GraphHit | undefined) {
    // It is no state, and its links would go away
    if (hit?.id === ANY) return
    const link = hit?.kind === 'link' ? links.get(hit.id) : undefined
    const state = hit?.kind === 'node' ? Number(hit.id) : link?.isWildcard ? (view?.state ?? null) : null
    const transitions = link?.transitions.map(({ object }) => object) ?? []
    run(api.call('behavior/graph/select', { ...of, state, transitions }))
  }

  const show = (machine: number) => run(api.call('behavior/graph/open', { ...of, machine }))
  function open(id: string) {
    const nested = states.find(({ object }) => String(object) === id)?.machine
    if (typeof nested === 'number') show(nested)
  }
  const back = () => run(api.call('behavior/graph/back', of))
  const inOutline = () => {
    const object = view?.state ?? machine
    if (object !== undefined) run(api.call('behavior/navigate', { ...of, object }))
  }
  const cog = (): MenuItem[] => [
    item('HAVOK_Cog_Back', back, { tip: t('HAVOK_GraphView_Back_TT'), disabled: !view?.canGoBack }),
    '-',
    {
      label: t('HAVOK_GraphView_Follow'),
      tip: t('HAVOK_GraphView_Follow_TT'),
      checked: !!view?.follows,
      onselect: () => run(api.call('behavior/graph/follow', { ...of, follows: !view?.follows })),
    },
    item('HAVOK_UsedBy_Show_In_Outline', inOutline, {
      tip: t('HAVOK_GraphView_Show_In_Outline_TT'),
      disabled: machine === undefined,
    }),
  ]

  let plane = $state<ReturnType<typeof NodeGraph<Node>>>()
  function step(to: number) {
    const state = matches[to % matches.length]
    if (!state) return
    at = to % matches.length
    plane?.frame(String(state.object))
    select({ kind: 'node', id: String(state.object) })
  }

  let form = $state.raw<BehaviorForm | null>(null)
  const connect = (from: string, to: string) => {
    if (machine === undefined || from === ANY) return
    form = { kind: 'AddTransition', machine, from: Number(from), to: Number(to) }
  }

  const eventsOf = (transitions: BehaviorGraphTransition[]) => [...new Set(transitions.map(({ event }) => event))]
  /** So many events are named in a tip. */
  const MOST = 40
  const listed = (key: string, events: string[]) =>
    [t(key, events.length), ...events.slice(0, MOST), ...(events.length > MOST ? ['...'] : [])].join('\n')
  function tip({ kind, id }: GraphHit): string | undefined {
    if (kind === 'link') {
      const link = links.get(id)
      const key = link?.isWildcard ? 'HAVOK_GraphView_Wildcards_TT' : 'HAVOK_GraphView_Link_TT'
      return (
        link &&
        listed(
          key,
          link.transitions.map(({ event }) => event),
        )
      )
    }
    const state = states.find(({ object }) => String(object) === id)
    if (!state) return undefined
    if (kind === 'port') return t('HAVOK_GraphView_Out_TT')
    const events = eventsOf(state.wildcards)
    const texts = [state.label, state.generator ?? '']
    if (events.length) texts.push('', listed('HAVOK_GraphView_Wildcards_TT', events))
    return texts.join('\n').trim()
  }
</script>

{#snippet crumb({ object, name, label }: BehaviorCrumb)}
  <button type="button" class="kit-cut" {@attach tooltip(label)} onclick={() => show(object)}>{name}</button>
  <span class="muted">›</span>
{/snippet}

{#snippet node({ state }: Node)}
  {#if state}
    {const events = $derived(eventsOf(state.wildcards))}
    <div class={['title kit-cut', { wanted: wanted.has(String(state.object)), start: state.isStart }]}>
      {state.label}
    </div>
    <div class="line kit-cut">{state.generator ?? '-'}</div>
    {#if events.length}
      <div class="line events kit-cut">
        * {events.slice(0, 2).join(', ')}{events.length > 2 ? ` +${events.length - 2}` : ''}
      </div>
    {/if}
  {:else}
    <div class="title any kit-cut">{t('HAVOK_GraphView_Any_State')}</div>
    <div class="line kit-cut">{t('HAVOK_GraphView_Any_Count', wildcards)}</div>
  {/if}
{/snippet}

{#if form}{#key form}<Form {behavior} {form} onclose={() => (form = null)} />{/key}{/if}

{#if (answer.error && !view) || (found.error && !graph)}
  <ErrorPanel error={answer.error ?? found.error} onretry={() => (answer.refresh(), found.refresh())} />
{:else if view === null}
  <EmptyState title={t('HAVOK_GraphView_No_Behavior')} />
{:else if view}
  <div class="page">
    <div class="top">
      <Menu icon="Cogs" label={t('HAVOK_UI_Options', t('HAVOK_Window_Graph'))} items={cog} />
      <IconButton
        icon="ArrowLeft"
        label={t('HAVOK_Cog_Back')}
        tip={t('HAVOK_GraphView_Back_TT')}
        disabled={!view.canGoBack}
        onclick={back}
      />
      <IconButton
        icon="Sitemap"
        label={t('HAVOK_UsedBy_Show_In_Outline')}
        tip={t('HAVOK_GraphView_Show_In_Outline_TT')}
        disabled={!view.machine}
        onclick={inOutline}
      />
      <span class="name kit-cut">{view.machine?.label ?? t('HAVOK_GraphView_No_Machine')}</span>
    </div>
    {#if view.machine}
      {#if view.path.length}
        <nav aria-label={t('HAVOK_BehaviorView_Path')}>
          {#each view.path as node (node.object)}{@render crumb(node)}{/each}
          <span class="kit-cut">{view.machine.name}</span>
        </nav>
      {/if}
      <div class="top">
        <div class="field">
          <SearchField
            value={event.text}
            exact={event.exact}
            onfilter={(text, exact) => void (event = { text, exact })}
            label={t('HAVOK_GraphView_Highlight_Hint')}
            placeholder={t('HAVOK_GraphView_Highlight_Hint')}
            tip={t('HAVOK_GraphView_Highlight_TT')}
          />
        </div>
        <div class="field">
          <SearchField
            value={find}
            onfilter={(text) => {
              if (text === find) return
              find = text
              step(0)
            }}
            onleave={() => step(at + 1)}
            label={t('HAVOK_GraphView_Find_Hint')}
            placeholder={t('HAVOK_GraphView_Find_Hint')}
            tip={t('HAVOK_GraphView_Find_TT')}
          />
        </div>
        <IconButton
          icon="ArrowDown"
          label={t('HAVOK_GraphView_Find_Next_TT')}
          disabled={!matches.length}
          onclick={() => step(at + 1)}
        />
        {#if find}
          <span class="muted count">
            {t('HAVOK_Script_Find_Count', matches.length ? at + 1 : 0, matches.length)}
          </span>
        {/if}
      </div>
      {#if graph}
        <NodeGraph
          bind:this={plane}
          label={t('HAVOK_Window_Graph')}
          {nodes}
          links={[...links.values()].map(({ link }) => link)}
          {selected}
          scene={String(machine)}
          home={String(view.state ?? states.find(({ isStart }) => isStart)?.object)}
          {node}
          {tip}
          onselect={select}
          onopen={open}
          onconnect={connect}
        />
      {/if}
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

  .top,
  nav {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 0.3rem;
    align-items: center;
    padding: 0.3rem;
  }

  nav {
    padding: 0 0.5rem;
  }

  nav button {
    max-width: 14rem;
    padding: 0.05rem 0.35rem;
    border: 0;
    border-radius: 2px;
    background: var(--ImGui_Button);
    color: var(--kit-text);
  }

  nav button:hover {
    background: var(--ImGui_ButtonHovered);
  }

  .name {
    flex: 1 1 0;
    min-width: 6rem;
  }

  .field {
    flex: 1 1 9rem;
    max-width: 18rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .title {
    height: 1.6rem;
    padding: 0 0.6rem;
    background: var(--ImGui_Selection);
    line-height: 1.6rem;
  }

  .start {
    background: color-mix(in srgb, var(--ImGui_Benefit_Text_Color) 45%, black);
  }

  .wanted {
    background: color-mix(in srgb, var(--ImGui_AliasName_Text) 45%, black);
  }

  .any {
    background: color-mix(in srgb, var(--ImGui_AliasName_Text) 35%, black);
  }

  .line {
    padding: 0 0.6rem;
    color: var(--kit-muted);
    line-height: 1.5rem;
  }

  .events {
    color: var(--ImGui_AliasName_Text);
  }
</style>
