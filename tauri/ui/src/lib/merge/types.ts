/** The editors with commands `<editor>/merge/…`. */
export type FileMergeEditor = 'gparam' | 'material' | 'emevd' | 'esd' | 'tae' | 'fx'
export type MergeEditor = 'text' | FileMergeEditor
export type SourceKind = 'Project' | 'Folder' | 'File' | 'Transfer'

/** `MergeFilter` of `sb_core::merge`, for the list `<editor>/merge`. */
export type MergeFilter = 'All' | 'Added' | 'Changed' | 'Conflicts' | 'Unresolved' | 'Removed'
