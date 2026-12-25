<!-- Adds a texture, model or animation from a file to the binders of the effect. The next save writes it. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type DocId } from '$lib/api'
  import { Button, Dialog, t, TextField } from '$lib/kit'
  import type { FxResourceKind } from '../../../bindings/ed-fx/ui_tree'
  import type { Effects } from '../ui/shared.svelte'

  interface Props {
    effects: Effects
    doc: DocId
    file: { path: string; id: number; free: number; kind: FxResourceKind }
    textureType: string | null
    /** The number that the value is now. */
    current: number
    onimported: (id: number) => Promise<unknown>
    onclose: () => void
  }
  let { effects, doc, file, textureType, current, onimported, onclose }: Props = $props()

  let open = $state(true)
  let typed = $state(untrack(() => String(file.id)))
  const id = $derived(/^\s*\d{1,10}\s*$/.test(typed) && Number(typed) <= 0x7fffffff ? Number(typed) : 0)
  const wanted = $derived({ doc, kind: file.kind, id, textureType })
  const plan = resource(() => (id > 0 ? effects.api.call('fx/resource/plan', wanted) : Promise.resolve(null)))
  const note = $derived(
    file.kind === 'Model'
      ? t('FX_Inspector_Resource_Import_Model_Textures')
      : file.kind === 'Animation'
        ? t('FX_Inspector_Resource_Import_Animation_Note')
        : undefined,
  )
  $effect(() => {
    if (!open) onclose()
  })

  async function apply() {
    const number = id
    await effects.api.startTask('fx/resource/import', { resource: wanted, path: file.path }).done
    await onimported(number)
  }
</script>

<Dialog
  bind:open
  title={t(`FX_Inspector_Resource_Import_${file.kind}`)}
  apply={t('FX_Inspector_Resource_Import_Apply')}
  cancel={t('FX_EffectTree_Cancel')}
  width={34}
  blocked={id <= 0 && t('FX_Inspector_Resource_Import_Id_Invalid')}
  onapply={apply}
>
  <div class="lines">
    <p>{t('FX_Inspector_Resource_Import_File', file.path.split(/[\\/]/).at(-1) ?? '')}</p>
    <div class="id" oninput={(event) => (typed = (event.target as HTMLInputElement).value)}>
      <span>{t('FX_Inspector_Resource_Import_Id')}</span>
      <TextField
        value={typed}
        label={t('FX_Inspector_Resource_Import_Id')}
        inputmode="numeric"
        error={id > 0 ? undefined : t('FX_Inspector_Resource_Import_Id_Invalid')}
        oncommit={(text) => void (typed = text)}
      />
      <Button tip={t('FX_Inspector_Resource_Import_Free_TT')} onclick={() => (typed = String(file.free))}>
        {t('FX_Inspector_Resource_Import_Free')}
      </Button>
      {#if current > 0}
        <Button tip={t('FX_Inspector_Resource_Import_Current_TT')} onclick={() => (typed = String(current))}>
          {t('FX_Inspector_Resource_Import_Current', current)}
        </Button>
      {/if}
    </div>
    {#if plan.value}
      {const { file: name, replaces, binders } = $derived(plan.value)}
      <p class="muted">{name}</p>
      {#if replaces}<p class="warning">{t('FX_Inspector_Resource_Import_Replaces', name, replaces)}</p>{/if}
      <div>
        {t('FX_Inspector_Resource_Import_Binders')}
        <ul>
          {#each binders as binder (binder)}<li>{binder}</li>{/each}
        </ul>
      </div>
      {#if note}<p>{note}</p>{/if}
    {/if}
  </div>
</Dialog>

<style>
  .lines {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .id {
    display: grid;
    grid-template-columns: max-content 10rem max-content max-content;
    align-items: start;
    gap: 0.5rem;
  }

  p,
  ul {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted,
  li {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--kit-warning);
  }
</style>
