import type { Page } from '../../../bindings/ed-project/metadata_ui'

const none = () => ({
  listFilter: '',
  filter: '',
  /** Looking at the entries without changing something by a slip. */
  readOnly: false,
})

/** Of each page. It stays when another project is shown or the project is read again, as in the C# program. */
export const kept: Record<Page, ReturnType<typeof none>> = $state({ Aliases: none(), Enums: none() })

/** For the tests. */
export function forget() {
  Object.assign(kept.Aliases, none())
  Object.assign(kept.Enums, none())
}
