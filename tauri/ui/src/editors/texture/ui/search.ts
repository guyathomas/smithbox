/** What a list searches for. The arguments of the list have it. */
export interface Search {
  text: string
  exact: boolean
}
export const everything: Search = { text: '', exact: false }
