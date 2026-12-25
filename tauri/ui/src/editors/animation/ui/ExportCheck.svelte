<!-- What may be wrong with the clips that are about to be written (`AnimationExportCheck.cs`). -->
<script lang="ts">
  import { Button, Dialog, t } from '$lib/kit'
  import type { AnimationExportWarning } from '../../../bindings/ed-animation/page'

  interface Props {
    found: AnimationExportWarning[]
    onexport: () => Promise<unknown>
    /** One of the clips, to be mended first. */
    onselect: (clip: number) => void
    onclose: () => void
  }
  let { found, onexport, onselect, onclose }: Props = $props()

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })
  function show(clip: number) {
    open = false
    onselect(clip)
  }
</script>

<Dialog
  bind:open
  title={t('ANIM_Export_Check_Title')}
  apply={t('ANIM_Export_Check_Export')}
  cancel={t('ANIM_Export_Check_Cancel')}
  width={40}
  onapply={() => {
    // The progress of the export is in the status line
    void onexport()
  }}
>
  <p>{t('ANIM_Export_Check_Text', found.length)}</p>
  <ul>
    {#each found as { clip, name, warnings } (clip)}
      <li>
        <Button tip={t('ANIM_Export_Check_Go_TT')} onclick={() => show(clip)}>{name}</Button>
        {#each warnings as warning (warning)}<p class="warning">{warning}</p>{/each}
      </li>
    {/each}
  </ul>
</Dialog>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  ul {
    max-height: 24rem;
    margin: 0.6rem 0 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  li {
    margin-bottom: 0.6rem;
  }

  .warning {
    padding: 0.2rem 0 0 1rem;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
