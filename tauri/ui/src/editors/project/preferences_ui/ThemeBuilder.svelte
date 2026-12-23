<!-- Every colour of the program. What is picked shows at once, everywhere. -->
<script lang="ts" module>
  /** What was typed as the name of the theme. It stays when another tab is shown. */
  let typed = $state('')
</script>

<script lang="ts">
  import { ApiError, callApp } from '$lib/api'
  import { Button, ColorField, TextField, setTheme, t, type Color } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { OwnProps } from './definitions/define'
  import { themeColors } from './definitions/theme'
  import { saveTheme } from './store.svelte'

  let { theme }: OwnProps = $props()

  /** The name it was saved under. */
  let saved = $state<string>()

  const colorOf = (name: string): Color => {
    const [r, g, b, a] = theme.colors[name] ?? [0, 0, 0, 0]
    return { r, g, b, a }
  }
  const toList = ({ r, g, b, a }: Color): [number, number, number, number] => [r, g, b, a]

  const show = (color: string, value: Color) => setTheme({ ...theme.colors, [color]: toList(value) })
  const back = () => setTheme(theme.colors)

  /** Why it can't be saved under that name. */
  let problem = $state<string>()

  async function save() {
    saved = problem = undefined
    try {
      if (await saveTheme(typed)) saved = typed
    } catch (error) {
      const { code, message } = ApiError.from(error)
      if (code !== 'Invalid') throw error
      problem = message
    }
  }
</script>

<div class="save">
  <TextField
    value={typed}
    label={t('PREF_Theme_Name')}
    placeholder={t('PREF_Theme_Name')}
    oncommit={(text) => {
      typed = text.trim()
      saved = problem = undefined
    }}
    error={problem}
  />
  <Button icon="FloppyO" onclick={() => void save().catch(report)}>{t('PREF_Theme_Builder_Save')}</Button>
</div>
{#if saved}<p role="status">{t('PREF_Theme_Saved', saved)}</p>{/if}

{#each Object.entries(themeColors) as [heading, names] (heading)}
  <h5>{t(heading)}</h5>
  {#if t(`${heading}_TT`)}<p>{t(`${heading}_TT`)}</p>{/if}
  <div class="colors">
    {#each names as color (color)}
      {const label = $derived(t(`PREF_CE_${color}`))}
      <div class="color">
        <ColorField
          value={colorOf(color)}
          alpha
          {label}
          onlive={(value) => show(color, value)}
          oncancel={back}
          oncommit={async (value) => {
            try {
              await callApp('settings/set-theme-color', { name: color, color: toList(value) })
            } catch (error) {
              back()
              throw error
            }
          }}
        />
        <span>{label}</span>
      </div>
    {/each}
  </div>
{/each}

<style>
  .save {
    display: flex;
    gap: 0.4rem;
    width: 100%;
    max-width: 28rem;
  }

  h5 {
    margin: 0.6rem 0 0;
    font: inherit;
    font-weight: 600;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }

  .colors {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr));
    gap: 0.2rem 0.8rem;
    width: 100%;
  }

  .color {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }
</style>
