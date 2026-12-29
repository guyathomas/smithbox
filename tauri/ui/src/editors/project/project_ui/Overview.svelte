<!-- One project: how it stands, its settings, and what can be done with it. `ProjectOverviewView.cs`. Made anew for each. -->
<script lang="ts">
  import { platform, resource } from '$lib/api'
  import { Button, ErrorPanel, IconButton, Progress, TextField, t } from '$lib/kit'
  import { activateEditor, report, shell } from '$lib/shell'
  import type { ListedProject } from '../../../bindings/sb-core/app_host'
  import EditorSwitches from './EditorSwitches.svelte'
  import Field from './Field.svelte'
  import FolderField from './FolderField.svelte'
  import Maintenance from './Maintenance.svelte'
  import Me3 from './Me3.svelte'
  import { check, editor, editorName, gameName, guidOf, pickFolder, type FolderKind } from './store.svelte'
  import { recheck } from './recheck.svelte'
  import Section from './Section.svelte'

  let { project }: { project: ListedProject } = $props()

  const guid = $derived(guidOf(project))
  const saved = $derived(project.configuration)
  const settings = $derived(editor.settings(project))
  const game = $derived(editor.game(project.gameFolder))
  const failure = $derived(editor.failures.get(guid))

  const isLoading = $derived(shell.loading === guid || project.state === 'Loading')
  const isOpen = $derived(project.open !== null && project.state === 'Loaded')
  const isShown = $derived(isOpen && project.open === shell.selected)
  const busy = $derived(shell.loading !== null)
  const status = $derived(isLoading ? 'Loading' : isShown ? 'Selected' : isOpen ? 'Loaded' : ('Not_Loaded' as const))
  const task = $derived(
    shell.tasks.find((task) => /^project\/(open|reload)$/.test(task.command) && task.state === 'Running'),
  )

  const round = recheck()
  const outdated = { outdated: (event: { kind: string }) => event.kind === 'projects-changed' }
  /** Of what is saved, for the header. */
  const now = resource(() => {
    void round.value
    const { name, projectPath, dataPath } = saved
    return check({ guid, game: project.game, name, projectPath, dataPath })
  }, outdated)
  /** Of what is being edited. */
  const draft = resource(() => {
    void round.value
    const { name, projectPath, dataPath } = settings
    return check({ guid, game: project.game, name, projectPath, dataPath })
  }, outdated)

  const hasDraft = $derived(editor.drafts.has(guid))
  const issue = $derived.by(() => {
    if (draft.error) return draft.error.message
    // As in Create
    if (draft.loading || !draft.value) return undefined
    const problem = draft.value.problems.find((problem) => !problem.isWarning)
    return problem && t(problem.key, ...problem.arguments)
  })

  const failedEditors = $derived(
    (project.open === null ? undefined : shell.editorStates.get(project.open))?.flatMap(({ id, state }) =>
      state?.kind === 'Failed' ? [{ id, error: state.error }] : [],
    ) ?? [],
  )
  const loadedEditors = $derived(
    isShown ? shell.available.filter(({ id }) => shell.stateOf(id)?.kind === 'Loaded') : [],
  )

  const folders = $derived([
    {
      kind: 'project' as const,
      label: 'PROJECT_Header_Project_Path',
      path: saved.projectPath,
      there: now.value?.hasProjectFolder,
    },
    { kind: 'data' as const, label: 'PROJECT_Header_Data_Path', path: saved.dataPath, there: now.value?.hasDataFolder },
  ])
  const pathOf = { project: 'projectPath', data: 'dataPath' } as const
  // Not once another one was chosen, which only has to be applied
  const gone = $derived(
    folders.filter(({ kind, there }) => there === false && settings[pathOf[kind]] === saved[pathOf[kind]]),
  )

  async function choose(kind: FolderKind) {
    const mine = guid
    const path = await pickFolder(kind, '')
    if (path !== null) editor.edit(mine, { [pathOf[kind]]: path })
  }

  let sections = $state({ settings: true, editors: false })
</script>

<div class="overview">
  <header>
    <div class="line">
      <strong class="kit-selectable">{saved.name}</strong>
      <span class="muted">{gameName(project.gameFolder)}</span>
      <span class={['status', { good: isOpen && !isLoading }]} role="status">
        {t(`PROJECT_Header_Status_${status}`)}
      </span>
    </div>
    {#each folders as { kind, label, path, there } (kind)}
      <div class="line">
        <IconButton
          plain
          icon="FolderOpen"
          label={t(there === false ? 'PROJECT_Header_Folder_Missing_TT' : 'PROJECT_Header_Open_Folder_TT')}
          disabled={!there}
          onclick={() => void platform.openFolder(path).catch(report)}
        />
        <span class="muted label">{t(label)}</span>
        <span class={['kit-selectable path', { missing: there === false }]}>{path.trim() || '-'}</span>
      </div>
    {/each}

    {#if isLoading && task}
      <Progress
        value={task.progress}
        label={t('PROJECT_Header_Status_Loading')}
        message={task.message}
        oncancel={() => shell.cancelTask(task.id)}
      />
    {/if}
    <div class="buttons">
      {#if !isOpen}
        <Button
          primary
          icon="Play"
          tip={t('PROJECT_Header_Load_TT')}
          disabled={busy}
          onclick={() => void editor.loadOrSwitch(guid)}
        >
          {t('PROJECT_Header_Load')}
        </Button>
      {:else}
        {#if !isShown}
          <Button
            primary
            icon="Exchange"
            tip={t('PROJECT_Header_Switch_TT')}
            disabled={busy}
            onclick={() => void editor.loadOrSwitch(guid)}
          >
            {t('PROJECT_Header_Switch')}
          </Button>
        {/if}
        {#each loadedEditors as { id, title, icon } (id)}
          <Button primary {icon} onclick={() => activateEditor(id)}>{t(title)}</Button>
        {/each}
        <Button
          icon="Refresh"
          tip={t('PROJECT_Header_Reload_TT')}
          disabled={busy}
          onclick={() => void editor.reload(guid)}
        >
          {t('PROJECT_Configuration_Global_Context_Reload')}
        </Button>
        <Button
          icon="SignOut"
          tip={t('PROJECT_Header_Unload_TT')}
          disabled={busy}
          onclick={() => void editor.unload(guid)}
        >
          {t('PROJECT_Configuration_Global_Context_Unload')}
        </Button>
      {/if}
    </div>
  </header>

  {#if failure}<ErrorPanel error={failure} title={t('PROJECT_Action_Failed')} />{/if}
  {#each gone as { kind } (kind)}
    <div class="notice" role="alert">
      <p>{t(kind === 'data' ? 'PROJECT_Data_Folder_Gone' : 'PROJECT_Folder_Gone')}</p>
      <div class="buttons">
        <Button icon="FolderOpen" onclick={() => void choose(kind).catch(report)}>
          {t(`PROJECT_Configuration_Action_Select_${kind === 'data' ? 'Data' : 'Project'}_Directory`)}
        </Button>
        {#if kind === 'data' && game?.installed}
          {const installed = $derived(game.installed)}
          <Button
            icon="Steam"
            tip={t('PROJECT_Configuration_Action_Use_Steam_Data_Directory_TT', installed)}
            onclick={() => editor.edit(guid, { dataPath: installed })}
          >
            {t('PROJECT_Configuration_Action_Use_Steam_Data_Directory')}
          </Button>
        {/if}
      </div>
    </div>
  {/each}
  {#each failedEditors as { id, error } (id)}
    <ErrorPanel {error} title={t('EDITOR_Fault_Title', editorName(id))} onretry={() => void editor.reload(guid)} />
  {/each}

  <!-- Above the sections, so that it is seen whichever one was edited -->
  {#if hasDraft}
    <div class="notice apply">
      <p>{t(project.open !== null ? 'PROJECT_Overview_Unsaved_Changes_Active' : 'PROJECT_Overview_Unsaved_Changes')}</p>
      <div class="buttons">
        <Button
          primary
          icon="Check"
          disabled={issue !== undefined && t('PROJECT_Overview_Update_Blocked_TT', issue)}
          tip={issue === undefined ? t('PROJECT_Configuration_Action_Update_Project_TT') : undefined}
          onclick={() => void editor.update(guid)}
        >
          {t('PROJECT_Configuration_Action_Update_Project')}
        </Button>
        <Button
          icon="Undo"
          data-cancel
          tip={t('PROJECT_Configuration_Action_Revert_Project_TT')}
          onclick={() => editor.drafts.delete(guid)}
        >
          {t('PROJECT_Configuration_Action_Revert_Project')}
        </Button>
      </div>
    </div>
  {/if}

  <Section title={t('PROJECT_Overview_Settings')} tip={t('PROJECT_Overview_Settings_TT')} bind:open={sections.settings}>
    <Field
      title={t('PROJECT_Configuration_Header_Project_Name')}
      tip={t('PROJECT_Configuration_Header_Project_Name_TT')}
      field="Name"
      problems={draft.value?.problems}
    >
      <TextField
        value={settings.name}
        target={guid}
        label={t('PROJECT_Configuration_Header_Project_Name')}
        placeholder={t('PROJECT_Configuration_Project_Name_Input_Hint')}
        oncommit={(name, guid) => editor.edit(guid, { name })}
      />
    </Field>
    <Field
      title={t('PROJECT_Configuration_Header_Project_Type')}
      tip={t('PROJECT_Configuration_Header_Project_Type_TT')}
    >
      <span>{gameName(project.gameFolder)}</span>
      <span class="muted">{t('PROJECT_Field_Type_Fixed')}</span>
    </Field>
    <FolderField
      kind="project"
      title={t('PROJECT_Configuration_Header_Project_Directory')}
      value={settings.projectPath}
      {game}
      check={draft.value}
      target={guid}
      onchange={(projectPath, guid) => editor.edit(guid, { projectPath })}
    />
    <FolderField
      kind="data"
      title={t('PROJECT_Configuration_Header_Data_Directory')}
      value={settings.dataPath}
      {game}
      check={draft.value}
      target={guid}
      onchange={(dataPath, guid) => editor.edit(guid, { dataPath })}
    />
    <Field
      title={t('PROJECT_Configuration_Data_Header_Group_Tag')}
      tip={t('PROJECT_Configuration_Data_Header_Group_Tag_TT')}
    >
      <TextField
        value={settings.folderTag}
        target={guid}
        label={t('PROJECT_Configuration_Data_Header_Group_Tag')}
        placeholder={t('PROJECT_Configuration_Group_Tag_Hint')}
        oncommit={(folderTag, guid) => editor.edit(guid, { folderTag })}
      />
    </Field>
  </Section>

  <Section title={t('PROJECT_Overview_Editors')} tip={t('PROJECT_Overview_Editors_TT')} bind:open={sections.editors}>
    <p>{t('PROJECT_Overview_Editors_Hint')}</p>
    <EditorSwitches
      {game}
      materialData={settings.enableExternalMaterialData}
      isOn={(id) => settings.editors.includes(id)}
      onchange={(changed) => {
        const others = settings.editors.filter((id) => !(id in changed))
        editor.edit(guid, { editors: [...others, ...Object.keys(changed).filter((id) => changed[id])] })
      }}
    />
  </Section>

  <Me3 {guid} round={round.value} />
  {#key JSON.stringify([saved.projectPath, saved.dataPath])}
    <Maintenance {guid} />
  {/key}
</div>

<style>
  .overview {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }

  header {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0.7rem;
    border: 1px solid var(--kit-line);
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-height: var(--kit-control);
  }

  strong {
    color: var(--ImGui_AliasName_Text);
    font-size: 1.1rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .status {
    margin-left: auto;
    white-space: nowrap;
  }

  .good {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .label {
    flex: none;
    width: 4rem;
  }

  .path {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .missing {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  header .buttons {
    margin-top: 0.3rem;
  }

  p {
    margin: 0;
  }

  .notice {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.6rem 0.8rem;
    border-left: 3px solid var(--ImGui_AliasName_Text);
    background: color-mix(in srgb, var(--ImGui_AliasName_Text) 8%, var(--ImGui_ChildBg));
  }

  .apply {
    position: sticky;
    z-index: 1;
    top: -0.8rem;
  }
</style>
