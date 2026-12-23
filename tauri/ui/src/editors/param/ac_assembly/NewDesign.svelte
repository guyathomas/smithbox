<!-- For a row without a design: makes one from another, or lets the row use one that is there. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, NumberField, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { AcNewDesign, AcRow, TypedAcDesignId } from '../../../bindings/ed-param/ac_assembly'
  import Picker from './Picker.svelte'
  import Section from './Section.svelte'

  interface Props {
    row: AcRow
    create: AcNewDesign
    typed: TypedAcDesignId | undefined
    /** The ID of the design to copy. */
    template: number
  }

  let { row, create, typed = $bindable(), template = $bindable() }: Props = $props()

  const api = useProject()

  /** What was typed counts at once: the click that leaves the field can be on the button. */
  const id = $derived(!create.isLinked && typed?.row === row.row ? typed.id : create.id)

  const make = () =>
    create.template &&
    void api.call('param/ac-assembly/create', { row: row.row, template: create.template.id, id }).catch(report)
  const link = () => void api.call('param/ac-assembly/link', { row: row.row, id }).catch(report)
</script>

<p>
  {create.isLinked ? t('PARAM_AcAssembly_No_Design', create.id) : t('PARAM_AcAssembly_No_AssemDataID')}
</p>
<Section title={t('PARAM_AcAssembly_Header_Create')} tip={t('PARAM_AcAssembly_Header_Create_TT')}>
  <div class="fields">
    {#if !create.isLinked}
      <span {@attach tooltip(t('PARAM_AcAssembly_New_ID_TT'))}>{t('PARAM_AcAssembly_New_ID')}</span>
      <div class="id">
        <NumberField
          value={id}
          target={row.row}
          label={t('PARAM_AcAssembly_New_ID')}
          error={create.problem ?? undefined}
          oncommit={(id, row) => void (typed = { row, id })}
        />
      </div>
    {/if}
    {#if create.existing === null && create.template}
      <span {@attach tooltip(t('PARAM_AcAssembly_Template_TT'))}>{t('PARAM_AcAssembly_Template')}</span>
      <Picker
        text={create.template.label}
        label={t('PARAM_AcAssembly_Template')}
        tip={t('PARAM_AcAssembly_Template_TT')}
        source="param/ac-assembly/designs"
        current={create.template.id >>> 0}
        searchLabel={t('PARAM_AcAssembly_Search_Designs')}
        target={undefined}
        onpick={(design) => void (template = Number(design?.cells[0]))}
      />
    {/if}
  </div>
  {#if create.existing !== null}
    <p>{t('PARAM_AcAssembly_New_ID_Exists', create.existing)}</p>
    <Button icon="Link" tip={t('PARAM_AcAssembly_Link_TT')} onclick={link}>{t('PARAM_AcAssembly_Link')}</Button>
  {:else}
    <Button
      icon="Plus"
      primary
      tip={t(create.isLinked ? 'PARAM_AcAssembly_Create_TT' : 'PARAM_AcAssembly_Create_Link_TT')}
      disabled={create.problem ?? create.template?.error ?? !create.template}
      onclick={make}
    >
      {t('PARAM_AcAssembly_Create')}
    </Button>
  {/if}
</Section>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 0.4rem 0.6rem;
    align-items: baseline;
    width: 100%;
  }

  .id {
    max-width: 12rem;
  }
</style>
