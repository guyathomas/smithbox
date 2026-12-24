<!-- Scripts to run with one click, kept in the settings (`MassEditToolMenu.DisplayQuickCommands`). -->
<script lang="ts">
  import { callApp } from '$lib/api'
  import { Button, IconButton, NumberField, SearchField, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import { settingsOf, wholeNumber } from '../ui_shell_lists/shared'
  import { pageOfCommands } from './filter'
  import Section from './Section.svelte'
  import type { MassEditPage } from './state.svelte'

  interface Props {
    page: MassEditPage
    /** Why none can be run now. */
    busy: string | false
    run: (script: string) => unknown
  }

  let { page, busy, run }: Props = $props()

  const settings = settingsOf(['ParamEditor_MassEdit_QuickCommands', 'ParamEditor_MassEdit_QuickCommands_PageCount'])
  const commands = $derived(settings.values.ParamEditor_MassEdit_QuickCommands ?? [])
  const size = $derived(settings.values.ParamEditor_MassEdit_QuickCommands_PageCount ?? 10)
  const shown = $derived(pageOfCommands(commands, page.commandFilter, size, page.commandPage))

  /** From what is there now, or a list that isn't loaded yet would be lost. */
  async function change(how: (commands: string[]) => string[]) {
    const now = await callApp('settings/get', { keys: ['ParamEditor_MassEdit_QuickCommands'] })
    settings.set({ ParamEditor_MassEdit_QuickCommands: how(now.ParamEditor_MassEdit_QuickCommands ?? []) })
  }

  export function add(script: string) {
    change((commands) => [...commands, script]).catch(report)
  }

  function remove(index: number, command: string) {
    change((commands) => commands.filter((one, at) => at !== index || one !== command)).catch(report)
  }

  function resize(text: string) {
    const size = wholeNumber(text)
    if (size !== undefined && size > 0) settings.set({ ParamEditor_MassEdit_QuickCommands_PageCount: size })
  }

  function filter(text: string) {
    page.commandFilter = text
    page.commandPage = 0
  }
</script>

<Section
  title={t('PARAM_MassEdit_Header_Quick_Commands')}
  tip={t('PARAM_MassEdit_Header_Quick_Commands_TT')}
  bind:open={page.showCommands}
>
  {#if page.showCommands && commands.length}
    <div class="top">
      <div class="search">
        <SearchField value={page.commandFilter} onfilter={filter} label={t('PARAM_MassEdit_Quick_Commands_Filter')} />
      </div>
      <div class="size">
        <NumberField
          value={String(size)}
          oncommit={resize}
          label={t('PARAM_MassEdit_Page_Count_TT')}
          {@attach tooltip(t('PARAM_MassEdit_Page_Count_TT'))}
        />
      </div>
      <IconButton
        icon="ChevronLeft"
        label={t('PARAM_MassEdit_Page_Back')}
        disabled={shown.page === 0}
        onclick={() => (page.commandPage = shown.page - 1)}
      />
      <IconButton
        icon="ChevronRight"
        label={t('PARAM_MassEdit_Page_Forward')}
        disabled={shown.page === shown.pages - 1}
        onclick={() => (page.commandPage = shown.page + 1)}
      />
      <span role="status">{t('PARAM_MassEdit_Current_Page', shown.page + 1)}</span>
    </div>
    <ul>
      {#each shown.entries as { command, index, label } (index)}
        <li>
          <IconButton
            icon="Minus"
            label={t('PARAM_MassEdit_Quick_Command_Remove')}
            onclick={() => remove(index, command)}
          />
          <Button disabled={busy} tip={command} onclick={() => run(command)}>{label}</Button>
        </li>
      {/each}
    </ul>
  {/if}
</Section>

<style>
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }

  .search {
    display: flex;
    flex: 1 1 8rem;
  }

  .size {
    width: 4rem;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }
</style>
