<script lang="ts">
  import { onDestroy } from 'svelte'
  import { platform } from '$lib/api'
  import { Button, TextField, t } from '$lib/kit'
  import { report } from '$lib/shell'
  let {
    label,
    value,
    file = false,
    disabled = false,
    onchange,
  }: {
    label: string
    value: string
    file?: boolean
    disabled?: boolean
    onchange: (path: string) => unknown
  } = $props()

  let ticket = 0
  onDestroy(() => {
    ticket++
  })
  async function choose() {
    const current = ++ticket
    const before = value
    try {
      const path = file
        ? await platform.pickFile({ title: t('DEV_Tool_Dialog_Select_File') })
        : await platform.pickFolder({ title: t('DEV_Tool_Dialog_Select_Folder'), ...(value ? { folder: value } : {}) })
      if (current === ticket && before === value && !disabled && path !== null) await onchange(path)
    } catch (error) {
      if (current === ticket) report(error)
    }
  }
</script>

<div class="path">
  <span>{label}</span>
  <TextField {label} {value} target={label} {disabled} oncommit={onchange} />
  <Button icon="FolderOpen" {disabled} onclick={choose}>{t('DEV_KIT_Action_Select')}</Button>
</div>

<style>
  .path {
    display: grid;
    grid-template-columns: minmax(7rem, 0.48fr) minmax(6rem, 1fr) auto;
    align-items: center;
    gap: var(--kit-gap);
  }
  @media (max-width: 46rem) {
    .path {
      grid-template-columns: 1fr auto;
    }
    .path > span:first-child {
      grid-column: 1/-1;
    }
  }
</style>
