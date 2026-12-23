<!-- A new project in four steps, each with its own check. `ProjectCreateView.cs` -->
<script lang="ts">
  import { ApiError, resource, startAppTask } from '$lib/api'
  import { Button, Combo, TextField, t } from '$lib/kit'
  import { shell } from '$lib/shell'
  import EditorSwitches from './EditorSwitches.svelte'
  import Field from './Field.svelte'
  import FolderField from './FolderField.svelte'
  import { check, editor, gameName } from './projects.svelte'
  import Section from './Section.svelte'
  import { recheck } from './recheck.svelte'

  const form = $derived(editor.form)
  const games = $derived(editor.games?.games ?? [])
  const game = $derived(games.find((game) => game.game === form.game))

  const round = recheck()
  const checked = resource(
    () => {
      void round.value
      const { game, name, projectPath, dataPath } = form
      return check({ guid: null, game, name, projectPath, dataPath })
    },
    { outdated: (event) => event.kind === 'projects-changed' },
  )
  const result = $derived(checked.value)

  const issue = $derived.by(() => {
    if (checked.error) return checked.error.message
    // A press right after a field was left comes before the answer, and Rust checks again anyway
    if (checked.loading || !result) return undefined
    const problem = result.problems.find((problem) => !problem.isWarning)
    return problem && t(problem.key, ...problem.arguments)
  })

  let advanced = $state(false)
  let busy = $state(false)
  async function create() {
    busy = true
    await editor.create()
    busy = false
  }

  let folderFailed = $state('')
  async function createFolder() {
    folderFailed = ''
    try {
      form.projectPath = await startAppTask('project/create-folder', form.name).done
    } catch (error) {
      folderFailed = ApiError.from(error).message
    }
  }
</script>

<div class="create">
  <div>
    <h3>{t('PROJECT_Create_Title')}</h3>
    <p>{t('PROJECT_Create_Hint')}</p>
  </div>

  <Field
    title={t('PROJECT_Create_Step_Game')}
    tip={t('PROJECT_Configuration_Header_Project_Type_TT')}
    field="Game"
    problems={result?.problems}
  >
    <Combo
      value={game?.folder ?? ''}
      label={t('PROJECT_Configuration_Header_Project_Type')}
      placeholder={t('PROJECT_Enum_ProjectType_Undefined')}
      filter={false}
      options={games.map(({ folder }) => ({ value: folder, label: gameName(folder) }))}
      onselect={(folder) => editor.chooseGame(editor.game(folder))}
    />
  </Field>

  <FolderField
    kind="data"
    title={t('PROJECT_Create_Step_Data')}
    value={form.dataPath}
    {game}
    check={result}
    target=""
    onchange={(path) => (form.dataPath = path)}
  />

  <Field
    title={t('PROJECT_Create_Step_Name')}
    tip={t('PROJECT_Configuration_Header_Project_Name_TT')}
    field="Name"
    problems={result?.problems}
  >
    <TextField
      value={form.name}
      label={t('PROJECT_Configuration_Header_Project_Name')}
      placeholder={(!form.name.trim() && result?.name) || t('PROJECT_Configuration_Project_Name_Input_Hint')}
      oncommit={(name) => (form.name = name)}
    />
    {#if !form.name.trim() && result?.name}<p class="muted">{t('PROJECT_Field_Name_From_Folder')}</p>{/if}
  </Field>

  <FolderField
    kind="project"
    title={t('PROJECT_Create_Step_Project')}
    value={form.projectPath}
    {game}
    check={result}
    target=""
    onchange={(path) => (form.projectPath = path)}
  >
    {#if result?.newFolder && result.newFolder !== form.projectPath}
      <Button icon="Plus" tip={t('PROJECT_Create_New_Folder_TT', result.newFolder)} onclick={() => void createFolder()}>
        {t('PROJECT_Create_New_Folder')}
      </Button>
    {/if}
  </FolderField>
  {#if folderFailed}<p class="failed" role="alert">{folderFailed}</p>{/if}

  <Section title={t('PROJECT_Create_Advanced')} bind:open={advanced}>
    <Field
      title={t('PROJECT_Configuration_Data_Header_Group_Tag')}
      tip={t('PROJECT_Configuration_Data_Header_Group_Tag_TT')}
    >
      <TextField
        value={form.folderTag}
        label={t('PROJECT_Configuration_Data_Header_Group_Tag')}
        placeholder={t('PROJECT_Configuration_Group_Tag_Hint')}
        oncommit={(tag) => (form.folderTag = tag)}
      />
    </Field>
    <Field
      title={t('PROJECT_Configuration_Header_Available_Editors')}
      tip={t('PROJECT_Configuration_Header_Available_Editors_TT')}
    >
      <EditorSwitches
        {game}
        materialData
        isOn={(id) => !form.editorsOff.includes(id)}
        onchange={(changed) => {
          const others = form.editorsOff.filter((id) => !(id in changed))
          form.editorsOff = [...others, ...Object.keys(changed).filter((id) => !changed[id])]
        }}
      />
    </Field>
  </Section>

  <div class="buttons">
    <Button
      primary
      icon="Check"
      disabled={busy || (issue !== undefined && t('PROJECT_Create_Blocked_TT', issue))}
      tip={issue !== undefined
        ? undefined
        : t(shell.loading === null ? 'PROJECT_Create_Action_TT' : 'PROJECT_Create_Loading_TT')}
      onclick={() => void create()}
    >
      {t('PROJECT_Create_Action')}
    </Button>
    <Button data-cancel tip={t('PROJECT_Create_Cancel_TT')} onclick={() => editor.cancelCreate()}>
      {t('PROJECT_Create_Cancel')}
    </Button>
  </div>
</div>

<style>
  .create {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  h3 {
    margin: 0 0 0.2rem;
    color: var(--ImGui_AliasName_Text);
    font-size: 1.1rem;
    font-weight: 600;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .failed {
    color: var(--kit-error);
    white-space: pre-line;
  }

  .buttons {
    display: flex;
    gap: 0.4rem;
  }
</style>
