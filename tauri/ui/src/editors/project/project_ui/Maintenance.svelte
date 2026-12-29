<!-- Deleting the copies that saves leave, and taking the project off the list. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { ApiError, startAppTask, type Task, type TaskInfo } from '$lib/api'
  import { Button, Confirm, ErrorPanel, Progress, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { BackupKind, FoundBackups } from '../../../bindings/ed-project/project_ui'
  import { editor } from './store.svelte'
  import Section from './Section.svelte'

  let { guid }: { guid: string } = $props()

  let open = $state(false)
  let search = $state.raw<Task<FoundBackups>>()
  let progress = $state.raw<TaskInfo>()
  let review = $state.raw<{ owner: string; title: string; text: string; id: number; count: number }>()
  let deleting = $state(false)
  const busy = $derived(!!search || !!review || deleting)
  let result = $state<string[]>([])
  let failure = $state.raw<ApiError>()

  function question(kind: BackupKind, found: FoundBackups): string {
    if (kind === 'Folders') {
      return t(
        'PROJECT_Configuration_Dialog_Delete_Comprehensive_Backups',
        found.count,
        found.size,
        found.names[0],
        found.last,
      )
    }
    const names = found.names.map((name) => `\n${name}`).join('') + (found.count > found.names.length ? '\n....' : '')
    const kept = found.keptOriginals ? t('PROJECT_Configuration_Dialog_Backup_Bak_Excluded') : ''
    return t(
      'PROJECT_Configuration_Dialog_Delete_Backup_Files_Summary',
      found.bakCount,
      found.count - found.bakCount,
      found.size,
      names + kept,
    )
  }

  function cancelSearch() {
    const task = search
    if (!task) return
    // A completed task can still deliver its result after a cancellation.
    search = undefined
    progress = undefined
    void task.cancel().catch(report)
  }

  // The overview is keyed by project and maintenance by saved folders. Never cancel a deletion already approved.
  onDestroy(cancelSearch)

  async function find(kind: BackupKind) {
    if (busy) return
    const owner = guid
    result = []
    failure = undefined
    const task: Task<FoundBackups> = startAppTask(
      'project/find-backups',
      { guid: owner, kind },
      {
        onprogress(info) {
          if (search === task) progress = info
        },
      },
    )
    search = task
    try {
      const found = await task.done
      if (search !== task || owner !== guid || editor.selected !== owner) return
      if (!found.count) {
        result = [
          t(`PROJECT_Configuration_Dialog_No_${kind === 'Files' ? 'Backup_Files' : 'Comprehensive_Backups'}`),
          ...(found.keptOriginals ? [t('PROJECT_Configuration_Dialog_Backup_Bak_Excluded').trim()] : []),
        ]
        return
      }
      const title = t(
        `PROJECT_Configuration_Action_Delete_${kind === 'Files' ? 'Backup_Files' : 'Comprehensive_Backups'}`,
      )
      review = { owner, title, text: question(kind, found), id: found.id, count: found.count }
    } catch (error) {
      const reason = ApiError.from(error)
      if (search === task && reason.code !== 'Cancelled') failure = reason
    } finally {
      if (search === task) {
        search = undefined
        progress = undefined
      }
    }
  }

  async function removeApproved() {
    const approved = review
    review = undefined
    if (!approved || approved.owner !== guid || editor.selected !== guid) return
    deleting = true
    try {
      const failed = await startAppTask('project/delete-backups', approved.id).done
      result = [t('PROJECT_Backups_Deleted', approved.count - failed.length), ...failed]
    } catch (error) {
      failure = ApiError.from(error)
    } finally {
      deleting = false
    }
  }
</script>

<Section title={t('PROJECT_Overview_Maintenance')} tip={t('PROJECT_Overview_Maintenance_TT')} bind:open>
  <p>{t('PROJECT_Overview_Maintenance_Hint')}</p>
  <div class="buttons">
    <Button
      disabled={busy}
      tip={t('PROJECT_Configuration_Action_Delete_Backup_Files_TT')}
      onclick={() => void find('Files')}
    >
      {t('PROJECT_Configuration_Action_Delete_Backup_Files')}
    </Button>
    <Button
      disabled={busy}
      tip={t('PROJECT_Configuration_Action_Delete_Comprehensive_Backups_TT')}
      onclick={() => void find('Folders')}
    >
      {t('PROJECT_Configuration_Action_Delete_Comprehensive_Backups')}
    </Button>
  </div>
  {#if search}
    <Progress
      value={progress?.progress ?? null}
      label={t('PROJECT_Backups_Searching')}
      message={progress?.message}
      oncancel={cancelSearch}
    />
  {/if}
  {#if result.length}
    <div role="status">
      {#each result as line, at (at)}<p>{line}</p>{/each}
    </div>
  {/if}
  {#if failure}<ErrorPanel error={failure} />{/if}
  <div class="buttons remove">
    <Button icon="Trash" tip={t('PROJECT_Overview_Remove_Project_TT')} onclick={() => void editor.remove(guid)}>
      {t('PROJECT_Overview_Remove_Project')}
    </Button>
  </div>
</Section>

{#if review && review.owner === guid && editor.selected === guid}
  <Confirm
    open
    title={review.title}
    text={review.text}
    accept={review.title}
    danger
    onaccept={() => void removeApproved()}
    oncancel={() => (review = undefined)}
  />
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .remove :global(button) {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
