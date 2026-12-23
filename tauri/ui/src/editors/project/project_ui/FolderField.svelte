<!-- The project's folder or the game's, with the ways to choose it. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { platform } from '$lib/api'
  import { Button, TextField, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { FormCheck, Game } from '../../../bindings/ed-project/project_ui'
  import Field from './Field.svelte'
  import { cleanPath, pickFolder, type FolderKind } from './projects.svelte'

  interface Props {
    kind: FolderKind
    title: string
    value: string
    game: Game | undefined
    check: FormCheck | undefined
    /** What the value belongs to. */
    target: string
    onchange: (path: string, target: string) => void
    /** More buttons. */
    children?: Snippet
  }

  let { kind, title, value, game, check, target, onchange, children }: Props = $props()

  const isData = $derived(kind === 'data')
  const text = $derived(isData ? 'Data_Directory' : 'Project_Directory')
  const exists = $derived(isData ? check?.hasDataFolder : check?.hasProjectFolder)
  const tip = $derived.by(() => {
    if (!isData) return t('PROJECT_Configuration_Header_Project_Directory_TT')
    const which = game?.folder === 'DES' || game?.folder === 'BB' ? game.folder : 'Default'
    const base = 'PROJECT_Configuration_Header_Data_Directory_TT'
    return t(`${base}_Base`) + t(`${base}_${which}`)
  })

  async function pick() {
    const mine = target
    const path = await pickFolder(kind, exists ? value : '')
    if (path !== null) onchange(path, mine)
  }
</script>

<Field {title} {tip} field={isData ? 'DataPath' : 'ProjectPath'} problems={check?.problems}>
  <TextField
    {value}
    {target}
    label={title}
    placeholder={t(`PROJECT_Configuration_${text}_Path_Hint`)}
    oncommit={(path, target) => onchange(cleanPath(path), target)}
  />
  <div class="buttons">
    <Button
      icon="FolderOpen"
      tip={t(`PROJECT_Configuration_Action_Select_${text}_TT`)}
      onclick={() => void pick().catch(report)}
    >
      {t(`PROJECT_Configuration_Action_Select_${text}`)}
    </Button>
    <Button
      tip={t(`PROJECT_Configuration_Action_Open_${text}_TT`)}
      disabled={!exists}
      onclick={() => void platform.openFolder(value).catch(report)}
    >
      {t(`PROJECT_Configuration_Action_Open_${text}`)}
    </Button>
    {#if isData && game?.installed}
      {const installed = $derived(game.installed)}
      <Button
        icon="Steam"
        tip={t('PROJECT_Configuration_Action_Use_Steam_Data_Directory_TT', installed)}
        disabled={installed === value}
        onclick={() => onchange(installed, target)}
      >
        {t('PROJECT_Configuration_Action_Use_Steam_Data_Directory')}
      </Button>
    {/if}
    {@render children?.()}
  </div>
</Field>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
