<!-- What is in the model of the view (`ModelContentsView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    confirm,
    EmptyState,
    ErrorPanel,
    IconButton,
    isDialogOpen,
    isTextEntry,
    MenuList,
    pointAnchor,
    Popup,
    t,
    Tree,
    VanillaMark,
    type Anchor,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, keyText, navigate, openTool, saveCurrent } from '$lib/shell'
  import { boundTo } from '$lib/shell/shortcuts.svelte'
  import { linkedView } from '$lib/shell/linked-view'
  import type { ModelJump } from '../../../bindings/ed-model/ui_lists'
  import { checkNow } from '../check-diff/save-check.svelte'
  import type { CharacterScaleModel } from '../../../bindings/ed-model/character_scale'
  import Scale from '../character-scale/Scale.svelte'
  import Header from './Header.svelte'
  import { addMenu, contentsCog, editItems, item, places, saveSettings, type Actions } from './menus'
  import { formsOf } from '../transfer-export/state.svelte'
  import { copyText, isOf, run, useModels, useSettings } from './shared.svelte'

  const models = useModels()
  const { api, view, shared } = models
  const settings = useSettings()
  const title = $derived(t('MODEL_Contents_Header'))
  let list = $state<ReturnType<typeof Tree>>()
  let search = $state.raw({ text: '', exact: false })

  const answer = resource(
    async () => {
      const of = { view: view.view }
      const [state, info] = await Promise.all([api.call('model/view/state', of), api.call('model/contents/info', of)])
      return { state, info }
    },
    {
      outdated: (event, value) =>
        isOf(event, api.id, view.view) ||
        (event.kind === 'doc-changed' &&
          event.project === api.id &&
          event.docs.some((doc) => value?.state.docs.includes(doc))),
    },
  )
  const state_ = $derived(answer.value?.state)
  const info = $derived(answer.value?.info)
  const variantBinder = $derived.by(() => {
    if (!info) return
    const binder = info.path.split('/').at(-1)?.toLowerCase() ?? ''
    return /^(aeg\d{3}_\d{3})\.geombnd\.dcx$/.exec(binder)?.[1] ?? /^(o\d{4}(?:\d\d)?)\.objbnd\.dcx$/.exec(binder)?.[1]
  })
  const variants = resource(async () => (variantBinder ? api.call('map/variant/supported') : false))
  const variantName = $derived(variants.value ? variantBinder : undefined)
  const model = $derived(state_?.model)
  const character = resource(
    async () =>
      /^\/chr\/c\d{4}\.chrbnd(?:\.dcx)?$/i.test(info?.path ?? '')
        ? api.call('model/character-scale/current', view.view)
        : null,
    { outdated: (e) => isOf(e, api.id, view.view) },
  )
  let scaling = $state(false)
  let scale = $state.raw<{ source: CharacterScaleModel; view: number }>()
  const selected = $derived(state_?.selection.length ?? 0)
  $effect(() => view.describe(model?.name ?? ''))

  /** A dummy under its bone has another row than among the dummies. */
  const UNDER_BONE = 2 ** 31
  const objectOf = (row: ListRow) => (row.id >= UNDER_BONE ? row.id - UNDER_BONE : row.id)
  const isModel = (row: ListRow) => row.cells[1] === 'model'

  /** Opens what the last selected object is under. */
  async function reveal() {
    const row = await api.call('model/contents/reveal', { view: view.view })
    if (row !== null) await list?.reveal(row)
  }
  // The backend has already opened the linked object's ancestors. The rebuilt list may still be on its way.
  const jump = $derived(info?.jump)
  let opened = $state<number>()
  const active = $derived(jump && jump.request === opened ? jump.object : undefined)
  const showLink = linkedView(
    api.id,
    () => view.view,
    'model/contents',
    ['model/files', 'model/models', 'model/viewport', 'model/properties'],
    shared,
  )
  async function follow({ request }: ModelJump) {
    const shown = await showLink(request, async (view) => {
      const current = await api.call('model/contents/info', { view })
      return current?.jump?.request === request && jump?.request === request
    })
    if (!shown) return
    if (search.text) search = { ...search, text: '' }
    opened = request
  }
  $effect(() => {
    const target = jump
    if (target && !answer.loading) run(follow(target))
  })
  $effect(() => {
    if (!shared.wanted[view.view]) return
    shared.wanted[view.view] = false
    untrack(() => run(reveal()))
  })
  $effect(() => {
    if (info?.needsVanilla && model) void shared.readVanilla(api, view.view, model.model)
  })
  // With the row that was just clicked
  const edit = (act: () => Promise<unknown>) => run(afterSelecting(act))
  const of = () => ({ view: view.view, objects: null })
  const actions: Actions = {
    add: (what) =>
      edit(() =>
        what === 'dummy'
          ? api.call('model/object/add-dummy', { view: view.view, point: null })
          : api.call(`model/object/add-${what}`, { view: view.view }),
      ),
    duplicate: () => edit(() => api.call('model/object/duplicate', of())),
    remove: () => edit(() => api.call('model/object/delete', of())),
    move: (to) => edit(() => api.call('model/object/move', { ...of(), to })),
    jump: () => edit(reveal),
  }
  const show = (visible: boolean, object: number | null = null, sameKind = false) =>
    run(api.call('model/contents/set-visible', { view: view.view, object, sameKind, visible }))
  // Keep Shift+click, and also honor the user's Apply to All key while it is held.
  const allKeys = new Set<string>()
  const allText = $derived(keyText('Apply_to_All'))
  const eyeTip = $derived(allText ? t('MODEL_Contents_Visibility_Key_TT', allText) : t('MODEL_Contents_Visibility_TT'))
  function hold(event: KeyboardEvent) {
    if (event.isComposing || event.repeat || isDialogOpen()) return
    if (event.target instanceof Element && isTextEntry(event.target)) return
    if (boundTo('Apply_to_All', event)) allKeys.add(event.code)
  }
  function release(event: KeyboardEvent) {
    if (event.key === 'Meta' && navigator.platform.startsWith('Mac')) allKeys.clear()
    else allKeys.delete(event.code)
  }
  function byKind({ ctrlKey, metaKey, shiftKey, altKey }: MouseEvent) {
    if (shiftKey) return true
    for (const code of allKeys) {
      if (boundTo('Apply_to_All', { code, ctrlKey, metaKey, shiftKey, altKey })) return true
    }
    return false
  }
  const viewport = $derived(shared.viewports[view.view])
  const frameViewport = (selection: boolean) => {
    const id = viewport?.id
    if (id !== undefined) edit(() => api.call('model/viewport/frame', { viewport: id, selection }))
  }
  const frame = () => frameViewport(true)
  const pull = () => {
    const id = viewport?.id
    if (id === undefined || !model) return
    edit(async () => {
      const changes = await api.call('model/viewport/pull', id)
      // A deliberate move must be visible even with live property preview switched off.
      if (changes && viewport?.id === id && settings.values.ModelEditor_Viewport_Live_Preview === false) {
        viewport.refresh()
      }
    })
  }
  const inViewport = (row?: ListRow): MenuItem[] => {
    // A right click on an unselected row replaces the selection. Its view state can still be in flight.
    const canPull =
      row && (!row.selected || !state_?.selection.includes(objectOf(row)))
        ? ['Node', 'Dummy', 'Mesh'].includes(row.cells[1] ?? '')
        : state_?.canPull
    return [
      item(row ? 'MODEL_Tools_Action_Frame_Context_Title' : 'MODEL_Tools_Action_Frame_Menu_Title', frame, {
        tip: t('MODEL_Tools_Action_Frame_Menu_TT'),
        shortcut: 'Frame',
        // A selected model root can be framed even with no selected objects.
        disabled: !viewport || (!row && !selected && !state_?.rootSelected),
      }),
      item('MODEL_Tools_Action_Pull_Title', pull, {
        tip: t('MODEL_Tools_Action_Pull_Menu_TT'),
        shortcut: 'Pull',
        disabled: !viewport || !canPull,
      }),
    ]
  }

  defineShortcuts([
    { id: 'Duplicate', context: 'model', run: actions.duplicate },
    { id: 'Delete', context: 'model', run: actions.remove },
    { id: 'Jump', context: 'model', run: actions.jump },
    { id: 'Frame', context: 'model', run: frame },
    { id: 'Pull', context: 'model', run: () => (state_?.canPull ? pull() : false) },
    ...places.map(({ to, key }) => ({ id: key, context: 'model', repeat: true, run: () => actions.move(to) })),
  ])
  defineMenus({
    editor: 'model',
    file: () => saveSettings(settings, model ? () => run(checkNow(api, model.model)) : undefined),
    edit: () => [
      addMenu(actions, !model),
      ...editItems(actions, selected),
      '-',
      item('MODEL_Tools_Action_GoTo_Title', actions.jump, {
        disabled: selected ? false : t('MODEL_Tools_Log_No_Object_Selected'),
        shortcut: 'Jump',
      }),
      '-',
      ...inViewport(),
    ],
  })

  async function reload() {
    const name = info?.name ?? ''
    const isSure =
      !info?.hasChanges ||
      (await confirm({
        title: t('MODEL_Root_Reload_Confirm_Title'),
        text: t('MODEL_Root_Reload_Confirm_Text', name),
        accept: t('MODEL_Root_Reload_Confirm_Yes'),
        danger: true,
      }))
    if (isSure) await api.startTask('model/view/reload', { view: view.view }).done
  }

  const editors = resource(() => api.call('project/editors'))
  const hasFiles = $derived(
    editors.value?.some(({ id, availability }) => id === 'file' && availability.kind === 'Available') ?? false,
  )

  const modelMenu = (): MenuItem[] => [
    item('MODEL_Root_Save', () => run(saveCurrent()), { tip: t('MODEL_Root_Save_TT') }),
    item('MODEL_Root_Reload', () => run(reload()), { tip: t('MODEL_Root_Reload_TT') }),
    item('MODEL_Root_Unload', () => run(api.call('model/view/unload', { view: view.view })), {
      tip: t('MODEL_Root_Unload_TT'),
    }),
    ...(character.value && character.value.doc === model?.model
      ? [
          item(
            'CHRSCALE_Context',
            () => {
              if (character.value && character.value.doc === model?.model) {
                scale = { source: character.value, view: view.view }
                scaling = true
              }
            },
            { tip: t('CHRSCALE_Context_TT', character.value.character) },
          ),
        ]
      : []),
    ...(variantName
      ? [
          item(
            'MAP_AssetVariant_Context',
            () => {
              shared.makeVariant[view.view] = variantName
              openTool('model/variant')
            },
            {
              tip: t(
                'MAP_AssetVariant_Model_Editor_TT',
                variantName.startsWith('o') ? variantName : variantName.toUpperCase(),
              ),
            },
          ),
        ]
      : []),
    '-',
    addMenu(actions, false),
    '-',
    {
      label: t('MODEL_Contents_Context_Info_Header'),
      items: [
        item('MODEL_Contents_Action_Copy_Model_Name', () => copyText(info?.name ?? ''), {
          tip: t('MODEL_Contents_Action_Copy_Model_Name_TT'),
        }),
        item('MODEL_Root_Copy_Path', () => copyText(info?.path ?? ''), {
          tip: t('MODEL_Root_Copy_Path_TT', info?.path ?? ''),
        }),
      ],
    },
    item('MODEL_Root_Show_In_File_Browser', () => navigate(`file/select${info?.path ?? ''}`, api.id), {
      tip: t('MODEL_Root_Show_In_File_Browser_TT'),
      disabled: hasFiles ? false : t('MODEL_Root_File_Browser_Off_TT'),
    }),
  ]
  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row || row.heading) return []
    if (isModel(row)) return modelMenu()
    // The click that opens the menu has selected the row at least
    const edits = [
      addMenu(actions, false),
      '-' as const,
      ...editItems(actions, row.selected ? Math.max(selected, 1) : 1),
      '-' as const,
      ...inViewport(row),
    ]
    return row.cells[1] === 'Dummy' ? [...edits, '-', ...dummyMenu(row)] : edits
  }

  const dummies = resource(async () => api.call('model/dummies/state', { view: view.view, ids: '' }), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  function dummyMenu(row: ListRow): MenuItem[] {
    const own = /\[(-?\d+)\]$/.exec(row.cells[0] ?? '')?.[1] ?? ''
    // A click on a row that wasn't selected has only just selected it
    const all = dummies.value?.selectedIds.map(String) ?? []
    const ids = all.includes(own) ? all : [own]
    const text = ids.length > 3 ? t('MODEL_Dummy_Context_Ids', ids.length) : ids.join(', ')
    const select = async () => {
      await api.call('model/dummies/select', { view: view.view, ids: ids.join(', ') })
      await reveal()
    }
    return [
      {
        label: t('MODEL_Dummy_Context_Select_Same', text),
        tip: t('MODEL_Dummy_Context_Select_Same_TT'),
        onselect: () => run(select()),
      },
      item(
        'MODEL_Dummy_Context_Change',
        () => {
          formsOf(api.id, view.view).dummies.scope = 'Selected'
          openTool('model/dummies')
        },
        { tip: t('MODEL_Dummy_Context_Change_TT') },
      ),
    ]
  }

  interface Dragged {
    object: number
    kind: string
  }
  const isNode = (row: ListRow) => row.cells[1] === 'Node' && !row.heading
  const isDummyThere = (row: ListRow) => row.id >= UNDER_BONE && row.cells[1] === 'Dummy' && !row.heading
  const inHierarchy = $derived(!!settings.values.ModelEditor_Contents_Node_Hierarchy && !search.text)
  const drag = (row: ListRow) =>
    inHierarchy && (isNode(row) || isDummyThere(row))
      ? { data: { object: objectOf(row), kind: row.cells[1] } as Dragged, label: row.cells[0] ?? '' }
      : undefined
  const over = (data: unknown, row: ListRow | undefined, where: string) => {
    const { object, kind } = data as Dragged
    if (!row || where !== 'into') return false
    if (row.heading) return kind === 'Node' && row.cells[1] === 'Node'
    return isNode(row) && row.id !== object
  }
  let pointer = { x: 0, y: 0 }
  /** A dummy has two links to bones: which one is meant is asked. */
  let dropped = $state.raw<{ items: MenuItem[]; anchor: Anchor }>()
  function drop(data: unknown, row: ListRow | undefined) {
    const { object, kind } = data as Dragged
    if (!row) return
    const args = { view: view.view, object, bone: row.heading ? null : row.id }
    // The other bone can be closed
    if (kind === 'Node') return run(api.call('model/object/reparent', args).then(reveal))
    const bone = row.cells[0] ?? ''
    const link = (text: string, command: 'attach' | 'reparent'): MenuItem => ({
      label: t(text, bone),
      tip: t(`${text}_TT`),
      onselect: () => run(api.call(`model/object/${command}`, args)),
    })
    dropped = {
      items: [link('MODEL_Contents_Drop_Dummy_Attach', 'attach'), link('MODEL_Contents_Drop_Dummy_Parent', 'reparent')],
      anchor: pointAnchor(pointer.x, pointer.y),
    }
  }
</script>

<svelte:window
  onpointerupcapture={(event) => (pointer = { x: event.clientX, y: event.clientY })}
  onkeydowncapture={hold}
  onkeyupcapture={release}
  onblur={() => allKeys.clear()}
/>

{#snippet entry(row: ListRow)}
  {const [label, kind, hidden, unsaved] = $derived(row.cells)}
  <span class={['label', { hidden, none: row.heading && row.open === null && !search.text }]}>
    <VanillaMark status={row.vanilla}>{label}{unsaved ? '*' : ''}</VanillaMark>
  </span>
  {#if !row.heading && kind !== 'model'}
    <span class="eye">
      <IconButton
        icon={hidden ? 'EyeSlash' : 'Eye'}
        label={t('MODEL_Contents_Visibility', label ?? '')}
        tip={eyeTip}
        onclick={(event) => show(!!hidden, objectOf(row), byKind(event))}
      />
    </span>
  {/if}
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else}
  <div class="panel">
    <Header
      {title}
      cog={() => contentsCog(settings, show, !model, viewport?.refresh)}
      tip={t('MODEL_Contents_Search_TT')}
      onsearch={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Eye"
        label={t('MODEL_Contents_Toggle_Show_All')}
        tip={t('MODEL_Contents_Toggle_Show_All_TT')}
        disabled={!model}
        onclick={() => show(true)}
      />
      <IconButton
        icon="EyeSlash"
        label={t('MODEL_Contents_Toggle_Hide_All')}
        tip={t('MODEL_Contents_Toggle_Hide_All_TT')}
        disabled={!model}
        onclick={() => show(false)}
      />
    </Header>
    {#if state_?.loading}
      <p>{t('MODEL_Contents_Loading', state_.loading.name)}</p>
    {:else if info}
      <p>{t(info.hasCollision ? 'MODEL_Contents_Has_Collision_Hint' : 'MODEL_Contents_Lacks_Collision_Hint')}</p>
    {/if}
    <Tree
      bind:this={list}
      source="model/contents"
      {active}
      args={{ view: view.view, ...search }}
      label={title}
      typing={false}
      row={entry}
      outdated={models.outdated(true)}
      ontoggle={(row, open) => run(api.call('model/contents/fold', { view: view.view, row: row.id, open }))}
      onactivate={(row) => frameViewport(!isModel(row))}
      {menu}
      {drag}
      {over}
      ondrop={drop}
    >
      {#snippet empty()}
        {#if state_ && !model && !state_.loading}<EmptyState title={t('MODEL_Contents_No_Flver_Hint')} />{/if}
      {/snippet}
    </Tree>
  </div>
{/if}

{#if dropped}
  {const { items, anchor } = $derived(dropped)}
  <Popup open {anchor} onclose={() => (dropped = undefined)}>
    <MenuList {items} label={title} onclose={() => (dropped = undefined)} />
  </Popup>
{/if}

{#if scaling && scale}
  <Scale bind:open={scaling} source={scale.source} view={scale.view} />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  p {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
    color: var(--kit-muted);
  }

  .label {
    flex: 1 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hidden,
  .none {
    color: var(--kit-muted);
  }

  .eye {
    flex: none;
  }
</style>
