<!-- Faces in files: saving the shown one, and taking one from a library or another place (`FaceGenLibraryTool.cs`). -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, Checkbox, EmptyState, ErrorPanel, Rows, SearchField, Section, t, TextField, tooltip } from '$lib/kit'
  import type { FaceFileInfo, FaceLibrary, SaveFaceTo } from '../../../bindings/ed-facegen/facegen_core'
  import { useFaces } from './shared.svelte'

  const faces = useFaces()
  const { api, state: kept } = faces
  const panel = $derived(faces.panel)
  const face = $derived(panel?.face ?? null)

  const libraries = [
    ['Shared', 'FACEGEN_Library_Shared'],
    ['Project', 'FACEGEN_Library_Project'],
  ] as const
  const filters = [{ name: 'JSON', extensions: ['json'] }]

  async function read(library: FaceLibrary) {
    await kept.reading.run((options) => {
      const task = api.startTask('facegen/library', { library }, options)
      void task.done.then(
        (files) => (kept.libraries[library] = files),
        () => undefined,
      )
      return task
    })
  }
  $effect(() => {
    if (!kept.libraries[kept.library] && !kept.reading.running && !kept.reading.error) void read(kept.library)
  })

  // Save. The name begins as that of the face, and is the user's until another one is shown
  let typed = $state<{ row: number; name: string }>()
  const name = $derived(
    typed && typed.row === face?.row ? typed.name : face?.name.trim() ? face.name : `${panel?.paramName} ${face?.id}`,
  )
  let saved = $state('')

  async function save(to: SaveFaceTo) {
    if (!face) return
    saved = ''
    const path = await api.startTask('facegen/save', { row: face.row, name, to }).done
    saved = t('FACEGEN_Library_Saved', path)
    for (const [library] of libraries) delete kept.libraries[library]
  }

  async function exportFile() {
    const { folder } = await folderOf(kept.saveTo)
    const path = await platform.pickSavePath({ title: t('FACEGEN_Library_Export_File'), folder, filters })
    if (path !== null) await save({ kind: 'File', path })
  }

  const folderOf = async (library: FaceLibrary) =>
    kept.libraries[library] ?? (await api.startTask('facegen/library', { library }).done)

  // Libraries
  const files = $derived(kept.libraries[kept.library]?.files ?? [])
  const detail = ({ source }: FaceFileInfo) =>
    source ? `${source.game} ${source.param} ${source.id}` : t('FACEGEN_Library_Unreadable')
  const shown = $derived.by(() => {
    const text = kept.search.trim().toLowerCase()
    return files.filter((file) => `${file.name}\n${detail(file)}`.toLowerCase().includes(text))
  })

  async function openFolder() {
    await platform.openFolder(await api.startTask('facegen/library/folder', { library: kept.library }).done)
  }

  function pick(file: FaceFileInfo) {
    kept.picked = file
    kept.notes = []
  }

  async function pickFile() {
    const { folder } = await folderOf(kept.library)
    const path = await platform.pickFile({ title: t('FACEGEN_Library_Import_File'), folder, filters })
    if (path === null) return
    const file = await api.startTask('facegen/file', { path }).done
    if (file.error !== null) throw new Error(t('FACEGEN_Library_Load_Failed', path, file.error))
    pick(file)
  }

  // Import
  const picked = $derived(kept.picked)
  const source = $derived(picked?.source ?? null)
  const isSameParam = $derived(
    !!source?.isSameGame && source.param.toLowerCase() === (panel?.paramName ?? '').toLowerCase(),
  )
  const savedAt = (time: string) => {
    const date = new Date(time)
    const two = (part: number) => String(part).padStart(2, '0')
    const day = `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`
    return Number.isNaN(date.getTime()) ? time : `${day} ${two(date.getHours())}:${two(date.getMinutes())}`
  }

  async function take(asNew: boolean) {
    if (!picked || !face) return
    const args = { path: picked.path, row: face.row, options: $state.snapshot(kept.take), asNew }
    kept.notes = (await api.startTask('facegen/import', args).done).notes
  }
</script>

{#snippet choice(group: 'saveTo' | 'library', label: string)}
  <div class="line" role="radiogroup" aria-label={label}>
    {#each libraries as [value, text] (value)}
      <label {@attach tooltip(t(`${text}_TT`))}>
        <input type="radio" name="facegen-{group}-{api.id}" {value} bind:group={kept[group]} />
        {t(text)}
      </label>
    {/each}
  </div>
{/snippet}

{#snippet line(at: number)}
  {const file = $derived(shown[at])}
  {#if file}
    <button
      type="button"
      class="file"
      aria-pressed={picked?.path === file.path}
      disabled={!file.source}
      onclick={() => pick(file)}
      {@attach tooltip(file.error ?? file.path)}
    >
      <span class="kit-cut">{file.name}</span>
      <span class={{ detail: true, other: file.source && !file.source.isSameGame }}>{detail(file)}</span>
    </button>
  {/if}
{/snippet}

<div class="page">
  <p>{t('FACEGEN_Library_Hint')}</p>
  <Section title={t('FACEGEN_Library_Save_Header')} tip={t('FACEGEN_Library_Save_Header_TT')}>
    {#if face}
      <div class="stack">
        <TextField
          value={name}
          target={face.row}
          label={t('FACEGEN_Properties_Name_Hint')}
          placeholder={t('FACEGEN_Properties_Name_Hint')}
          oncommit={(name, row) => void (typed = { row, name })}
        />
        {@render choice('saveTo', t('FACEGEN_Library_Save_Header'))}
        <div class="line">
          <Button tip={t('FACEGEN_Library_Save_TT')} onclick={() => save({ kind: 'Library', library: kept.saveTo })}>
            {t('FACEGEN_Library_Save')}
          </Button>
          <Button tip={t('FACEGEN_Library_Export_File_TT')} onclick={exportFile}>
            {t('FACEGEN_Library_Export_File')}
          </Button>
        </div>
        {#if saved}<p role="status">{saved}</p>{/if}
      </div>
    {:else}
      <p>{t('FACEGEN_Properties_No_Face')}</p>
    {/if}
  </Section>
  <Section title={t('FACEGEN_Library_List_Header')} tip={t('FACEGEN_Library_List_Header_TT')}>
    <div class="stack">
      {@render choice('library', t('FACEGEN_Library_List_Header'))}
      <div class="line">
        <Button onclick={() => read(kept.library)}>{t('FACEGEN_Library_Refresh')}</Button>
        <Button onclick={openFolder}>{t('FACEGEN_Library_Open_Folder')}</Button>
        <Button tip={t('FACEGEN_Library_Import_File_TT')} onclick={pickFile}>{t('FACEGEN_Library_Import_File')}</Button>
      </div>
      <SearchField
        value={kept.search}
        onfilter={(text) => void (kept.search = text)}
        placeholder={t('FACEGEN_Library_Filter_Hint')}
        label={t('FACEGEN_Library_Filter_Hint')}
        tip={t('FACEGEN_Library_Filter_Hint')}
      />
      {#if kept.reading.error}
        <ErrorPanel error={kept.reading.error} onretry={() => read(kept.library)} compact />
      {:else}
        <div class="files">
          {#if shown.length}
            <Rows count={shown.length} row={line} aria-label={t('FACEGEN_Library_List_Header')} />
          {:else if kept.libraries[kept.library]}
            <EmptyState title={t(files.length ? 'FACEGEN_Library_None_Found' : 'FACEGEN_Library_Empty')} />
          {/if}
        </div>
      {/if}
    </div>
  </Section>
  {#if picked && source}
    <Section title={t('FACEGEN_Library_Import_Header', picked.name)} tip={t('FACEGEN_Library_Import_Header_TT')}>
      <div class="stack">
        <p>{t('FACEGEN_Library_From', source.game, source.param, source.id, savedAt(source.saved))}</p>
        {#if !isSameParam}
          <p class="other">
            {source.isSameGame
              ? t('FACEGEN_Library_Other_Param', source.param)
              : t('FACEGEN_Library_Other_Game', source.game)}
          </p>
        {/if}
        <Checkbox
          checked={kept.take.shape}
          tip={t('FACEGEN_Import_Shape_TT')}
          onchange={(on) => void (kept.take.shape = on)}
        >
          {t('FACEGEN_Import_Shape')}
        </Checkbox>
        <Checkbox
          checked={kept.take.colors}
          tip={t('FACEGEN_Import_Colours_TT')}
          onchange={(on) => void (kept.take.colors = on)}
        >
          {t('FACEGEN_Import_Colours')}
        </Checkbox>
        <Checkbox
          checked={kept.take.parts}
          disabled={!source.isSameGame}
          tip={t(source.isSameGame ? 'FACEGEN_Import_Parts_TT' : 'FACEGEN_Import_Parts_Other_Game_TT')}
          onchange={(on) => void (kept.take.parts = on)}
        >
          {t('FACEGEN_Import_Parts')}
        </Checkbox>
        <Checkbox
          checked={kept.take.other}
          disabled={!isSameParam}
          tip={t('FACEGEN_Import_Other_TT')}
          onchange={(on) => void (kept.take.other = on)}
        >
          {t('FACEGEN_Import_Other')}
        </Checkbox>
        <div class="line">
          <Button tip={t('FACEGEN_Import_Apply_TT')} disabled={!face} onclick={() => take(false)}>
            {t('FACEGEN_Import_Apply')}
          </Button>
          <Button tip={t('FACEGEN_Import_New_TT')} disabled={!face} onclick={() => take(true)}>
            {t('FACEGEN_Import_New')}
          </Button>
        </div>
        {#if kept.notes.length}
          <ul role="status">
            {#each kept.notes as note, at (at)}<li>{note}</li>{/each}
          </ul>
        {/if}
      </div>
    </Section>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  .stack {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.35rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.6rem;
  }

  .files {
    display: grid;
    height: 11rem;
    border: 1px solid var(--kit-line);
    resize: vertical;
    overflow: hidden;
  }

  .file {
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
    width: 100%;
    padding: 0.1rem 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  .file[aria-pressed='true'] {
    background: var(--ImGui_Header);
  }

  .file:disabled {
    color: var(--kit-faint);
  }

  .detail {
    flex: none;
    color: var(--kit-muted);
  }

  .other,
  .detail.other {
    color: var(--ImGui_Warning_Text_Color);
  }

  ul {
    margin: 0;
    padding-left: 1.2rem;
  }
</style>
