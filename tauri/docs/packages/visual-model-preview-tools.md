# Character preview and visibility masks

The model viewport displays the live FLVER alongside the armour and weapons selected in Character Preview. Changing a slot rebuilds the displayed parts and their animation bindings while preserving the skeleton in the edited document. The loadout belongs to the view. A command for a model the view has left is rejected.

The equipment picker accepts a CharaInitParam loadout and six independent overrides. Weapons follow their attachment points and body parts use the character's animation. Map enemies and players use their own initialisation row, with the character defaults when one is unavailable. The renderers track revisions of the initialisation, weapon, absorption and protector parameters so existing previews pick up edits.

The mask picker follows the original NPC row filter, declaration order of the model display mask fields and the material name tags. Applying or clearing a mask changes mesh visibility in the model tree. Manual visibility adjustments survive ordinary viewport refreshes. Changing the NPC table reapplies the selected mask.

## Asset Browser

Under Preview, open Asset Browser. Use the list or thumbnails and double-click a model or press Enter.
The browser opens the asset in its own view and respects the file list's setting for loading the
first model. A character, alias or partial match cannot take its place. Search operators such as
`+` in the asset name are literal when opening it.

In Contents, click the eye beside an object. Holding the configured Apply to All key sets every
object of its kind to the same visibility. Shift-click remains available.

## Verification

The original panels are `ModelCharacterPreview.cs` and `ModelMaskToggler.cs`. The shared composition tests compare the appearance, weapon anchors and slot choices with C# fixtures. Tests in `ed-preview/src/wardrobe` cover the material tags and identifier filters. The model and map scene suites exercise the Vulkan viewport, including composite parts on an empty model, visibility resets, invalid assignments, animation and selection.

The model's Authoring tools open the same variant panel as the Map Editor for the selected binder. The root menu can open Make Variant for an eligible asset or object directly. The chosen source belongs to its view, and the panel discards that request if the view changes model. The panel resolves the lineage, tint, texture colour shift and model collision guidance through the shared map tools.
