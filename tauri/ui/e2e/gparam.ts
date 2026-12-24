import { join } from 'node:path'
import { editorProject } from './editor-project'

/** A project with GPARAM files. They are made by crates/ed-gparam/tests/ui.rs. */
export function gparamProject(name: string) {
  const project = editorProject({
    name,
    editor: 'gparam',
    files: '../../crates/ed-gparam/tests/fixtures/ui_project',
    game: 7,
    enables: { EnableGparamEditor: true },
  })
  return { ...project, path: (file: string) => project.path(join('param/drawparam', file)) }
}
