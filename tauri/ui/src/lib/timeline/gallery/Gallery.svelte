<script lang="ts">
  import { ApiError } from '$lib/api'
  import { Select, setLook, setTheme } from '$lib/kit'
  import { themes } from '$lib/kit/gallery/assets'
  import Section from '$lib/kit/gallery/Section.svelte'
  import Animation from './Animation.svelte'
  import Cutscene from './Cutscene.svelte'
  import TimeAct from './TimeAct.svelte'

  let theme = $state('')
  let scale = $state('1')
  let said = $state('')

  const log = (text: string) => (said = text)
</script>

<svelte:window
  onunhandledrejection={(event) => {
    event.preventDefault()
    log(ApiError.from(event.reason).message)
  }}
/>

<main>
  <header>
    <span class="setting">
      Theme
      <Select
        label="Theme"
        value={theme}
        options={['', ...Object.keys(themes)].map((value) => ({ value, label: value || 'Default' }))}
        onselect={(value) => {
          theme = value
          setTheme(themes[value] ?? {})
        }}
      />
    </span>
    <span class="setting">
      Scale
      <Select
        label="Scale"
        value={scale}
        options={['0.8', '1', '1.25', '1.5', '2'].map((value) => ({ value, label: value }))}
        onselect={(value) => {
          scale = value
          setLook({ Interface_UI_Scale: Number(value) })
        }}
      />
    </span>
    <output>{said}</output>
  </header>

  <Section title="Time Act Editor">
    <div class="tall"><TimeAct {log} /></div>
  </Section>
  <Section title="Animation Editor">
    <div class="tall higher"><Animation {log} /></div>
  </Section>
  <Section title="Cutscene Editor">
    <div class="tall"><Cutscene {log} /></div>
  </Section>
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    padding: 0.8rem;
  }

  header,
  .setting {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  header {
    gap: 1.2rem;
  }

  .setting {
    width: 14rem;
  }

  .tall {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 24rem;
  }

  .higher {
    height: 28rem;
  }
</style>
