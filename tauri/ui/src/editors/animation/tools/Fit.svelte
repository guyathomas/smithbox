<!-- How a clip of another skeleton is made to fit: the scale, and where the bones are that carry all others. -->
<script lang="ts">
  import { Button, Checkbox, t } from '$lib/kit'
  import type { RetargetPreset } from '../../../bindings/ed-animation/retarget'
  import Field from './Field.svelte'
  import Vector from './Vector.svelte'

  interface Props {
    preset: RetargetPreset
    /** The scale that fits the skeletons. */
    scale: number
    /** What the preset is for, so that a text that is typed doesn't go to another one. */
    target: string
    /** Whether root motion can be left out here. */
    motion?: boolean
    onchange: (change: Partial<RetargetPreset>) => void
  }
  const { preset, scale, target, motion = false, onchange }: Props = $props()
</script>

<Checkbox
  checked={preset.scale === null}
  tip={t('ANIM_Retarget_Auto_Scale_TT')}
  onchange={(on) => onchange({ scale: on ? null : scale })}
>
  {t('ANIM_Retarget_Auto_Scale', scale.toFixed(3))}
</Checkbox>
{#if preset.scale !== null}
  <Field
    label="ANIM_Retarget_Scale"
    tip="ANIM_Retarget_Auto_Scale_TT"
    bind:value={() => preset.scale ?? scale, (scale) => onchange({ scale })}
    range={{ min: 0.01, max: 100, step: 0.05, perUnit: 1000 }}
  />
{/if}
{#if motion}
  <Checkbox
    checked={preset.rootMotion}
    tip={t('ANIM_Retarget_Root_Motion_TT')}
    onchange={(rootMotion) => onchange({ rootMotion })}
  >
    {t('ANIM_Retarget_Root_Motion')}
  </Checkbox>
{/if}
<Vector
  label="ANIM_Retarget_Master_Offset"
  tip="ANIM_Retarget_Master_Offset_TT"
  value={preset.masterOffset}
  digits={3}
  {target}
  onchange={(axis, value, of) => {
    if (of !== target) return
    const [x, y, z] = preset.masterOffset
    onchange({ masterOffset: [axis === 0 ? value : x, axis === 1 ? value : y, axis === 2 ? value : z] })
  }}
/>
<Checkbox
  checked={preset.levelFirstFrame}
  tip={t('ANIM_Retarget_Level_First_TT')}
  onchange={(levelFirstFrame) => onchange({ levelFirstFrame })}
>
  {t('ANIM_Retarget_Level_First')}
</Checkbox>
<div class="line">
  <Button
    disabled={preset.masterOffset.every((part) => part === 0)}
    onclick={() => onchange({ masterOffset: [0, 0, 0] })}
  >
    {t('ANIM_Retarget_Master_Reset')}
  </Button>
</div>
