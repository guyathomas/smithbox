# map-ds2-generators: generators, events and object instances of Dark Souls II

Crate `ed-map`, modules `generators` and `actions/rows`. Dark Souls II keeps its enemies, events and object instances in six params of each map, not in the
MSB. The rows of these are objects of the map, and every step of the Map Editor works on them. It has no window. C#: `LoadDS2Generators` and
`SaveDS2Generators` of `MapUniverse`, `MergedParamRow`, and the parts of `CreateAction` and the undo actions for rows.

## Where

- `generators/bank`: `GeneratorBank`, a bank of the map that goes with the MSB. It loads the objects and writes the params.
- `generators/loading`: makes the objects. A row of `generatorparam` and the one of `generatorlocation` with the same ID are one object.
- `generators::generator_model` resolves the character of a generator (`c5010`). `generators/create` builds new rows.
- `actions/rows`: rows as values that steps set, insert and remove, and free IDs. `Loose::Rows` is a copy that belongs to no param.
- `ed_param::bank::map_param_files`: the unsaved params of a map as files, to be written with others.

## For other packages

- An object has `EntityData::Rows { row, location }`. The rows are in `ParamBanks`, so the Param Editor and the Map Editor change the same ones, and a
  step of the Map Editor has the param documents in `Changes.docs`.
- The params have to be loaded first (`ParamEditor.load`). Without them, or when a map lacks one of the six, the map has no rows and the log says why.
- `map/object/classes` has the kinds of Dark Souls II in `rows`. `map/object/create` takes them as `kind`, without a class.
- `scene/snapshot` requests the character model and textures through the same path as other enemies. Missing links and duplicate generators
  keep their markers. Edits and undo in the Param Editor refresh the affected map's generator models and generator and event positions.
  The enemy definitions come from the bank's separate copy of `EnemyParam`, loaded when the bank opens.

## Different on purpose

- A copy gets a free ID, also when it is pasted or replicated. In C# it keeps the ID, and the map can't be saved until the user changes it.
- A row that is moved to another map keeps its ID, and is refused if that is taken.
- A save writes the params that have changed, unless `MapEditor_Allow_Unmodified_Save` is on. C# always writes all six.
- `generatorparam` keeps the order of its rows. C# writes them in the order of `generatorlocation`.
- A param of which every row was deleted isn't written, and the save says so: it couldn't be read again.
- IDs that are there twice are found before anything is written. C# has written the MSB by then.
- Replicating and scrambling turn a generator as they turn other objects. In C# it is turned round, since it has its angles in another order.
- The model of a generator follows its enemy. In C# it is looked up when the map loads.

## Not done

- A row that the Param Editor adds is an object after the map is loaded again. One that it removes is no longer written.
- Objects of these kinds can't be put in another order.

## Compared with C#

Generator: `parity-app/Generators/MapGenerators.cs`, with made-up params: the objects, their names, places in the tree and models, the log lines, moves,
copies and deletions, and all six files after each save, byte for byte. Moving to other maps, pasting, patterns, new objects and undo are tested
without C#.

## To check with real files

- Open a map of Dark Souls II: the enemies stand where they do in the C# editor, with the same names.
- Move one, copy one, delete one and save: the game loads the map, and shows the three changes.
- Change nothing and save: no param is written.
