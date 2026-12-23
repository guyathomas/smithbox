<!-- With no projects: what a project is, and the ways to make one. -->
<script lang="ts">
  import { Button, EmptyState, t, tooltip } from '$lib/kit'
  import { editor, gameName } from './projects.svelte'

  const installed = $derived(editor.games?.games.filter((game) => game.installed) ?? [])
</script>

<div class="welcome">
  <EmptyState title={t('PROJECT_Start_Title')} text={t('PROJECT_Start_Body')} />
  {#if installed.length}
    <h3 {@attach tooltip(t('PROJECT_Start_Detected_Header_TT'))}>{t('PROJECT_Start_Detected_Header')}</h3>
    <div class="games">
      {#each installed as game (game.game)}
        <Button tip={t('PROJECT_Start_Create_For_Game_TT', game.installed)} onclick={() => editor.showCreate(game)}>
          {t('PROJECT_Start_Create_For_Game', gameName(game.folder))}
        </Button>
      {/each}
    </div>
    <h3>{t('PROJECT_Start_Other_Header')}</h3>
  {/if}
  <div class="ways">
    <Button
      primary={!installed.length}
      icon="Plus"
      tip={t('PROJECT_Sidebar_New_Project_TT')}
      onclick={() => editor.showCreate()}
    >
      {t('PROJECT_Sidebar_New_Project')}
    </Button>
    <Button icon="Download" tip={t('PROJECT_Sidebar_Import_Project_TT')} onclick={() => void editor.import()}>
      {t('PROJECT_Sidebar_Import_Project')}
    </Button>
  </div>
</div>

<style>
  .welcome {
    align-self: center;
    max-width: 42rem;
    padding-top: 2rem;
  }

  h3 {
    margin: 1rem 0 0.4rem;
    font-size: inherit;
    font-weight: 600;
    text-align: center;
  }

  .games {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(17rem, 1fr));
    gap: 0.4rem;
  }

  .ways {
    display: flex;
    justify-content: center;
    gap: 0.4rem;
  }
</style>
