<script lang="ts">
  import { Button, t } from '$lib/kit'
  import { keyText, settingsOf } from '$lib/shell'
  const mode = settingsOf(['Viewport_Gizmo_Mode'])
  const modes = [
    ['CUTSCENE_Gizmo_Translate', 'Cycle_Gizmo_Translation_Mode'],
    ['CUTSCENE_Gizmo_Rotate', 'Cycle_Gizmo_Rotation_Mode'],
  ] as const
</script>

<div class="modes">
  {#each modes as [label, key], id (key)}
    {const active = $derived((mode.values.Viewport_Gizmo_Mode === 1 ? 1 : 0) === id)}
    <Button
      primary={active}
      aria-pressed={active}
      tip={t('CUTSCENE_Gizmo_Mode_TT', t(label), keyText(key))}
      onclick={() => mode.set({ Viewport_Gizmo_Mode: id })}
    >
      {t(label)}
    </Button>
  {/each}
</div>

<style>
  .modes {
    display: flex;
    gap: 0.3rem;
    flex-wrap: wrap;
  }
</style>
