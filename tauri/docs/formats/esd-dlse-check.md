# Check: esd-dlse

What the agent that checked it reported.

## Found and fixed

- No behaviour of the code was wrong.
- `DlseSource::commands` didn't say that an edit that moves a command has to move its place too. Without that, files get longer
  than those of C#, with the same content. Now it does.
- The committed tests missed changes to the code that matter: 25 of 78 deliberate changes left them passing. Cases were added
  for subcondition lists with commands in them, the wrap-around of the header value, commands with another ID but the same arguments,
  the order of problems, IDs beyond 32 bits, ID overflow in binders, the compression of an added ESD and the limits of name numbers.
- One generated case (a machine moved to the end) did nothing, because a C# `Dictionary` puts a key that was removed and added
  again into the freed slot.

## Found and left

- Ignoring case: 29 letters fall into another group than with C#'s `OrdinalIgnoreCase` (`ß` and `ẞ`, the Kelvin sign and `K`, final
  sigma). It shows only for names with those letters. The function is `to_lower_invariant` in `sb-io`, which all crates use.
- `Path.GetFileName` on Windows also cuts off a drive without a separator (`C:t1.esd`). No such entry names are expected.
- A small hostile file can share one long command many times: 98 KB expanded to 400 MB of arguments. C# makes the same copies.
- Changes to the code that no test catches change nothing in the output, as far as the checker could tell.

## Checked and right

- Both C# files and their callers were read beside the Rust: order of results and errors, sharing, casts and wrap-around agree.
- In the last large run there were no differences in 136,184 checks of conversions, 80,000 of edited files, 120,000 of binders and
  560,000 of names. They included circles of conditions, machines that share conditions, and commands moved between machines.
- Which characters a name may have: no difference over all UTF-16 units but surrogates.

## Not verified

- C# on Windows. The reference data was made on Linux.
- Real game files.
- `blank` and `copy` only with the committed cases.
