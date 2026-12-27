<!-- One button per editor, as `EditorRail.cs`. Dragging with Ctrl, or Command on a Mac, changes the order. -->
<script lang="ts">
  import { drag, Icon, t, tooltip } from '$lib/kit'
  import type { EditorInfo } from './define'
  import { moved, projectEditor, settingsEditor } from './editors'
  import { setSetting, settings, shell } from './state.svelte'

  const labels = $derived(settings.Interface_Editor_Rail_Text_Labels)
  const scale = $derived(Math.min(Math.max(settings.Interface_Editor_Rail_Icon_Scale || 1, 0.5), 3))
  /** The order while a button is dragged. */
  let order = $state.raw<string[]>()
  let dragged = $state<string>()
  let list = $state<HTMLElement>()

  const saved = $derived(settings.Interface_Editor_Rail_Order)
  const shown = $derived.by(() => {
    const all = shell.available
    return order ? all.toSorted((a, b) => order!.indexOf(a.id) - order!.indexOf(b.id)) : all
  })
  // The groups would mean nothing in another order
  const own = $derived(order !== undefined || saved.length > 0)

  function over(y: number): string | undefined {
    const buttons = [...(list?.querySelectorAll<HTMLElement>('[data-rail]') ?? [])]
    return buttons.find((button) => {
      const box = button.getBoundingClientRect()
      return y >= box.top && y < box.bottom
    })?.dataset.rail
  }

  // On a Mac a click with Ctrl is a right click
  const isMove = (event: MouseEvent) => event.ctrlKey || event.metaKey

  const reorder = (id: string) =>
    drag({
      cursor: 'ns-resize',
      start: isMove,
      move: ({ y }) => {
        dragged = id
        const target = over(y)
        if (target && target !== id) order = moved(order ?? saved, id, target)
      },
      end: () => {
        if (order) setSetting({ Interface_Editor_Rail_Order: order })
        order = dragged = undefined
      },
      cancel: () => (order = dragged = undefined),
    })

  function tip(editor: EditorInfo, loading: boolean, unsaved: number): string {
    const lines = labels ? [] : [t(editor.title)]
    if (loading) lines.push(t('EDITOR_Editor_Is_Loading'))
    if (unsaved) lines.push(t('INTERFACE_Rail_Unsaved_Files', unsaved))
    return lines.join('\n')
  }

  function color(id: string): string | undefined {
    const own = settings.Interface_Editor_Rail_Colors?.[id]
    return own && `rgb(${own.X * 100}% ${own.Y * 100}% ${own.Z * 100}%)`
  }

  function key(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (!step) return
    const all = [...event.currentTarget.querySelectorAll<HTMLElement>('button')]
    all[all.indexOf(document.activeElement as HTMLElement) + step]?.focus()
    event.preventDefault()
    event.stopPropagation()
  }
</script>

{#snippet button(editor: EditorInfo)}
  {const active = $derived(shell.editor === editor.id)}
  {const loading = $derived(!!editor.category && shell.stateOf(editor.id)?.kind === 'Loading')}
  {const unsaved = $derived(editor.category ? shell.unsavedIn(editor.id) : 0)}
  <button
    type="button"
    class={{ active, loading, dragged: dragged === editor.id }}
    data-rail={editor.category ? editor.id : undefined}
    aria-label={t(editor.title)}
    aria-current={active ? 'page' : undefined}
    style:color={loading ? undefined : color(editor.id)}
    onclick={(event) => {
      if (!isMove(event) || !editor.category) shell.activate(editor.id)
    }}
    {@attach tooltip(tip(editor, loading, unsaved) || undefined)}
    {@attach editor.category ? reorder(editor.id) : undefined}
  >
    {#if labels}<span class="name">{t(editor.title)}</span>{:else}<Icon name={editor.icon} />{/if}
    {#if unsaved}<span class="mark"></span>{/if}
  </button>
{/snippet}

<!-- The arrow keys go from one button to the next -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<nav class={['rail', { labels }]} style:--scale={labels ? 1 : scale} aria-label={t('SHELL_Editors')} onkeydown={key}>
  {@render button(projectEditor)}
  <div class="editors" bind:this={list}>
    {#each shown as editor, at (editor.id)}
      {#if own ? at === 0 : editor.category !== (shown[at - 1]?.category ?? 'Project')}<hr />{/if}
      {@render button(editor)}
    {/each}
  </div>
  <hr />
  {@render button(settingsEditor)}
</nav>

<style>
  .rail {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.3rem;
    overflow: hidden auto;
    scrollbar-width: none;
    border-right: 1px solid var(--kit-line);
    background: var(--ImGui_MainBg);
  }

  .editors {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  hr {
    width: 100%;
    margin: 0.1rem 0;
    border: 0;
    border-top: 1px solid var(--kit-line);
  }

  button {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: calc(2.3rem * var(--scale));
    height: calc(2.3rem * var(--scale));
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--kit-text);
    font: inherit;
    font-size: calc(1.15rem * var(--scale));
  }

  .labels button {
    justify-content: flex-start;
    width: auto;
    height: 1.9rem;
    padding: 0 1.4rem 0 0.7rem;
    font-size: inherit;
    white-space: nowrap;
  }

  button:hover {
    background: var(--ImGui_Button_Hovered);
  }

  button:focus-visible {
    outline-offset: -1px;
  }

  .active {
    background: var(--ImGui_Selection);
    box-shadow: inset 0.2rem 0 var(--ImGui_Input_CheckMark);
  }

  .loading {
    color: var(--kit-muted);
    opacity: 0.6;
  }

  .dragged {
    outline: 1px solid var(--ImGui_Input_CheckMark);
    outline-offset: -1px;
  }

  .mark {
    position: absolute;
    top: 0.25rem;
    right: 0.25rem;
    width: 0.45rem;
    height: 0.45rem;
    border-radius: 50%;
    background: var(--ImGui_Warning_Text_Color);
  }

  .labels .mark {
    top: calc(50% - 0.22rem);
    right: 0.45rem;
  }
</style>
