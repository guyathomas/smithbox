# core-soapstone

The Soapstone V1 service listens on `127.0.0.1:22720` over HTTP/2. Enable it
under **Preferences → System → Soapstone server**. The pane shows whether
the server is running and lets you retry after another program releases
the port. Turning it off closes the socket and cancels active requests.

Enable Soapstone only on a trusted computer. Any local process can read
the selected project's data, change editor selections and edit parameters
without a password. Browser requests carrying an Origin header are refused.
MCP and Soapstone have independent settings. The desktop and headless
hosts require an explicit opt-in even if an imported C# Startup.json has
`System_Enable_Soapstone_Server` set to true. The temporary MCP capture
host runs without Soapstone.

## Operations

| Methods | Behavior |
| --- | --- |
| GetServerInfo | Report version, project, loaded maps, params and primary text language |
| SearchObjects, GetObject, BatchGetObjects | Resolve param, map and FMG keys, including map namespaces and duplicate occurrences. Return requested typed properties in order |
| OpenResource, OpenObject, OpenSearch | Open a map, select a row, text or entity, or pass a property search to the Map Editor |
| ListParams, DescribeParam, ListParamRows | Report table names, column definitions and row summaries |
| GetParamRow, GetParamRows | Read an absolute row position or every row with the given ID, in project or vanilla data |
| SetParamCell, ExecuteMassEdit | Validate the request and record the edit in Param Editor history. Undo reverses it in one step |
| ReloadParams | Report requested tables as failed when a bank exists. This service has no game process access |

A request stays with the selected project. Calls waiting for the project
lock check selection and cancellation again before touching it. Mass edits
also check between commands and before committing the history step.
Writes remain unsaved until the editor saves them.

Property searches combine groups with AND and alternatives within a group
with OR. Scalar equality preserves protobuf types. Regex searches use
`fancy-regex` with a backtracking budget. The service also supports FMG
reads where the original implementation left its text handlers inactive.
The FMG language and binder keys come from all eleven game tables in
SoapstoneLib, including Nightreign.

## Verification

Run from `tauri/`.

```sh
cargo test --locked -p sb-servers --lib --test soapstone
cd ui
pnpm exec vitest run src/editors/project/preferences_ui/preferences.test.ts
pnpm build:e2e
pnpm exec playwright test core-soapstone.spec.ts
```

The integration suite talks to the running listener on isolated loopback
ports. The parameter wire fixture uses the original C# requests and
responses on the same Sekiro project as the MCP tests. To refresh it, run
the `CoreSoapstone` generator from `parity-app/Generators/CoreMcpHost.cs`
with `-p:Only=CoreMcpHost`. The other tests exercise editor state, undo,
typed object properties, language files and selection, browser isolation
and listener lifetime.

## Regenerating the wire types

The desktop build uses checked-in prost messages and a tonic server.
No protoc installation is required to build the app. To update them
after an upstream change, run the following from `tauri/` on Linux x86-64.
The build-only generator and its dependencies live in a temporary folder.

```sh
root="$PWD"
tmp=$(mktemp -d)
cargo init --quiet --bin --edition 2021 --name soapgen --vcs none "$tmp"
cat >> "$tmp/Cargo.toml" <<'TOML'
tonic-prost-build = "=0.14.11"
prost-build = "=0.14.6"
protoc-bin-vendored-linux-x86_64 = "=3.3.0"
TOML
cat > "$tmp/src/main.rs" <<'RS'
use std::{env, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env::args_os().nth(1).unwrap());
    env::set_var("PROTOC", protoc_bin_vendored_linux_x86_64::protoc_bin_path());
    tonic_prost_build::configure().build_server(true).build_client(false)
        .out_dir(env::args_os().nth(2).unwrap())
        .compile_protos(&[root.join("soapstone.proto")], &[root])?;
    Ok(())
}
RS
cargo run --manifest-path "$tmp/Cargo.toml" -- "$root/../src/Andre/SoapstoneLib/Proto" "$tmp"
out=crates/sb-servers/src/soapstone/proto
cp "$tmp/soapstone_lib.proto.rs" "$out/messages.rs"
cp "$tmp/soapstone_lib.proto.internal.rs" "$out/internal.rs"
node crates/sb-servers/tools/soapstone-data.mjs
```
