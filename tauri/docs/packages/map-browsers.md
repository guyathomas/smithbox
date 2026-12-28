# Browsing maps and checking edits

**Model Browser** places a model in the current map when the selection is clear. Choose the type, then double-click or press Enter. The camera frames the new part after the viewport draws it. The selection stays clear for the next placement.

With parts selected, the browser shows compatible models. Double-click or use the arrow keys to switch them. Optional name changes also update references. One undo restores names, model choices, links and numbers together. The allocator reserves names across open maps and numbers for the entire selection. It uses the new model's Instance IDs in Elden Ring and the map's Type Indices in Armored Core VI. This avoids a duplicate that can occur when the reference editor checks the previous model for each part in isolation.

The browser shares the preview grid with the other editors. Use **Model options** to show low-detail models, aliases and tags, or to change the texture and renaming options. Switch a map piece to one from another folder to open the transfer preview on supported games. The preview checks the destination, optional textures and selected parts before writing. With the transfer prompt off, the tool only changes the model reference. Right-click a supported asset or choose **Create variant** to open the variant tools.

**Entity ID Assignments** lists the active map's range. Hide free IDs, search for a number, or copy a name, an ID or both. Selecting an assigned ID focuses its object.

**Connections** in Elden Ring shows outgoing links, area limits, state conditions and return paths. Scan the map files to include incoming links from closed maps. Open maps take precedence, including unsaved edits in another view. A failed file stays in the report. Cancelling a scan leaves the previous results available.

**Vanilla Comparison** compares the active map with its original file. Select modified or added objects, or restore a missing object and undo the restoration. An edit, unload or change of map invalidates the old comparison.

The map list supplies filtering and pins. **World Reloader** uses the existing game connection when available. This package does not open a process or change game memory on its own.

## Checks

- The C# generator covers 52 ID cases, including ranges that cross the signed integer boundary. Rust checks stale snapshots, unreadable files, a loaded map replacing the disk result, selection ownership, multi-part numbering and a referenced part through undo and redo.
- UI tests cover free slots, clipboard formats, gate conditions and return counts. Chromium exercises placement, ID lookup, both directions of a connection, vanilla comparison, restore, undo and the connection property grid.
- Test a real cross-map asset transfer and world reload on a supported installation. See G124 in the [manual checks](../PROGRESS/to-verify.md).
