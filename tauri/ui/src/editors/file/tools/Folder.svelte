<!-- The folder that a tool works in: the one of the settings, or else the one that Rust says. -->
<script lang="ts">
  import { ApiError, platform, type Resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t, TextField } from '$lib/kit'
  import { run } from '../ui/shared.svelte'

  interface Props {
    title: string
    tip?: string
    hint: string
    folder: Resource<string>
    /** For the file dialog. */
    place: string
    disabled?: boolean
    pick: { label: string; tip: string; title: string }
    onchange: (folder: string) => void
  }
  let { title, tip, hint, folder, place, disabled = false, pick, onchange }: Props = $props()

  async function choose() {
    const picked = await platform.pickFolder({
      title: pick.title,
      place,
      ...(folder.value ? { folder: folder.value } : {}),
    })
    if (picked) onchange(picked)
  }
</script>

<Section {title} {tip}>
  {#if folder.error}<ErrorPanel error={ApiError.from(folder.error)} compact />{/if}
  <!-- Explorer copies a path with quotation marks around it -->
  <TextField
    value={folder.value ?? ''}
    label={title}
    placeholder={hint}
    {disabled}
    oncommit={(text) => onchange(text.trim().replace(/^"(.*)"$/, '$1'))}
  />
  <div class="buttons">
    <Button {disabled} tip={pick.tip} onclick={() => run(choose())}>{pick.label}</Button>
    <Button
      disabled={!folder.value}
      tip={folder.value ?? ''}
      onclick={() => folder.value && run(platform.openFolder(folder.value))}
    >
      {t('FILE_FileExporter_Open_Export_Dir_Action')}
    </Button>
  </div>
</Section>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
