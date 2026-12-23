<script lang="ts">
  import { platform, startAppTask } from '$lib/api'
  import { Button, Select, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { OwnProps } from './definitions/define'

  let { theme }: OwnProps = $props()

  const select = (name: string) => startAppTask('settings/select-theme', name).done

  async function names() {
    const { names } = await startAppTask('settings/themes').done
    return names.map((name) => ({ value: name, label: name }))
  }

  async function openFolder() {
    await platform.openFolder((await startAppTask('settings/themes').done).folder)
  }
</script>

<div>
  <Select
    value={theme.name}
    text={theme.name || t('PREF_Theme_Own_Colors')}
    options={names}
    label={t('PREF_Theme_Selection')}
    onselect={select}
  />
  <Button tip={t('PREF_Theme_Reset_TT')} disabled={!theme.name} onclick={() => select('')}>
    {t('PREF_Theme_Reset')}
  </Button>
  <Button icon="FolderOpen" onclick={() => void openFolder().catch(report)}>{t('PREF_Theme_Open_Folder')}</Button>
</div>

<style>
  div {
    display: flex;
    gap: 0.4rem;
    width: 100%;
    max-width: 34rem;
  }
</style>
