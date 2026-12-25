<!-- The copy of the sheet in low resolution, and what it doesn't have yet. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Section, Select, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { CellRect, LayoutInfo, LowSheet } from '../../../bindings/ed-texture/layouts'
  import { isChanged, isWritten, run } from '../ui/shared.svelte'
  import type { Place } from '../ui/transfer'
  import { copyToLow } from './actions'

  interface Props {
    layout: LayoutInfo
    texture: number
    /** Of the sheet and its layout. */
    docs: number[]
    place: Place
    onshow: (cells: number[], rect?: CellRect) => void
  }
  let { layout, texture, docs, place, onshow }: Props = $props()

  const api = useProject()
  const view = useView()
  const answer = resource<{ texture: number; low: LowSheet | null }>(
    async () => {
      const of = texture
      return { texture: of, low: await api.startTask('texture/layout/low', { view: view.view }).done }
    },
    {
      outdated: (event, value) =>
        isWritten(event, api.id) || isChanged(event, api.id, [...docs, ...(value?.low?.docs ?? [])]),
    },
  )
  const low = $derived(answer.value?.texture === texture ? answer.value.low : null)
  const missing = $derived(layout.cells.filter(({ id }) => low?.missing.includes(id)))
  const modes = $derived(
    ['Guess', 'Full', 'Half'].map((mode, index) => ({
      value: `${index}`,
      label: t(`TEXVIEW_Layout_Twin_Scale_${mode}`),
    })),
  )
  const isBusy = $derived(place.shared.importing.running)
  let isOpen = $state(true)
</script>

{#if low || answer.error}
  <Section title={t('TEXVIEW_Layout_Twin_Header')} tip={t('TEXVIEW_Layout_Twin_Header_TT')} bind:open={isOpen}>
    {#if !isOpen}
      <!-- Closed -->
    {:else if answer.error}
      <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
    {:else if low?.problem}
      <p>{low.problem}</p>
    {:else if low}
      <p>{t('TEXVIEW_Layout_Twin_Info', low.path, low.width, low.height, low.cells, low.half ? '1/2' : '1')}</p>
      <p>
        {missing.length
          ? t(
              'TEXVIEW_Layout_Twin_Missing',
              missing.length,
              missing
                .slice(0, 5)
                .map(({ name }) => name)
                .join(', '),
            )
          : t('TEXVIEW_Layout_Twin_None_Missing')}
      </p>
      <Select
        value={`${place.settings.values.TextureViewerTwin_ScaleMode ?? 0}`}
        options={modes}
        label={t('TEXVIEW_Layout_Twin_Header')}
        tip={t('TEXVIEW_Layout_Twin_Scale_TT')}
        onselect={(value) => place.settings.set({ TextureViewerTwin_ScaleMode: Number(value) })}
      />
      <div class="actions">
        <Button
          tip={t('TEXVIEW_Layout_Twin_Sync_Selected_TT')}
          disabled={isBusy || !layout.selected.length}
          onclick={() => run(copyToLow(place, layout.selected))}
        >
          {t('TEXVIEW_Layout_Twin_Sync_Selected')}
        </Button>
        <Button
          tip={t('TEXVIEW_Layout_Twin_Sync_Missing_TT')}
          disabled={isBusy || !missing.length}
          onclick={() => run(copyToLow(place, low.missing))}
        >
          {t('TEXVIEW_Layout_Twin_Sync_Missing')}
        </Button>
        <Button
          tip={t('TEXVIEW_Layout_Twin_Select_Missing_TT')}
          disabled={!missing.length}
          onclick={() => onshow(low.missing)}
        >
          {t('TEXVIEW_Layout_Twin_Select_Missing')}
        </Button>
      </div>
    {/if}
  </Section>
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
