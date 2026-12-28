<script lang="ts">
  import { LinkState, WorldActions, useGameLink } from '$lib/game-link'
  import { Section, t } from '$lib/kit'
  const link = useGameLink()
</script>

<div class="tool">
  <p>{t('MAP_WorldReloader_Description')}</p>
  <Section title={t('MAP_WorldReloader_Game_Header')}>
    <LinkState />
  </Section>
  <Section title={t('GAMELINK_World_Header')}>
    <p>
      {t(
        link.value?.worldReloadSaves
          ? 'MAP_WorldReloader_World_Header_TT'
          : 'MAP_WorldReloader_World_Header_No_Save_TT',
      )}
    </p>
    <WorldActions />
  </Section>
</div>

<style>
  .tool {
    padding: 0.5rem;
    height: 100%;
    overflow: auto;
  }
  p {
    margin: 0.5rem 0;
  }
</style>
