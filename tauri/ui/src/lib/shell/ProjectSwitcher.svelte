<!-- The project whose editors are shown, and the way to the other open ones. -->
<script lang="ts">
  import { Icon, Menu, t, type MenuItem } from '$lib/kit'
  import { PROJECT } from './editors'
  import { report } from './report'
  import { shell } from './state.svelte'
  import { closeProject, reloadProject } from './unsaved.svelte'

  const project = $derived(shell.project)

  const items = (): MenuItem[] => [
    ...shell.open.map((open): MenuItem => {
      const count = shell.unsaved.get(open.id)?.length ?? 0
      return {
        label: open.name,
        icon: open.id === shell.selected ? 'Check' : undefined,
        shortcut:
          open.state === 'Loading' ? t('KIT_Loading') : count ? t('INTERFACE_Rail_Unsaved_Files', count) : undefined,
        onselect: () => void shell.select(open.id).catch(report),
      }
    }),
    ...(shell.open.length ? ['-' as const] : []),
    ...(project
      ? [
          {
            label: t('SHELL_Reload_Project'),
            icon: 'Refresh' as const,
            onselect: () => void reloadProject(project).catch(report),
          },
          {
            label: t('SHELL_Close_Project'),
            icon: 'Times' as const,
            onselect: () => void closeProject(project).catch(report),
          },
          '-' as const,
        ]
      : []),
    { label: t('PROJECT_Editor_Title'), icon: 'Home', onselect: () => void shell.activate(PROJECT) },
  ]
</script>

<div class="switcher">
  <Menu plain {items} label={t('SHELL_Projects')}>
    <span class="name">
      <span class="kit-cut">{project?.name ?? t('SHELL_No_Project')}</span>
      {#if project && shell.unsaved.get(project.id)?.length}<span class="mark"></span>{/if}
      <Icon name="CaretDown" />
    </span>
  </Menu>
</div>

<style>
  .switcher {
    display: flex;
    max-width: 18rem;
  }

  .switcher :global(button) {
    height: 100%;
    padding: 0 0.6rem;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-weight: 600;
  }

  .mark {
    flex: none;
    width: 0.45rem;
    height: 0.45rem;
    border-radius: 50%;
    background: var(--ImGui_Warning_Text_Color);
  }
</style>
