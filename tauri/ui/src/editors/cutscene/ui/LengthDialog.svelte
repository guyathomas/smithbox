<!-- Makes a cut longer or shorter: its events, keys and animations follow the new end (`CutsceneLengthDialog.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ProjectApi } from '$lib/api'
  import { Dialog, Progress, RangeField, t, tooltip } from '$lib/kit'
  import { Job } from '$lib/shell'
  import type { ChangeCutLength, CutLengthMode } from '../../../bindings/ed-cutscene/ui'

  interface Props {
    api: ProjectApi
    view: number
    cutscene: number
    cut: { id: number; name: string; frames: number; framerate: number }
    /** The length to begin with, or that of the cut. */
    frames?: number
    onclose: () => void
  }
  let { api, view, cutscene, cut, frames: wanted, onclose }: Props = $props()

  let open = $state(true)
  let frames = $state(untrack(() => wanted ?? cut.frames))
  let mode = $state<CutLengthMode>('Hold')
  const writing = new Job<unknown>()
  $effect(() => {
    if (!open) onclose()
  })

  const MOST = 1_000_000
  const seconds = (frames: number) => (frames - 1) / cut.framerate
  const change = $derived<ChangeCutLength>({ view, cutscene, cut: cut.id, frames, mode })
  const isSame = $derived(frames === cut.frames)
  const preview = resource(
    () => {
      const args = change
      return isSame ? Promise.resolve(undefined) : api.call('cutscene/length/preview', args)
    },
    { outdated: (event) => event.kind === 'doc-changed' && event.docs.includes(cutscene) },
  )
  const LISTED = 12

  /** The dialog shows the reason when it fails. */
  async function apply() {
    const error = await writing.run((options) =>
      api.startTask('cutscene/length/change', $state.snapshot(change), options),
    )
    if (error) throw error
  }

  const modes: CutLengthMode[] = ['Hold', 'Loop', 'Stretch']
  const text = $derived(
    t('CUTSCENE_Length_Current', cut.name, cut.frames, cut.frames - 1, seconds(cut.frames).toFixed(2)),
  )
</script>

<Dialog
  bind:open
  title={t('CUTSCENE_Length_Title')}
  apply={t('CUTSCENE_Length_Apply')}
  cancel={t('CUTSCENE_Length_Cancel')}
  width={34}
  blocked={isSame ? t('CUTSCENE_Length_No_Change') : false}
  onapply={apply}
  oncancel={() => writing.cancel()}
>
  <div class="fields">
    <p class="muted">{text}</p>
    <div class="field" {@attach tooltip(t('CUTSCENE_Length_Frames_TT'))}>
      <span>{t('CUTSCENE_Length_Frames')}</span>
      <RangeField
        value={frames}
        range={{ min: 2, max: MOST, step: 1, perUnit: 1 }}
        label={t('CUTSCENE_Length_Frames')}
        disabled={writing.running}
        onchange={(value) => void (frames = value)}
        bare
      />
    </div>
    <div class="field" {@attach tooltip(t('CUTSCENE_Length_Seconds_TT'))}>
      <span>{t('CUTSCENE_Length_Seconds')}</span>
      <RangeField
        value={Number(seconds(frames).toFixed(2))}
        range={{ min: 0, step: 0.1, perUnit: 100 }}
        label={t('CUTSCENE_Length_Seconds')}
        disabled={writing.running}
        onchange={(value) => void (frames = Math.min(Math.max(Math.round(value * cut.framerate) + 1, 2), MOST))}
        bare
      />
    </div>
    <div class="modes" role="radiogroup" aria-label={t('CUTSCENE_Length_Title')}>
      {#each modes as one (one)}
        <label {@attach tooltip({ text: t(`CUTSCENE_Length_Mode_${one}_TT`), wide: true })}>
          <input type="radio" name="cut-length-mode" value={one} bind:group={mode} disabled={writing.running} />
          {t(`CUTSCENE_Length_Mode_${one}`)}
        </label>
      {/each}
    </div>
    <hr />
    <div class="preview">
      {#if isSame}
        <p class="muted">{t('CUTSCENE_Length_No_Change')}</p>
      {:else if preview.error}
        <p class="warning" role="alert">{preview.error.message}</p>
      {:else if preview.value}
        {const now = $derived(preview.value)}
        <p>{t('CUTSCENE_Length_Preview_Extended', now.extended)}</p>
        {#if now.trimmed}<p>{t('CUTSCENE_Length_Preview_Trimmed', now.trimmed)}</p>{/if}
        {#if now.removed}
          <p class="warning">{t('CUTSCENE_Length_Preview_Removed', now.removed)}</p>
          <ul>
            {#each now.listed as line, index (index)}<li>{line}</li>{/each}
          </ul>
          {#if now.removed > LISTED}
            <p class="muted">{t('CUTSCENE_Length_Preview_More', now.removed - now.listed.length)}</p>
          {/if}
        {/if}
        {#if now.keysDropped}<p>{t('CUTSCENE_Length_Preview_Keys', now.keysDropped)}</p>{/if}
        {#if now.cameraKeysDropped}
          <p class="warning">{t('CUTSCENE_Length_Preview_Camera_Keys', now.cameraKeysDropped)}</p>
        {/if}
        <p class="muted">
          {now.folders ? t('CUTSCENE_Length_Preview_Havok', now.folders) : t('CUTSCENE_Length_Preview_No_Havok')}
        </p>
      {/if}
    </div>
    {#if writing.running}
      <Progress value={writing.info?.progress ?? null} label={t('CUTSCENE_Length_Encoding')} />
    {/if}
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .field {
    display: grid;
    grid-template-columns: 7rem 1fr;
    align-items: baseline;
  }

  .modes {
    display: flex;
    gap: 1.2rem;
  }

  hr {
    width: 100%;
    margin: 0;
    border: 0;
    border-top: 1px solid var(--kit-line);
  }

  /* Room for what most changes do, so that the box doesn't jump while the length is dragged */
  .preview {
    min-height: 6rem;
  }

  p,
  ul {
    margin: 0;
    overflow-wrap: anywhere;
  }

  ul {
    padding-left: 1.2rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
