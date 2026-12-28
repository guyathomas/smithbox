<script lang="ts">
  import { t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { Character } from '../../../bindings/ed-cutscene/viewport'
  import Gizmo from './Gizmo.svelte'
  import { bones, status } from './status'

  let { actor }: { actor: Character } = $props()
  const options = settingsOf(['CutsceneEditor_Look_Through_Camera'])
  const none = $derived(t('CUTSCENE_Properties_None'))
</script>

<div class="actor">
  <dl>
    <dt>{t('CUTSCENE_Properties_Model')}</dt>
    <dd>{actor.model ?? none}</dd>
    <dt>{t('CUTSCENE_Properties_State')}</dt>
    <dd>{status(actor.state)}</dd>
    <dt>{t('CUTSCENE_Properties_Bones')}</dt>
    <dd>{bones(actor.bones, actor.state)}</dd>
    {#if actor.cast}
      {const cast = $derived(actor.cast)}
      <dt>{t('CUTSCENE_Properties_Map_Part')}</dt>
      <dd>{cast.map} · {cast.part}</dd>
      <dt>{t('CUTSCENE_Properties_Npc_Param')}</dt>
      <dd>
        {cast.npcParam > 0 ? cast.npcParam : none}{cast.npcParam > 0 && cast.masks !== null
          ? t('CUTSCENE_Properties_Masks', cast.masks)
          : ''}
      </dd>
      {#if cast.charaInit !== null}
        <dt>{t('CUTSCENE_Properties_Chara_Init')}</dt>
        <dd>{cast.charaInit >= 0 ? cast.charaInit : none}</dd>
      {/if}
    {:else if actor.player || actor.model?.toLowerCase().startsWith('c')}
      <dt>{t('CUTSCENE_Properties_Map_Part')}</dt>
      <dd>{t(actor.player ? 'CUTSCENE_Properties_Player' : 'CUTSCENE_Properties_No_Map_Part')}</dd>
    {/if}
  </dl>
  {#if actor.movable}
    <h3>{t('CUTSCENE_Actor_Move_Header')}</h3>
    <Gizmo />
    <p>
      {t(
        options.values.CutsceneEditor_Look_Through_Camera
          ? 'CUTSCENE_Actor_Move_Look_Through'
          : 'CUTSCENE_Actor_Move_Hint',
      )}
    </p>
  {/if}
</div>

<style>
  .actor {
    padding: 0.4rem;
    font-size: inherit;
    max-height: 45%;
    overflow: auto;
    overflow-wrap: anywhere;
  }
  dl {
    display: grid;
    grid-template-columns: minmax(min-content, 1fr) 2fr;
    gap: 0.25rem;
    margin: 0;
  }
  dd {
    margin: 0;
  }
  dt,
  p {
    color: var(--ImGui_TextDisabled_Color);
  }
  h3,
  p {
    margin: 0.4rem 0;
    font-size: inherit;
  }
</style>
