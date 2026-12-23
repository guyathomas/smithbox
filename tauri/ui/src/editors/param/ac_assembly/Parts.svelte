<!-- What the slots of a design hold: the known ones with their parts, and the others as numbers. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, IconButton, NumberField, t, tooltip } from '$lib/kit'
  import { navigate, report } from '$lib/shell'
  import type { AcDesign, AcPart, AcRow } from '../../../bindings/ed-param/ac_assembly'
  import Picker from './Picker.svelte'
  import Section from './Section.svelte'

  let { design, row }: { design: AcDesign; row: AcRow } = $props()

  interface Place {
    design: number
    slot: number
  }

  const api = useProject()

  const set = (value: string, place: Place) => api.call('param/ac-assembly/part', { ...place, value })
  const fill = () => void api.call('param/ac-assembly/fill', { design: design.id, row: row.row }).catch(report)
  const jump = ({ param, id }: AcPart) => void navigate(`param/select/new/${param}/${id}`, api.id).catch(report)

  function shown({ id, row }: AcPart): string {
    if (id < 0) return t('PARAM_AcAssembly_Empty')
    return row ? row.name || String(id) : t('PARAM_AcAssembly_Missing_Row')
  }
</script>

<Section title={t('PARAM_AcAssembly_Header_Parts')} tip={t('PARAM_AcAssembly_Header_Parts_TT')}>
  <div class="parts">
    {#each design.parts as part (part.slot)}
      {const place = $derived({ design: design.id, slot: part.slot })}
      <span class="name">{part.name}</span>
      <span class="id" {@attach tooltip(t('PARAM_AcAssembly_Part_ID_TT', part.param))}>
        <NumberField value={String(part.id)} target={place} label={part.name} oncommit={set} />
      </span>
      <Picker
        text={shown(part)}
        label={part.name}
        tip={t('PARAM_AcAssembly_Pick_TT')}
        isMissing={part.id >= 0 && !part.row}
        source="param/ac-assembly/parts"
        args={{ slot: part.slot }}
        current={part.row?.row}
        searchLabel={t('PARAM_AcAssembly_Search_Parts', part.param)}
        none={{ text: t('PARAM_AcAssembly_Empty'), isChosen: part.id < 0 }}
        target={place}
        onpick={(row, place) => set(row?.cells[0] ?? '-1', place)}
        onjump={part.row ? () => jump(part) : undefined}
      />
      <IconButton
        plain
        icon="ExternalLink"
        label="{part.name}: {t('PARAM_AcAssembly_Go_To_Row')}"
        tip={t('PARAM_AcAssembly_Go_To_Row')}
        disabled={!part.row}
        onclick={() => jump(part)}
      />
    {/each}
  </div>
  <Button icon="Download" tip={t('PARAM_AcAssembly_Fill_From_Row_TT')} onclick={fill}>
    {t('PARAM_AcAssembly_Fill_From_Row')}
  </Button>
  {#if design.others.length}
    <Section folded title={t('PARAM_AcAssembly_Other_Slots')} tip={t('PARAM_AcAssembly_Other_Slots_TT')}>
      <div class="others">
        {#each design.others as { slot, value } (slot)}
          {const name = $derived(t('PARAM_AcAssembly_Slot_Index', slot))}
          <span class="name">{name}</span>
          <NumberField value={String(value)} target={{ design: design.id, slot }} label={name} oncommit={set} />
        {/each}
      </div>
    </Section>
  {/if}
</Section>

<style>
  .parts,
  .others {
    display: grid;
    gap: 0.25rem 0.5rem;
    width: 100%;
  }

  .parts {
    grid-template-columns: max-content 7rem minmax(0, 1fr) auto;
  }

  .others {
    grid-template-columns: max-content minmax(0, 12rem);
  }

  /* In a narrow panel the part and its button get a line of their own */
  @container (width < 26rem) {
    .parts {
      grid-template-columns: max-content minmax(0, 1fr) auto;
    }

    .id {
      grid-column: 2 / -1;
    }

    .parts > :global(.picker) {
      grid-column: 2;
    }
  }

  .name {
    line-height: var(--kit-control);
  }
</style>
