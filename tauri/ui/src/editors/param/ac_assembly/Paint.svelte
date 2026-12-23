<!-- The colours of a design, one record at a time. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, ColorField, t, tooltip, type Color } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { AcDesign, SetAcColor } from '../../../bindings/ed-param/ac_assembly'
  import { history } from '../ui_shell_lists/shared'
  import type { Choices } from './choices.svelte'
  import Section from './Section.svelte'

  let { design, choices }: { design: AcDesign; choices: Choices } = $props()

  type Bytes = SetAcColor['value']
  type Place = Pick<SetAcColor, 'design' | 'record' | 'color'>

  const mainKeys = [
    'PARAM_AcAssembly_Color_Main',
    'PARAM_AcAssembly_Color_Sub',
    'PARAM_AcAssembly_Color_Support',
    'PARAM_AcAssembly_Color_Optional',
    'PARAM_AcAssembly_Color_Joint',
    'PARAM_AcAssembly_Color_Device',
  ]

  const api = useProject()
  const group = $props.id()

  const record = $derived(choices.record)
  const colors = $derived(design.records[record] ?? [])

  const toColor = ([r, g, b, a]: Bytes): Color => ({ r: r / 255, g: g / 255, b: b / 255, a: a / 255 })
  const toBytes = ({ r, g, b, a }: Color) => [r, g, b, a].map((part) => Math.round(part * 255)) as Bytes
  const toHex = (bytes: Bytes) => `#${bytes.map((byte) => byte.toString(16).padStart(2, '0')).join('')}`.toUpperCase()

  const set = (color: Color, place: Place, live: boolean) =>
    api.call('param/ac-assembly/color', { ...place, value: toBytes(color), live }).catch(report)
  const cancel = () => void api.call('live/cancel', history).catch(report)
  const copy = () => void api.call('param/ac-assembly/copy-record', { design: design.id, record }).catch(report)
</script>

{#snippet fields(from: number, to: number, nameOf: (color: number) => string)}
  <div class="colors">
    {#each colors.slice(from, to) as value, at (at)}
      <span>{nameOf(at)}</span>
      <ColorField
        alpha
        value={toColor(value)}
        target={{ design: design.id, record, color: from + at }}
        label={nameOf(at)}
        onlive={(color, place) => set(color, place, true)}
        oncommit={(color, place) => set(color, place, false)}
        oncancel={cancel}
      />
      <span class="hex kit-selectable">{toHex(value)}</span>
    {/each}
  </div>
{/snippet}

<Section title={t('PARAM_AcAssembly_Header_Coloring')} tip={t('PARAM_AcAssembly_Header_Coloring_TT')}>
  <div
    class="records"
    role="radiogroup"
    aria-label={t('PARAM_AcAssembly_Coloring_Record_TT')}
    {@attach tooltip(t('PARAM_AcAssembly_Coloring_Record_TT'))}
  >
    {#each design.records as colors, index (index)}
      <label>
        <input type="radio" class="kit-hidden" name={group} value={index} bind:group={choices.record} />
        <span>{t('PARAM_AcAssembly_Coloring_Record', index)}</span>
        <span class="swatches">
          {#each colors.slice(0, mainKeys.length) as [r, g, b], at (at)}
            <span class="swatch" style:background="rgb({r} {g} {b})"></span>
          {/each}
        </span>
      </label>
    {/each}
  </div>
  {@render fields(0, mainKeys.length, (color) => t(mainKeys[color]!))}
  <Section folded title={t('PARAM_AcAssembly_Extra_Colors')} tip={t('PARAM_AcAssembly_Extra_Colors_TT')}>
    {@render fields(mainKeys.length, colors.length, (color) => t('PARAM_AcAssembly_Extra_Color', color))}
  </Section>
  <Button icon="Clone" tip={t('PARAM_AcAssembly_Copy_Record_To_All_TT')} onclick={copy}>
    {t('PARAM_AcAssembly_Copy_Record_To_All')}
  </Button>
</Section>

<style>
  .records {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(12.5rem, 1fr));
    gap: 0.15rem;
    width: 100%;
  }

  label {
    display: flex;
    position: relative;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    height: var(--kit-control);
    padding: 0 0.4rem;
    white-space: nowrap;
  }

  label:hover {
    background: var(--ImGui_Selection_Hover);
  }

  label:has(:checked) {
    background: var(--ImGui_Selection);
  }

  label:has(:focus-visible) {
    outline: 1px solid var(--kit-accent);
  }

  .swatches {
    display: flex;
    gap: 1px;
  }

  .swatch {
    width: 1rem;
    height: 1rem;
  }

  .colors {
    display: grid;
    grid-template-columns: max-content max-content 1fr;
    gap: 0.25rem 0.6rem;
    align-items: center;
  }

  .hex {
    color: var(--kit-muted);
    font-family: var(--kit-mono);
  }
</style>
