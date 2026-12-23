<!-- The editors a project loads. Those this version doesn't have keep their value for the C# program. -->
<script lang="ts">
  import { Button, Checkbox, t } from '$lib/kit'
  import type { Game } from '../../../bindings/ed-project/project_ui'
  import { editor, editorSwitches } from './projects.svelte'

  interface Props {
    game: Game | undefined
    isOn: (editor: string) => boolean
    materialData: boolean
    onchange: (changed: Record<string, boolean>) => void
  }

  let { game, isOn, materialData, onchange }: Props = $props()

  const written = $derived(editor.games?.written ?? [])
  // Without a game all are possible still
  const supports = (id: string) => !game || game.editors.includes(id)
  const usable = $derived(editorSwitches.map(([id]) => id).filter((id) => written.includes(id) && supports(id)))
  const all = (on: boolean) => onchange(Object.fromEntries(usable.map((id) => [id, on])))
  const base = 'PROJECT_Configuration_Checkbox'
</script>

{#if usable.length > 1}
  <div class="buttons">
    <Button tip={t('PROJECT_Configuration_Action_Enable_All_Editors_TT')} onclick={() => all(true)}>
      {t('PROJECT_Configuration_Action_Enable_All_Editors')}
    </Button>
    <Button tip={t('PROJECT_Configuration_Action_Disable_All_Editors_TT')} onclick={() => all(false)}>
      {t('PROJECT_Configuration_Action_Disable_All_Editors')}
    </Button>
  </div>
{/if}
<div class="switches">
  {#each editorSwitches as [id, text] (id)}
    <Checkbox
      checked={supports(id) && isOn(id)}
      disabled={!supports(id) ? t(`${base}_Unsupported_TT`) : !written.includes(id) && t('PROJECT_Editor_Not_Written')}
      tip={supports(id) ? t(`${base}_${text}_TT`) : undefined}
      onchange={(on) => onchange({ [id]: on })}
    >
      {t(`${base}_${text}`)}
    </Checkbox>
  {/each}
  <Checkbox checked={materialData} disabled={t('PROJECT_Editor_Not_Written')} tip={t(`${base}_Material_Data_TT`)}>
    {t(`${base}_Material_Data`)}
  </Checkbox>
</div>

<style>
  .buttons {
    display: flex;
    gap: 0.4rem;
  }

  .switches {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr));
    gap: 0 0.8rem;
  }
</style>
