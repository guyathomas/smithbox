import type { ListedProject } from '../../../bindings/sb-core/app_host'

export interface Tagged {
  /** Empty for those without a tag, which come last. */
  tag: string
  projects: ListedProject[]
}

export interface GameGroup {
  /** As the C# program keeps it when it is collapsed: `game_ER`. */
  key: string
  folder: string
  count: number
  tags: Tagged[]
}

/** `StringComparer.OrdinalIgnoreCase` */
function compare(a: string, b: string): number {
  const [left, right] = [a.toUpperCase(), b.toUpperCase()]
  return left < right ? -1 : left > right ? 1 : 0
}

/** One group for each game with projects, in the order of `games`. In it those with a tag come first, by their tags. */
export function groupProjects(projects: readonly ListedProject[], games: readonly string[]): GameGroup[] {
  // The games may not be known yet. The C# program doesn't show a project without a game at all
  const others = projects.map((project) => project.gameFolder).filter((folder) => folder !== 'NONE')
  return [...new Set([...games, ...others, 'NONE'])].flatMap((folder) => {
    const found = projects.filter((project) => project.gameFolder === folder)
    if (!found.length) return []
    found.sort((a, b) => compare(a.configuration.name, b.configuration.name))
    const tags = [...new Set(found.map((project) => project.configuration.folderTag))]
    tags.sort((a, b) => (a && b ? compare(a, b) : a ? -1 : b ? 1 : 0))
    return {
      key: `game_${folder === 'NONE' ? 'Undefined' : folder}`,
      folder,
      count: found.length,
      tags: tags.map((tag) => ({
        tag,
        projects: found.filter((project) => project.configuration.folderTag === tag),
      })),
    }
  })
}
