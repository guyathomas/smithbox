<!-- Adds the icon of an item to the icon sheets and to the movies that show it (`ItemIconInjectorTool.cs`). -->
<script lang="ts">
  import { platform, resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    ErrorPanel,
    IconButton,
    Progress,
    RangeField,
    Section,
    Select,
    t,
    TextField,
    tooltip,
  } from '$lib/kit'
  import { isOf, isWritten, run, useSettings, useTextures } from '../ui/shared.svelte'
  import { finish, images } from '../ui/transfer'

  const { api, view, shared } = useTextures()
  const settings = useSettings()
  const PAGE = 1000

  let id = $state(0)
  let image = $state('')
  let atlas = $state('')
  let result = $state.raw<{ message: string; failed: string[] }>()

  const answer = resource(
    async () => {
      const of = id
      // Only the first time after the editor was loaded does it look at the movies
      await api.startTask('texture/item-icon/scan').done
      return { of, info: await api.call('texture/item-icon/state', { id: of }) }
    },
    {
      outdated: (event, value) =>
        isOf(event, api.id, view.view) ||
        isWritten(event, api.id) ||
        (event.kind === 'doc-changed' &&
          event.project === api.id &&
          (value?.info ? event.docs.some((doc) => value.info!.docs.includes(doc)) : true)),
    },
  )
  /** Of the last icon until the new one is known. */
  const info = $derived(answer.value?.info ?? undefined)
  const withPage = $derived(info?.movies.filter(({ hasPage }) => hasPage) ?? [])
  const showing = $derived(withPage.filter(({ shows }) => shows))
  const existing = $derived(info?.sheets.filter(({ hasIcon }) => hasIcon) ?? [])
  const file = $derived(image.trim().replace(/^"+|"+$/g, ''))
  const chosen = $derived(info?.sheets.find((sheet) => `${sheet.atlas}` === atlas))

  const pagesText = $derived(info?.pages.map((page) => `${page * PAGE}–${page * PAGE + PAGE - 1}`).join(', ') ?? '')
  const moviesText = $derived(
    info?.movies
      .map(({ name, hasPage, shows }) => {
        const key = shows ? 'Shown' : hasPage ? 'Will_Add' : 'No_Page'
        return `${name}: ${t(`TEXVIEW_IconInjector_Movie_${key}`)}`
      })
      .join('\n'),
  )
  const sheets = $derived([
    { value: '', label: t('TEXVIEW_IconInjector_Sheet_Automatic') },
    ...(info?.sheets ?? []).map((sheet) => ({
      value: `${sheet.atlas}`,
      label: t('TEXVIEW_IconInjector_Sheet_Label', sheet.name, sheet.icons),
    })),
  ])
  const isBusy = $derived(shared.importing.running)
  const canAdd = $derived(
    !isBusy &&
      answer.value?.of === id &&
      withPage.length > 0 &&
      (file ? true : existing.length > 0 && showing.length < withPage.length),
  )

  async function browse() {
    const picked = await platform.pickFile({ ...images, title: t('TEXVIEW_IconInjector_Dialog') })
    if (picked) image = picked
  }
  async function add() {
    result = undefined
    const args = { view: view.view, id, image: file || null, atlas: file && chosen ? chosen.atlas : null }
    const { value } = await finish(shared.importing, (options) => api.startTask('texture/item-icon/add', args, options))
    if (value) result = value
  }
</script>

<div class="page">
  <p>{t('TEXVIEW_IconInjector_Hint')}</p>
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if !answer.value}
    <Progress value={null} label={t('TEXVIEW_IconInjector_Scanning')} />
  {:else if !info}
    <p>{t('TEXVIEW_IconInjector_None')}</p>
  {:else}
    <Section title={t('TEXVIEW_IconInjector_Id')} tip={t('TEXVIEW_IconInjector_Id_TT')}>
      <RangeField
        value={id}
        range={{ min: 0, max: 99999, perUnit: 1 }}
        bare
        live
        label={t('TEXVIEW_IconInjector_Id')}
        onchange={(value) => void ((id = value), (result = undefined))}
      />
      {#if info}
        <p class="muted">{info.name}</p>
        {#if withPage.length}
          <p {@attach tooltip(moviesText)}>
            {t('TEXVIEW_IconInjector_Movies', withPage.length, info.movies.length, showing.length)}
          </p>
        {:else}
          <p class="warning">{t('TEXVIEW_IconInjector_No_Page', Math.floor(id / PAGE), pagesText)}</p>
        {/if}
        <p>
          {existing.length
            ? t('TEXVIEW_IconInjector_Cell_Found', existing.map(({ name }) => name).join(', '))
            : t('TEXVIEW_IconInjector_Cell_None')}
        </p>
      {/if}
    </Section>
    <Section title={t('TEXVIEW_IconInjector_Image')} tip={t('TEXVIEW_IconInjector_Image_TT')}>
      <div class="file" oninput={(event) => (image = (event.target as HTMLInputElement).value)}>
        <TextField
          value={image}
          maxlength={1024}
          label={t('TEXVIEW_IconInjector_Image')}
          oncommit={(text) => void (image = text)}
        />
        <IconButton icon="FolderOpen" label={t('TEXVIEW_IconInjector_Browse')} onclick={() => run(browse())} />
      </div>
    </Section>
    {#if info && !existing.length && info.sheets.length}
      <Section title={t('TEXVIEW_IconInjector_Sheet')} tip={t('TEXVIEW_IconInjector_Sheet_TT')}>
        <Select
          value={chosen ? atlas : ''}
          options={sheets}
          label={t('TEXVIEW_IconInjector_Sheet')}
          onselect={(value) => void (atlas = value)}
        />
        <Checkbox
          checked={settings.values.TextureViewerImport_GrowSheet ?? false}
          tip={t('TEXVIEW_IconInjector_Grow_Sheet_TT')}
          onchange={(on) => settings.set({ TextureViewerImport_GrowSheet: on })}
        >
          {t('TEXVIEW_TexImport_Grow_Sheet')}
        </Checkbox>
      </Section>
    {/if}
    <Button
      primary
      disabled={!canAdd}
      tip={t(`TEXVIEW_IconInjector_Add${file ? '' : '_Movies_Only'}_TT`)}
      onclick={() => run(add())}
    >
      {t(`TEXVIEW_IconInjector_Add${file ? '' : '_Movies_Only'}`)}
    </Button>
    {#if isBusy}
      <p class="muted">{t('TEXVIEW_IconInjector_Status_Encoding')}</p>
    {:else if result}
      <p role="status" class={{ warning: result.failed.length > 0 }}>
        {[result.message, ...result.failed].filter(Boolean).join('\n')}
      </p>
    {:else if shared.importing.error}
      <ErrorPanel error={shared.importing.error} compact />
    {/if}
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.4rem;
  }

  .file {
    display: grid;
    grid-template-columns: minmax(0, 1fr) max-content;
    gap: 0.3rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
