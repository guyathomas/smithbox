/** The editors with commands `<editor>/merge/…`. */
export type MergeEditor = 'text'

/** `MergeFilter` of `sb_core::merge`, for the list `<editor>/merge`. */
export type MergeFilter = 'All' | 'Added' | 'Changed' | 'Conflicts' | 'Unresolved' | 'Removed'
