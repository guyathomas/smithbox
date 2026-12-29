# Model snapshots and material comparison

`ed_model::snapshots` loads a list of models from the project's files and renders them offscreen, without moving the Model Editor camera. The snapshot tool uses the configured snapshot directory. In a snapshot set, `RenderMode` accepts the C# names `"Editor"` and `"Game"` or their numeric values `0` and `1`. Omitting it selects `"Game"`.

Both the desktop and headless entry points accept `--render-snapshots` and `--material-oracle`. Give a game, a comma-separated list of games or `all`, and set `--snapshot-root` to the output directory. Use `--game-data` to specify the path to `game_data.txt`. Each line pairs a game ID with its data directory, for example `ER: /games/ELDEN RING/Game`. By default the program looks for this file in the parent of the output directory. A material comparison can take an explicit `--oracle-set`.

A snapshot run rotates `Current` to `Previous` for its game and retains older runs under `.archive`. The material comparison renders in UV space. It stages all channels of one material with the matching `smithbox.json` before replacing its previous result. The tool reports failures per entry.

Only one capture can use a game's output folder at a time across desktop and command-line runs. Different games can run independently. A command-line run also reserves `automation.log` and archives the previous log. The empty `.smithbox-*.lock` files stay in the output directory. Their locks expire when the run exits. A capture refuses to write through a substituted folder or to overwrite a file that appears in the new run.

## Checks

- `cargo test --locked -p ed-model --test snapshots` checks the tool gate, game selection, bindings, image files, run rotation and an offscreen material capture.
- `cargo test --locked -p ed-model --lib snapshots::` checks set parsing, command line options and the image transforms.
- In `ui`, run `pnpm exec vitest run src/editors/model/snapshots` to check the controls. The headless `visual-model-snapshots.spec.ts` enables the tool, captures a generated character through the bundled Sekiro set and checks the PNG and the report.
- Set `SMITHBOX_REQUIRE_GPU=1` when testing on a machine with a graphics adapter to require the image assertions.
