<!-- The character between two values. It is a setting. -->
<script lang="ts">
  import { t, TextField, tooltip } from '$lib/kit'
  import { settingsOf } from '../ui_shell_lists/shared'
  import Section from './Section.svelte'
  import { refusal } from './state.svelte'

  interface Props {
    of?: 'Param_Export_Delimiter' | 'Param_Import_Delimiter'
    tip?: string
    /** In a section of another heading. */
    inside?: boolean
  }

  let {
    of = 'Param_Export_Delimiter',
    tip = t('PARAM_DataTransfer_Header_Delimiter_TT'),
    inside = false,
  }: Props = $props()

  const settings = settingsOf(['Param_Export_Delimiter', 'Param_Import_Delimiter'])
  const title = t('PARAM_DataTransfer_Header_Delimiter')

  function commit(text: string) {
    // A tab can't be typed
    const delimiter = text.startsWith('\\t') ? '\t' : ([...text][0] ?? ',')
    if (delimiter === '"') return Promise.reject(refusal(t('PARAM_DataTransfer_Invalid_Delimiter')))
    settings.set({ [of]: delimiter })
  }
</script>

{#snippet field()}
  <TextField
    value={settings.values[of]?.replace('\t', '\\t') ?? ''}
    label={title}
    placeholder={t('PARAM_MassEdit_Delimiter_Hint')}
    oncommit={commit}
  />
{/snippet}

{#if inside}
  <div class="inside" {@attach tooltip(tip)}><span>{title}</span>{@render field()}</div>
{:else}
  <Section {title} {tip}><div class="alone">{@render field()}</div></Section>
{/if}

<style>
  .alone {
    width: 11rem;
  }

  .inside {
    display: flex;
    align-items: baseline;
    gap: 0.6rem;
    width: 16rem;
  }
</style>
