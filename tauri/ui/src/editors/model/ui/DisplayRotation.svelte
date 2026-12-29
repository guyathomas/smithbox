<!-- The carousel controls remain attached to a view across model switches. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, EmptyState, ErrorPanel, RangeField, t, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import Row from '$lib/viewport/panels/Row.svelte'
  import type { TurntableChange } from '../../../bindings/ed-model/scene'
  import { isOf, run } from './shared.svelte'

  const api = useProject()
  const view = useView()
  const model = resource(() => api.call('model/view/state', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  const control = resource(() => api.call('model/viewport/turntable', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  const value = $derived(control.value)
  const running = $derived(value?.spin && value.speed !== 0 && model.value?.model !== null)
  $effect(() => {
    if (!running) return
    const timer = window.setInterval(() => {
      if (!control.loading && !document.hidden) control.refresh()
    }, 100)
    return () => window.clearInterval(timer)
  })

  function set(change: TurntableChange) {
    return api.call('model/viewport/set-turntable', { view: view.view, change }).then(() => {})
  }

  const axes = ['X', 'Y', 'Z']
</script>

{#if control.error}
  <ErrorPanel error={control.error} onretry={control.refresh} />
{:else if model.error}
  <ErrorPanel error={model.error} onretry={model.refresh} />
{:else if model.value?.model === null}
  <EmptyState title={t('MODEL_DisplayRotation_No_Model')} />
{:else if value}
  <section>
    <p>{t('MODEL_DisplayRotation_Hint')}</p>
    <h4 {@attach tooltip(t('MODEL_DisplayRotation_Rotation_Header_TT'))}>
      {t('MODEL_DisplayRotation_Rotation_Header')}
    </h4>
    {#each axes as name, axis}
      <Row label={name} tip={t('MODEL_DisplayRotation_Rotation_Input_TT')}>
        <RangeField
          value={value.angles[axis]!}
          range={{ min: -180, max: 180, step: 0.1 }}
          label={name}
          live
          bare
          onchange={(degrees) => set({ kind: 'axis', axis, degrees })}
        />
      </Row>
    {/each}
    <h4 {@attach tooltip(t('MODEL_DisplayRotation_Quick_Header_TT'))}>{t('MODEL_DisplayRotation_Quick_Header')}</h4>
    {#each axes as name, axis}
      <Button tip={t(`MODEL_DisplayRotation_Quick_${name}_TT`)} onclick={() => run(set({ kind: 'quick', axis }))}>
        {t(`MODEL_DisplayRotation_Quick_${name}`)}
      </Button>
    {/each}
    <h4 {@attach tooltip(t('MODEL_DisplayRotation_Turntable_Header_TT'))}>
      {t('MODEL_DisplayRotation_Turntable_Header')}
    </h4>
    <Checkbox
      checked={value.spin}
      tip={t('MODEL_DisplayRotation_Spin_TT')}
      onchange={(on) => set({ kind: 'spin', on })}
    >
      {t('MODEL_DisplayRotation_Spin')}
    </Checkbox>
    <Row label={t('MODEL_DisplayRotation_Speed')} tip={t('MODEL_DisplayRotation_Spin_Speed_TT')}>
      <RangeField
        value={value.speed}
        range={{ min: -360, max: 360, step: 1 }}
        label={t('MODEL_DisplayRotation_Speed')}
        bare
        live
        onchange={(speed) => set({ kind: 'speed', speed })}
      />
    </Row>
    <Button tip={t('MODEL_DisplayRotation_Reset_TT')} onclick={() => run(set({ kind: 'reset' }))}>
      {t('MODEL_DisplayRotation_Reset')}
    </Button>
  </section>
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.5rem;
  }

  h4,
  p {
    margin: 0;
  }

  h4 {
    margin-top: 0.75rem;
  }
</style>
