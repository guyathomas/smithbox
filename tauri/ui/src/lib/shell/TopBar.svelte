<!-- The menus of the shown editor, and what the program is doing. -->
<script lang="ts">
  import { onAnyEvent, platform } from '$lib/api'
  import { MenuBar, t, type MenuItem } from '$lib/kit'
  import type { Steps } from '../../bindings/sb-edit/save_undo'
  import { menus as defined, panelsOf, type Context } from './define'
  import { groupBy } from './group'
  import LogLine from './LogLine.svelte'
  import Notice from './Notice.svelte'
  import ProjectSwitcher from './ProjectSwitcher.svelte'
  import Updates from './Updates.svelte'
  import { report } from './report'
  import { activeContext, redo, saveAll, saveCurrent, settings, shell, undo } from './state.svelte'
  import { keyText } from './shortcuts.svelte'
  import TaskStatus from './TaskStatus.svelte'
  import { exitProgram } from './unsaved.svelte'

  const context = $derived(activeContext())
  const more = $derived(
    [...defined.values()].filter((one) => one.editor === shell.editor && (!one.owner || one.owner.current)),
  )

  const project = $derived(context?.api?.id)
  const notices = $derived(more.flatMap(({ notice }) => notice ?? []))

  /** Of the active history, for the names in the menu. */
  let steps = $state.raw<Steps>()
  let round = 0
  async function ask() {
    const mine = ++round
    const now = context
    if (!now?.api) {
      steps = undefined
      return
    }
    const answer = await now.api.call('edit/steps', now.history).catch(() => undefined)
    if (mine === round) steps = answer
  }
  $effect(() => {
    void ask()
    return () => round++
  })
  $effect(() =>
    onAnyEvent((event) => {
      if (!context?.api || !('project' in event) || event.project !== context.api.id) return
      const history =
        event.kind === 'doc-changed' && event.cause.kind !== 'Replace'
          ? event.cause.history
          : event.kind === 'view-changed' && event.change === 'History'
            ? event
            : undefined
      if (history?.editor === context.history.editor && history.view === context.history.view) void ask()
      else if (event.kind === 'doc-changed' && event.cause.kind === 'Replace') void ask()
    }),
  )

  const act = (run: () => Promise<unknown>) => () => void run().catch(report)
  const own = (which: 'file' | 'edit' | 'view'): MenuItem[] => {
    if (!context) return []
    const items = more.flatMap((one) => one[which]?.(context) ?? [])
    return items.length ? ['-', ...items] : []
  }

  function file(): MenuItem[] {
    const project = shell.selected !== null
    return [
      ...(context?.api
        ? [
            {
              label: t('EDITOR_Menubar_Action_Save'),
              icon: 'FloppyO' as const,
              shortcut: keyText('Save'),
              onselect: act(saveCurrent),
            },
          ]
        : []),
      {
        label: t('EDITOR_Menubar_Action_SaveAll'),
        tip: t('EDITOR_Menubar_Action_SaveAll_TT'),
        disabled: !project,
        onselect: act(saveAll),
      },
      ...own('file'),
      '-',
      { label: t('SHELL_Exit'), onselect: act(exitProgram) },
    ]
  }

  function edit(): MenuItem[] {
    const [back, forth] = [steps?.undo[0], steps?.redo[0]]
    const label = (key: string, name: string | undefined) => (name ? `${t(key)}: ${name}` : t(key))
    return [
      {
        label: label('EDITOR_Menubar_Action_Undo', back?.name),
        icon: 'Undo',
        shortcut: keyText('Undo'),
        disabled: steps?.refused ?? !back,
        onselect: act(undo),
      },
      {
        label: label('EDITOR_Menubar_Action_Redo', forth?.name),
        icon: 'Repeat',
        shortcut: keyText('Redo'),
        disabled: steps?.refused ?? !forth,
        onselect: act(redo),
      },
      ...own('edit'),
    ]
  }

  function view(): MenuItem[] {
    const dock = shell.dock
    if (!dock) return []
    const all = panelsOf(dock.pages).filter(
      ([, { games }]) => !games || games.includes(shell.gameOf(shell.selected) ?? 0),
    )
    const shown = all.length > 1 ? all.filter(([, panel]) => panel.closable !== false) : []
    const items: MenuItem[] = [
      ...shown.map(([id, panel]): MenuItem => ({
        label: t(panel.title),
        checked: dock.isOpen(id),
        shortcut: id.endsWith('/tools') ? keyText('Toggle_Tools_Menu') : undefined,
        onselect: () => dock.toggle(id),
      })),
      ...(dock.canAddView
        ? [
            ...(shown.length ? ['-' as const] : []),
            { label: t('EDITOR_Add_New_View'), onselect: act(() => dock.addView()) },
            {
              label: t('EDITOR_Close_Current_View'),
              disabled: dock.views.length < 2,
              onselect: act(() => dock.closeView()),
            },
          ]
        : []),
      ...own('view'),
      ...(all.length > 1 ? (['-', { label: t('SHELL_Reset_Layout'), onselect: () => dock.reset() }] as const) : []),
    ]
    // There may be nothing before the first line
    return items[0] === '-' ? items.slice(1) : items
  }

  /** Those with the same label are one menu, in the order they were defined, with a line between the parts. */
  function ownMenus(context: Context) {
    const byLabel = groupBy(
      more.flatMap(({ more = [] }) => more),
      ({ label }) => label,
    )
    return [...byLabel].map(([label, parts]) => ({
      label: t(label),
      items: () =>
        parts
          .map(({ items }) => items(context))
          .filter((items) => items.length)
          .flatMap((items, index) => (index ? ['-' as const, ...items] : items)),
    }))
  }

  let updates = $state(false)
  const link = (key: string) => () => void platform.openLink(t(key)).catch(report)
  const help = (): MenuItem[] => [
    { label: t('HELP_Action_Go_To_Wiki'), tip: t('HELP_Action_Go_To_Wiki_TT'), onselect: link('HELP_Wiki_Link') },
    { label: t('HELP_Action_Go_To_Github'), tip: t('HELP_Action_Go_To_Github_TT'), onselect: link('HELP_Github_Link') },
    { label: t('SHELL_Release_Check'), onselect: () => (updates = true) },
    ...(shell.crashLogs
      ? [
          {
            label: t('EDITOR_Fault_Open_Folder'),
            tip: t('EDITOR_Fault_Open_Folder_TT'),
            onselect: () => void platform.openFolder(shell.crashLogs).catch(report),
          },
        ]
      : []),
    '-',
    { heading: t('HELP_Current_Version', shell.version) },
  ]

  const menus = $derived([
    { label: t('EDITOR_Menubar_Header_File'), items: file },
    ...(context?.api ? [{ label: t('EDITOR_Menubar_Header_Edit'), items: edit }] : []),
    ...(shell.dock && view().length ? [{ label: t('EDITOR_Menubar_Header_View'), items: view }] : []),
    ...(context ? ownMenus(context) : []),
    { label: t('PROGRAM_Menu_Header_Help'), items: help },
  ])
</script>

<header class="bar">
  <ProjectSwitcher />
  <MenuBar label={t('SHELL_Menu')} {menus} />
  {#if project !== undefined}
    {#key project}
      {#each notices as load (load)}<Notice {load} {project} />{/each}
    {/key}
  {/if}
  <div class="logs">
    {#if settings.Logger_Enable_Action_Log}<LogLine name="actions" />{/if}
    {#if settings.Logger_Enable_Warning_Log}<LogLine name="warnings" />{/if}
  </div>
  <TaskStatus />
</header>

{#if updates}
  <Updates bind:open={updates} />
{/if}

<style>
  .bar {
    display: flex;
    flex: none;
    height: 1.9rem;
    border-bottom: 1px solid var(--kit-line);
    background: var(--ImGui_MenuBarBg);
  }

  .bar > :global([role='menubar']) {
    align-items: center;
  }

  .logs {
    display: flex;
    flex: 1 100 16rem;
    align-items: center;
    min-width: 0;
    margin-left: 0.8rem;
    overflow: hidden;
  }
</style>
