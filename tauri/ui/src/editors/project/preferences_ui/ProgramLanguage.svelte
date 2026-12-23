<script lang="ts">
  import { callApp, resource, startAppTask } from '$lib/api'
  import { Select, t } from '$lib/kit'
  import type { OwnProps } from './definitions/define'

  // It asks for what it shows itself
  const {}: OwnProps = $props()

  const languages = resource(() => callApp('settings/languages'), {
    outdated: (event) => event.kind === 'locale-changed',
  })
</script>

{#if languages.value}
  <div>
    <Select
      value={languages.value.selected}
      options={languages.value.languages.map(({ name, key }) => ({ value: name, label: t(key) }))}
      label={t('PREF_Program_Language')}
      onselect={(name) => startAppTask('settings/select-language', name).done}
    />
  </div>
{/if}

<style>
  div {
    width: 100%;
    max-width: 20rem;
  }
</style>
