<script lang="ts">
  import { Button, Checkbox, EmptyState, ErrorPanel, Section, t, tooltip } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { angles, bodies, l, usePreview } from './preview.svelte'
  import Speed from './Speed.svelte'
  const bodyGroup = $props.id()
  const prefs = settingsOf(['FaceGenEditor_Body', 'FaceGenEditor_Apply_Shape'])
  const current = usePreview()
  const preview = $derived(current.active)
  const values = $derived(prefs.values)
</script>

<div class="filters">
  <Section title={l('Camera_Header')} tip={l('Camera_Header_TT')}>
    {#if preview}
      <div class="actions">
        <Button icon="User" tip={l('Viewport_Frame_Face_TT')} onclick={() => preview.send({ kind: 'FrameFace' })}>
          {l('Menu_Frame_Face')}
        </Button>
        <Button icon="Male" tip={l('Viewport_Frame_Body_TT')} onclick={() => preview.send({ kind: 'FrameBody' })}>
          {l('Menu_Frame_Body')}
        </Button>
      </div>
      <div class="actions">
        {#each angles as [angle, icon] (angle)}
          <Button
            {icon}
            tip={l('Viewport_Camera_Angle_TT', l('Camera_' + angle))}
            onclick={() => preview.send({ kind: 'Angle', angle })}
          >
            {l('Camera_' + angle)}
          </Button>
        {/each}
      </div>
      <Checkbox
        checked={preview.camera?.playing ?? false}
        tip={l('Camera_Turntable_TT')}
        onchange={(playing) => preview.send({ kind: 'Spin', playing })}
      >
        {l('Camera_Turntable')}
      </Checkbox>
      {#if preview.camera?.playing}<Speed {preview} />{/if}
      {#if preview.error}<ErrorPanel error={preview.error} compact onretry={() => preview.send()} />{/if}
    {:else}
      <EmptyState title={t('VIEWPORT_Editor_Loading')} />
    {/if}
  </Section>
  <p>{l('ViewportFilters_Hint')}</p>
  <Section title={l('Menu_Body')} tip={l('Menu_Body_TT')}>
    {#each bodies as key, i (key)}
      <label {@attach tooltip(l('Menu_Body_' + key + '_TT'))}>
        <input
          type="radio"
          name={bodyGroup}
          value={i}
          checked={(values.FaceGenEditor_Body ?? 0) === i}
          onchange={() => prefs.set({ FaceGenEditor_Body: i })}
        />{l('Menu_Body_' + key)}
      </label>
    {/each}
  </Section>
  <Section title={l('ViewportFilters_Face_Header')} tip={l('ViewportFilters_Face_Header_TT')}>
    <Checkbox
      checked={values.FaceGenEditor_Apply_Shape ?? true}
      tip={l('Menu_Apply_Shape_TT')}
      onchange={(value) => prefs.set({ FaceGenEditor_Apply_Shape: value })}
    >
      {l('Menu_Apply_Shape')}
    </Checkbox>
  </Section>
</div>

<style>
  .filters {
    display: grid;
    gap: 0.5rem;
    padding: 0.45rem;
  }
  p {
    margin: 0;
    color: var(--kit-muted);
  }
  label,
  .actions {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    flex-wrap: wrap;
    margin: 0.3rem 0;
  }
</style>
