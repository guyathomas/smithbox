import { resource, useProject, type Resource } from '$lib/api'
import type { GameLinkInfo } from '../../bindings/sb-process/game_link'

/**
 * The connection to the running game, kept up to date. This alone doesn't look for the game: only what a tool wants from
 * it does. Call it while a component is made.
 */
export function useGameLink(): Resource<GameLinkInfo> {
  const api = useProject()
  return resource(() => api.call('game-link/state'))
}
