<script lang="ts">
  import { Checkbox, ErrorPanel, SearchField, t, Toolbar } from '$lib/kit'
  import { useCharacter, characters } from './session.svelte'
  import Choices from './Choices.svelte'
  import Quick from './Quick.svelte'

  const viewer = useCharacter()
  const answer = characters(viewer.api)
  const auto = $derived(viewer.settings.values.BehaviorEditor_Viewport_Auto_Load_Character ?? true)
  let filter = $state('')
  let exact = $state(false)
  const needle = $derived(filter.trim().toLowerCase())
  const items = $derived(
    (answer.value ?? [])
      .filter(
        ({ name, alias }) =>
          !needle ||
          (exact
            ? name === needle || alias.toLowerCase() === needle
            : name.includes(needle) || alias.toLowerCase().includes(needle)),
      )
      .map(({ name, alias }) => ({ id: name, alias })),
  )
  const picture = $derived(viewer.picture)
</script>

<div class="characters">
  <Checkbox
    checked={auto}
    tip={t('BHV_Viewer_Auto_Load_TT')}
    onchange={(value) => viewer.settings.set({ BehaviorEditor_Viewport_Auto_Load_Character: value })}
  >
    {t('BHV_Viewer_Auto_Load')}
  </Checkbox>
  <Toolbar label={t('BHV_Viewport_Menu')}><Quick {viewer} /></Toolbar>
  <SearchField
    value={filter}
    {exact}
    placeholder={t('BHV_Viewer_Character_Filter')}
    onfilter={(value, whole) => {
      filter = value
      exact = whole
    }}
  />
  {#if answer.error}<ErrorPanel error={answer.error} compact onretry={answer.refresh} />
  {:else}<Choices
      {items}
      disabled={!picture}
      chosen={picture?.character}
      select={(name) => viewer.send({ kind: 'Character', name })}
    />{/if}
</div>

<style>
  .characters {
    height: 100%;
    box-sizing: border-box;
    padding: 0.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
</style>
