using System.Collections;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using Smithbox.Parity.VisualFxModel;
using SoulsFormats;
using StudioCore.Editors.FxEditor.Model;
using static SoulsFormats.FXR1;
using Function = SoulsFormats.FxrPropertyFunction;
using Hash = Smithbox.Parity.VisualFxModel.Hash;

namespace Smithbox.Parity.VisualFxModelFxr1;

/// <summary>
/// The model that the effect windows work on, for FXR1: what it shows of an effect, and what an edit through it writes.
///
/// The effects are made here and stored as files. Most of what the model has of them is stored as hashes, and the Rust
/// tests make the same random edits. Build it with -p:Only=VisualFxModel*, since it uses the helpers of
/// <see cref="VisualFxModel.VisualFxModel"/>.
/// </summary>
public sealed class VisualFxModelFxr1 : IFixtureGenerator
{
    private const int RandomFiles = 36;

    /// <summary>From here on they have what C# doesn't handle well in some way, so not everything is done with them.</summary>
    private const int FirstOdd = 30;

    public string Crate => "sb-fxmodel";

    private static readonly FfxGame[] Games = [FfxGame.DS1, FfxGame.DS1R, FfxGame.BB];

    private Fixtures _fixtures;
    private FfxSchema _schema;
    private SortedDictionary<string, byte[]> _files;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _schema = FfxSchema.Load(ModelFixtures.SchemaPath(fixtures, "ffx_schema.json"));
        _files = new(StringComparer.Ordinal);
        foreach (var path in Directory.GetFiles(Path.Join(fixtures.Directory, "../../../sb-fx/tests/fixtures/fxr1"), "*.bin"))
            _files.Add($"fxr1-{Path.GetFileNameWithoutExtension(path)}", File.ReadAllBytes(path));
        for (var seed = 0; seed < RandomFiles; seed++)
            _files.Add($"random-{seed}", Stored($"random_{seed}", Fxr1Make.File(new Rng(20000 + (ulong)seed), GameOf(seed), _schema, seed >= FirstOdd)));

        Files();
        Readable();
        Names();
        foreach (var game in Games)
            Edits($"typed_{game}", TypedActions(game), game);
        foreach (var game in Games[..2])
            Edits($"records_{game}", Records(game), game);
        FileEdits();
        Structure();
        Templates();
        Faults();
    }

    /// <summary>
    /// Reads a file and takes the empty nodes out of its lists, which C# crashes at. Reading also makes them, of a list that
    /// has itself in it.
    /// </summary>
    private FXR1 Read(string name)
    {
        var file = FXR1.Read(_files[name]);
        foreach (var container in Containers(file))
            container.FXNodes.RemoveAll(n => n == null);
        return file;
    }

    private static IEnumerable<FXContainer> Containers(FXR1 file) => Fxr1Structure.Containers(file);

    private static FfxGame GameOf(int seed) => Games[seed % 3];

    private static FfxGame GameOf(FXR1 file) => file.Version == 2 ? FfxGame.BB : file.Wide ? FfxGame.DS1R : FfxGame.DS1;

    private void Text(string name, IEnumerable<string> lines) =>
        _fixtures.Bytes($"fx_model_fxr1/{name}.txt", Encoding.UTF8.GetBytes(string.Join("\n", lines) + "\n"));

    private byte[] Stored(string name, FXR1 file)
    {
        // One that was made can be laid out in another way than one that was read
        var bytes = FXR1.Read(file.Write()).Write();
        _fixtures.Bytes($"fx_model_fxr1/{name}.bin", bytes);
        if (!FXR1.Read(bytes).Write().AsSpan().SequenceEqual(bytes))
            throw new Exception($"{name} changes when it is read and written");
        return bytes;
    }

    private Fxr1EffectAdapter Open(FXR1 file, FfxGame game) => Fxr1Model.Adapt(file, _schema, game);

    private Fxr1EffectAdapter Open(FXR1 file) => Open(file, GameOf(file));

    private static string Bytes(FXR1 file) => Hash.Of(file.Write());

    private FXR1 Random(int seed) => Read($"random-{seed}");

    #region Reading

    /// <summary>What the model tells of each file, read as one of every game, with what it uses.</summary>
    private void Files()
    {
        var lines = new List<string>();
        foreach (var name in _files.Keys)
            foreach (var game in Games)
            {
                var file = Read(name);
                var effect = Open(file, game);
                var label = $"fxr1-{name}-{game}";
                string[] uses =
                [
                    string.Join(' ', FxModelUsage.Actions(effect).Select(a => a.TypeId)),
                    string.Join(' ', FxModelUsage.Targets(effect)),
                    string.Join(' ', FxModelUsage.Resources(effect).Order(StringComparer.Ordinal))
                ];
                // C# misses the calls that are wrapped, and names a node that is twice in a list after the last place
                var (hasWrappedCall, hasTwin) = (HasWrappedCall(file), HasTwin(file));
                lines.Add(string.Join(' ', name, game, Hash.Of(label, Fxr1Text.Effect(effect)),
                    hasWrappedCall || hasTwin ? "-" : Hash.Of(label + "-flat", Fxr1Text.Flat(effect)),
                    hasWrappedCall ? "-" : Hash.Of(label + "-uses", uses)));
            }
        Text("files", lines);

        lines.Clear();
        foreach (var name in _files.Keys)
        {
            var file = Read(name);
            var result = new List<string> { name, $"{FfxEffectFile.GetId(file) ?? -1}", FfxEffectFile.Signature(file).Replace(' ', '_') };
            var target = FfxEffectFile.CalledIds(file).FirstOrDefault();
            result.AddRange([target.ToString(), FfxEffectFile.RetargetCalls(file, target, 4321).ToString(), Bytes(file)]);
            FfxEffectFile.SetId(file, -77);
            result.Add(Bytes(file));
            lines.Add(string.Join(' ', result));
        }
        Text("references", lines);
        Text("stems", new[] { 0, 5, -5, 1234567, 123456789, int.MinValue, int.MaxValue }
            .Select(id => $"{id} {FfxEffectFile.Stem(id, 7)} {FfxEffectFile.Stem(id, 9)}"));
    }

    private static bool HasWrappedCall(FXR1 file) => Containers(file).SelectMany(c => c.FXNodes)
        .Any(n => Fxr1Text.Unwrapped(n) is FXNode.ActionCallNode or FXNode.EffectCallNode && Fxr1Text.Unwrapped(n) != n);

    private static bool HasTwin(FXR1 file) => Containers(file).Any(c => c.FXNodes.Distinct().Count() != c.FXNodes.Count);

    /// <summary>A few in full, for people to read.</summary>
    private void Readable()
    {
        foreach (var name in new[] { "random-3", "random-4", "random-5" })
        {
            Text($"{name.Replace('-', '_')}.model", Fxr1Text.Effect(Open(Read(name))));
            Text($"{name.Replace('-', '_')}.compare", Fxr1Text.Flat(Open(Read(name))));
        }
        // Every type of node
        Text("nodes_BB", Fxr1Text.Action(Open(Read("fxr1-bb_nodes")).States[0].Actions[0]));
    }

    /// <summary>The names of the values of every kind of record, each with the number that its field was given.</summary>
    private void Names()
    {
        foreach (var game in Games[..2])
        {
            var file = Fxr1Make.Records(game, type =>
            {
                var number = 0;
                return Fxr1Make.Fill(type, _ => new FXField.ConstFloat { Value = ++number }, () => ++number);
            });
            var bytes = Stored($"names_{game}", file);
            var records = Open(FXR1.Read(bytes)).States[0].Actions.Select(a => a.Calls.Single());
            Text($"names_{game}", records.Select(r => $"{((IFxPacked)r).Kind} {r.TypeId} {r.Name ?? "-"} {r.Slot ?? "-"}: " +
                string.Join(", ", Fxr1Text.Values(r).Select(v => $"{v.Name}={v.Get()[0]}"))));
        }
    }

    #endregion

    #region Edits of values

    /// <summary>An effect with every action of the schema, with every number of values that it can have.</summary>
    private FXR1 TypedActions(FfxGame game)
    {
        var rng = new Rng((ulong)game);
        var make = new Fxr1Make(rng, game, _schema, false);
        // A few of each type, since all of their own would be a large file
        var pools = new Dictionary<int, List<FXNode>>();
        var actions = new List<FXAction>();
        foreach (var id in _schema.Actions.Keys.Order())
            foreach (var count in _schema.Layout(id, game)?.ParamCounts ?? [])
            {
                var slots = _schema.Layout(id, game, count).Params;
                var nodes = new List<FXNode>();
                foreach (var types in slots.Take(count).Select(s => s.Types))
                {
                    var type = types[rng.Below(types.Length)];
                    if (!pools.TryGetValue(type, out var pool))
                        pools[type] = pool = [];
                    var node = rng.Below(20) == 0 ? null : pool.Find(n => !nodes.Contains(n));
                    if (node == null)
                        pool.Insert(0, node = make.Node(type, 3));
                    nodes.Add(node);
                }
                actions.Add(new FXAction { ActionType = id, Container = new FXContainer { FXNodes = nodes } });
            }
        return Fxr1Make.Alone(game, new FXState { Actions = actions, Transitions = [] });
    }

    /// <summary>An effect with every type of record, whose fields are of every type.</summary>
    private static FXR1 Records(FfxGame game)
    {
        var rng = new Rng(100 + (ulong)game);
        var number = 0;
        return Fxr1Make.Records(game, type =>
        {
            var record = Fxr1Make.Fill(type, _ => Fxr1Make.Field(rng, number++ % 16), () => Fxr1Make.Int(rng));
            if (record is FXActionData data)
                data.Resources = [new ResourceEntry { Unk = Fxr1Make.Int(rng), Data = Fxr1Make.Field(rng, number++ % 16) }];
            return record;
        });
    }

    /// <summary>The model and the file at each step, for each action of a file by itself.</summary>
    private void Edits(string name, FXR1 made, FfxGame game)
    {
        var first = Stored(name, made);
        var file = FXR1.Read(first);
        var count = Fxr1Text.Actions(Open(file, game)).Count;
        var lines = new List<string>();
        for (var number = 0; number < count; number++)
        {
            var rng = new Rng((ulong)number * 8 + (ulong)game);
            var action = Fxr1Text.Actions(Open(file, game))[number];
            if (name.StartsWith("typed") && action is Fxr1ActionAdapter { Source: FXAction } && !action.IsTyped)
                throw new Exception($"{name} {action.TypeId} doesn't fit");
            var label = $"fxr1-{name}-{number}";
            var values = Fxr1Text.Values(action).Count;
            var result = new List<string> { number.ToString(), Hash.Of(label, Fxr1Text.Action(action)) };
            foreach (var (step, indices) in new (string, List<int>)[]
            {
                ("each", Enumerable.Range(0, values).ToList()),
                ("some", Enumerable.Range(0, values == 0 ? 0 : 8).Select(_ => rng.Below(values)).ToList())
            })
            {
                var done = string.Concat(indices.Select(i => Fxr1Edit.Value(rng, Fxr1Text.Values(action)[i])));
                result.Add(Hash.Of($"{label}-{step}", [done, .. Fxr1Text.Action(action)]));
                result.Add(Bytes(file));
                file = FXR1.Read(first);
                action = Fxr1Text.Actions(Open(file, game))[number];
            }
            lines.Add(string.Join(' ', result));
        }
        Text(name, lines);
    }

    /// <summary>Changes of random values and exits, and what the comparison finds then.</summary>
    private void FileEdits()
    {
        var lines = new List<string>();
        for (var seed = 0; seed < RandomFiles; seed++)
        {
            var rng = new Rng((ulong)seed);
            var file = Random(seed);
            var effect = Open(file);
            var actions = Fxr1Text.Actions(effect);
            var exits = Fxr1Text.Nodes(effect).OfType<IFxStatesNode>().SelectMany(n => n.States).SelectMany(s => s.Transitions).Distinct().ToList();
            var done = new StringBuilder();
            for (var i = 0; i < 24; i++)
            {
                var values = Fxr1Text.Values(actions[rng.Below(actions.Count)]);
                if (values.Count > 0)
                    done.Append(Fxr1Edit.Value(rng, values[rng.Below(values.Count)]));
                if (exits.Count > 0)
                    done.Append(Fxr1Edit.Exit(rng, (IFxEditableTransition)exits[rng.Below(exits.Count)]));
            }
            var label = $"fxr1-edits-{seed}";
            var diff = Fxr1Text.Diff(Open(Random(seed)), effect);
            lines.Add(string.Join(' ', seed, Hash.Of(label, [done.ToString(), .. Fxr1Text.Effect(effect)]), Bytes(file),
                HasWrappedCall(file) || HasTwin(file) ? "-" : Hash.Of(label + "-diff", diff)));
            if (seed == 4)
                Text("random_4.diff", diff);
        }
        Text("edits", lines);
        Text("diffs", Enumerable.Range(0, FirstOdd - 1).Select(seed =>
            $"{seed} {Hash.Of($"fxr1-diff-{seed}", Fxr1Text.Diff(Open(Random(seed)), Open(Random(seed + 1))))}"));
    }

    #endregion

    #region Changes of structure

    private void Structure()
    {
        var lines = new List<string>();
        for (var number = 0; number < 2 * FirstOdd; number++)
        {
            var file = Random(number % FirstOdd);
            var rng = new Rng(500 + (ulong)number);
            var templates = new Fxr1Structure.Templates(() => [Random(number % FirstOdd)]);
            var result = Enumerable.Range(0, 24).Select(_ => Change(file, templates, rng)).ToList();
            if (result.Contains(null))
                continue;
            result.Add(Hash.Of($"fxr1-structure-{number}", Fxr1Text.Effect(Open(file))));
            lines.Add($"{number} {string.Join(' ', result)}");
        }
        Text("structure", lines);
    }

    /// <summary>
    /// If C# finds the objects of a file in what it reads of it. If not then its copies are of other objects, or it fails.
    /// It's so when two containers have the same action data, which some files with a container that is there twice get when
    /// they are written.
    /// </summary>
    private static bool CanCopy(FXR1 file)
    {
        static List<string> Shape(FXR1 of)
        {
            var objects = Fxr1Structure.Walk(of.RootFXNode);
            var places = new Dictionary<object, int>(ReferenceEqualityComparer.Instance);
            foreach (var (o, i) in objects.Select((o, i) => (o, i)))
                places[o] = i;
            string Place(object value) => value != null && places.TryGetValue(value, out var place) ? place.ToString() : "";
            return objects.Select(o => $"{o.GetType()} " + string.Join(' ', o.GetType().GetFields().Select(f => f.GetValue(o))
                .SelectMany(v => v is IList list ? list.Cast<object>().Select(Place) : [Place(v)]))).ToList();
        }
        var bytes = file.Write();
        return Shape(file).SequenceEqual(Shape(FXR1.Read(bytes)));
    }

    /// <summary>One change, and the file after it. "-" if there is nothing to change so, and null if C# can't do it.</summary>
    private string Change(FXR1 file, Fxr1Structure.Templates templates, Rng rng)
    {
        var kind = rng.Below(15);
        var roots = Fxr1Structure.Roots(file).Distinct().ToList();
        var root = roots[rng.Below(roots.Count)];
        var (a, b, c) = (rng.Below(1000), rng.Below(1000), rng.Below(1000));
        // It doesn't get larger and larger
        if (file.Write().Length > 40000 && kind is 1 or 4 or 6 or 7 or 8 or 11 or 12)
            return "-";
        if (!CanCopy(file))
            return null;
        if (root.States.Count == 0)
        {
            Fxr1Structure.AddState(root);
            return Bytes(file);
        }

        var index = a % root.States.Count;
        var state = root.States[index];
        var lists = Fxr1Text.Actions(Open(file)).OfType<Fxr1ActionAdapter>().Select(x => x.Container).Where(Fxr1Structure.IsCallList).ToList();
        var list = lists.Count > 0 ? lists[a % lists.Count].FXNodes : [];
        var isDone = kind switch
        {
            0 => Fxr1Structure.AddState(root) >= 0,
            1 => Fxr1Structure.DuplicateState(file, root, index) >= 0,
            2 => Fxr1Structure.DeleteState(root, index),
            3 => Fxr1Structure.SwapStates(root, index, b % root.States.Count),
            4 => Duplicate(file, state.Transitions, b),
            5 => Remove(state.Transitions, b, 0),
            6 => templates.NewExit() is { } exit && Insert(state.Transitions, b, exit),
            7 => templates.Uses.Count > 0 && Insert(state.Actions, c, templates.New(templates.Uses.Keys.ElementAt(b % templates.Uses.Count))),
            8 => Duplicate(file, state.Actions, b),
            9 => Remove(state.Actions, b, 0),
            10 => Move(state.Actions, b, c),
            11 or 12 => Duplicate(file, list, b),
            13 => Remove(list, b, 1),
            _ => Move(list, b, c),
        };
        return isDone ? Bytes(file) : "-";
    }

    private static bool Insert<T>(List<T> list, int index, T item)
    {
        list.Insert(index % (list.Count + 1), item);
        return true;
    }

    private static bool Duplicate<T>(FXR1 file, List<T> list, int index) where T : class
    {
        if (list.Count == 0)
            return false;
        index %= list.Count;
        list.Insert(index + 1, Fxr1Structure.Clone(file, list[index]));
        return true;
    }

    private static bool Remove<T>(List<T> list, int index, int least)
    {
        if (list.Count <= least)
            return false;
        list.RemoveAt(index % list.Count);
        return true;
    }

    private static bool Move<T>(List<T> list, int from, int to)
    {
        if (list.Count == 0)
            return false;
        var item = list[from %= list.Count];
        list.RemoveAt(from);
        list.Insert(to % (list.Count + 1), item);
        return true;
    }

    /// <summary>What new actions and exits start as after all the files.</summary>
    private void Templates()
    {
        foreach (var game in Games)
        {
            Stored($"base_{game}", Fxr1Make.Alone(game, new FXState { Actions = [], Transitions = [] }));
            var names = _files.Keys.Where(name => Read(name) is var f && GameOf(f) == game && !f.BigEndian && (f.Version != 2 || f.Wide) && CanCopy(f)).ToList();
            var templates = new Fxr1Structure.Templates(() => names.Select(Read));
            string Alone(FXAction action, FXTransition exit)
            {
                var file = FXR1.Read(Fxr1Make.Alone(game, new FXState { Actions = [], Transitions = [] }).Write());
                var state = Fxr1Structure.Roots(file)[0].States[0];
                if (action != null) state.Actions.Add(action);
                if (exit != null) state.Transitions.Add(exit);
                return Bytes(file);
            }
            var lines = templates.Uses.Select(use => $"{use.Key} {use.Value} {Alone(templates.New(use.Key), null)}").ToList();
            lines.Insert(0, string.Join(' ', names));
            lines.Add($"exit {templates.ExitUses} {Alone(null, templates.NewExit())}");
            Text($"templates_{game}", lines);
        }
    }

    #endregion

    /// <summary>What the report says is wrong in C#. Fails if it isn't so.</summary>
    private void Faults()
    {
        FXR1 Alone(FfxGame game, params FXNode[] nodes) => Fxr1Make.Alone(game, new FXState
        {
            Actions = [new FXAction { ActionType = 1, Container = new FXContainer { FXNodes = [.. nodes] } }],
            Transitions = []
        });
        FXContainer Of(FXR1 file) => Fxr1Structure.Roots(file)[0].States[0].Actions[0].Container;
        void Expect(bool isSo, string what)
        {
            if (!isSo)
                throw new Exception($"C# doesn't have this fault: {what}");
        }
        void ExpectError(System.Action action, string what)
        {
            var hasFailed = false;
            try { action(); } catch (Exception) { hasFailed = true; }
            Expect(hasFailed, what);
        }

        // A wrapped value isn't put back
        var wrapper = new FXNode.FloatWrapNode82 { Node = new FXNode.FloatNode { Value = 1 } };
        var action = (Fxr1ActionAdapter)Open(Alone(FfxGame.BB, wrapper)).States[0].Actions[0];
        var before = action.Snapshot();
        ((IFxWrappedValue)action.Values[0]).Inner.Set([5]);
        action.Restore(before);
        Expect(((FXNode.FloatNode)wrapper.Node).Value == 5, "snapshot of a wrapped value");

        // Large ints of a sequence are rounded when another key changes
        var sequence = new FXNode.IntSequenceNode5 { Ticks = [new IntTick { Value = 16777217 }, new IntTick { Time = 1 }] };
        var value = (IFxCurveValue)Open(Alone(FfxGame.DS1, sequence)).States[0].Actions[0].Values[0];
        var curve = value.GetCurve();
        curve.Keyframes[1].Value[0] = 6;
        value.SetCurve(curve);
        Expect(sequence.Ticks[0].Value == 16777216, "rounded ints of a sequence");

        // A call that is wrapped isn't one of the action's
        var call = new FXNode.EffectCallNode { EffectID = 3 };
        var file = Alone(FfxGame.BB, new FXNode.FloatWrapNode82 { Node = call });
        Expect(Open(file).States[0].Actions[0].Calls.Count == 0 && FxModelUsage.Targets(Open(file)).Count == 0, "wrapped call");

        // A node that is twice in a list has the name of the last place in both
        action = (Fxr1ActionAdapter)Open(Alone(FfxGame.DS1, sequence, sequence)).States[0].Actions[0];
        Expect(action.Values[0].Name == action.Values[1].Name, "name of a node that is there twice");

        // The one field that isn't in the files
        file = Alone(FfxGame.DS1);
        Of(file).ActionData = (FXActionData)Fxr1Make.Fill(typeof(FXActionData.ClusterAppearanceBillboardActionData71), _ => new FXField.Empty(), () => 1);
        var first = Bytes(file);
        var unread = Open(file).States[0].Actions[0].Calls[0].Values.Single(v => v.Name == "Unk6");
        unread.Set([9]);
        Expect(unread.Get()[0] == 9 && Bytes(file) == first, "Unk6");

        // An empty node, which reading makes of a list that has itself in it
        file = FXR1.Read(File.ReadAllBytes(Path.Join(_fixtures.Directory, "../../../sb-fx/tests/fixtures/fxr1/ds1_loop.bin")));
        ExpectError(() => Fxr1Text.Effect(Open(file)), "empty node shown");

        // A copy is taken from the wrong place if action data is read twice
        file = FXR1.Read(File.ReadAllBytes(Path.Join(_fixtures.Directory, "../../../sb-fx/tests/fixtures/fxr1/ds1_twice.bin")));
        Expect(Fxr1Structure.Walk(file.RootFXNode).Count != Fxr1Structure.Walk(FXR1.Read(file.Write()).RootFXNode).Count, "data read twice");

        // Exits between roots
        FXR1 TwoRoots(out FXNode.EffectCreateNode133 a, out FXNode.EffectCreateNode133 b)
        {
            FXNode.EffectCreateNode133 Root() => (FXNode.EffectCreateNode133)Fxr1Make.Alone(FfxGame.DS1, new FXState { Actions = [], Transitions = [] }).RootFXNode;
            (a, b) = (Root(), Root());
            a.States.Add(new FXState { Actions = [], Transitions = [] });
            b.States[0].Transitions.Add(new FXTransition { TargetState = a.States[1], EvaluatorNode = new FXNode.EmptyNode112() });
            return new FXR1 { RootFXNode = new FXNode.EffectCreateNode134 { Nodes = [a, b] } };
        }
        file = TwoRoots(out var one, out var two);
        Expect(Fxr1Text.Nodes(Open(file)).OfType<IFxStatesNode>().Last().States[0].Transitions[0].TargetState == -1, "exit to another root");
        file.Write();
        Fxr1Structure.DeleteState(one, 1);
        ExpectError(() => file.Write(), "exit to a removed state of another root");

        // What the comparison doesn't see
        void ExpectSame(FXR1 a, FXR1 b, string what) =>
            Expect(Bytes(a) != Bytes(b) && FxModelCompare.Diff(Open(a), Open(b)).Count == 0, "comparison of " + what);
        void ExpectSameNodes(FXNode a, FXNode b, string what) => ExpectSame(Alone(FfxGame.BB, a), Alone(FfxGame.BB, b), what);
        ExpectSameNodes(new FXNode.FloatWrapNode82 { Node = new FXNode.FloatNode(), Value = 1 }, new FXNode.FloatWrapNode82 { Node = new FXNode.IntNode(), Value = 2 }, "wrapped values");
        ExpectSameNodes(new FXNode.Int2Node { X = 1234567891 }, new FXNode.Int2Node { X = 1234567892 }, "pairs of ints");
        ExpectSameNodes(new FXNode.IntSequenceNode5 { Ticks = [new IntTick { Value = 16777217 }] },
            new FXNode.IntSequenceNode5 { Ticks = [new IntTick { Value = 16777216 }] }, "large ints");
        ExpectSameNodes(new FXNode.ColorNode15 { Unk = 1 }, new FXNode.ColorNode15 { Unk = 2 }, "the unknown number of a colour");
        ExpectSameNodes(new FXNode.RangedFloat3SequenceNode { NodeType = 149, Ticks = [], Min = 1 }, new FXNode.RangedFloat3SequenceNode { NodeType = 149, Ticks = [] }, "a range");
        ExpectSameNodes(new FXNode.FloatSequenceNodeNode91 { Ticks = [], Node = new FXNode.IntNode() }, new FXNode.FloatSequenceNodeNode91 { Ticks = [] }, "the node of a sequence");
        file = Alone(FfxGame.DS1);
        Of(file).UnkFlag1 = 1;
        ExpectSame(Alone(FfxGame.DS1), file, "the flags of a container");
        file = TwoRoots(out _, out two);
        two.States[0].Transitions[0].TargetState = null;
        ExpectSame(TwoRoots(out _, out _), file, "an exit to another root");
    }
}

/// <summary>Random effects.</summary>
internal sealed class Fxr1Make(Rng rng, FfxGame game, FfxSchema schema, bool isOdd)
{
    private static readonly (int Id, Type Type)[] NodeTypes = Subclasses(typeof(FXNode))
        .Where(t => t != typeof(FXNode.EffectCreateNode133) && t != typeof(FXNode.EffectCreateNode134))
        .SelectMany(Ids).OrderBy(t => t.Id).ToArray();

    private static readonly int[] ConditionTypes = NodeTypes.Select(t => t.Id).Where(id => id is >= 111 and <= 140).ToArray();

    private static readonly Type[] FieldTypes = Subclasses(typeof(FXField));

    private readonly List<FXNode> _nodes = [];
    private readonly List<FXNode> _conditions = [];
    private readonly List<FXContainer> _containers = [];
    private readonly bool _isV2 = game == FfxGame.BB;

    private static IEnumerable<(int Id, Type Type)> Ids(Type type) =>
        type == typeof(FXNode.ContainerNode) ? Enumerable.Range(141, 8).Select(id => (id, type))
        : type == typeof(FXNode.RangedFloat3SequenceNode) ? [(149, type), (150, type)]
        : type == typeof(FXNode.RangedColor3SequenceNode) ? [(151, type), (152, type)]
        : [(FXR1.NodeTypeId((FXNode)Activator.CreateInstance(type)), type)];

    /// <summary>Those that end with Ref are only for XML.</summary>
    private static Type[] Subclasses(Type type) => type.Assembly.GetTypes()
        .Where(t => t.IsSubclassOf(type) && !t.IsAbstract && !t.Name.EndsWith("Ref")).OrderBy(t => t.MetadataToken).ToArray();

    private static IEnumerable<FieldInfo> Fields(Type type) =>
        type.GetFields(BindingFlags.Public | BindingFlags.Instance).OrderBy(f => f.MetadataToken);

    /// <summary>Small ones are common, since those are the numbers of the schema's actions.</summary>
    public static int Int(Rng rng) => rng.Below(8) switch
    {
        0 => 0,
        1 => int.MaxValue,
        2 => int.MinValue,
        3 => -1,
        4 => rng.Below(100000),
        _ => rng.Below(100)
    };

    private static List<T> List<T>(int count, Func<T> make) => Enumerable.Range(0, count).Select(_ => make()).ToList();

    /// <summary>What a field of an object that doesn't refer to others can have.</summary>
    private static object Plain(Rng rng, Type type)
    {
        if (type == typeof(int)) return Int(rng);
        if (type == typeof(short)) return (short)(rng.Below(4) == 0 ? rng.Below(65536) - 32768 : rng.Below(100));
        if (type == typeof(byte)) return (byte)rng.Below(256);
        if (type == typeof(float)) return VisualFxModel.Make.Float(rng);
        if (type == typeof(float[])) return VisualFxModel.Make.Floats(rng, 8);
        if (!type.IsGenericType) return null;
        // Values, or keys
        var item = type.GetGenericArguments()[0];
        var list = (IList)Activator.CreateInstance(type);
        for (var count = rng.Below(4); count > 0; count--)
            list.Add(item == typeof(int) ? Int(rng) : Filled(rng, Activator.CreateInstance(item)));
        return list;
    }

    private static object Filled(Rng rng, object item)
    {
        foreach (var field in Fields(item.GetType()).Where(f => f.Name is not ("XID" or "NodeType")))
            field.SetValue(item, Plain(rng, field.FieldType));
        foreach (var property in item.GetType().GetProperties().Where(p => p.CanWrite).OrderBy(p => p.MetadataToken))
            property.SetValue(item, Plain(rng, property.PropertyType));
        return item;
    }

    public static FXField Field(Rng rng, int number) => (FXField)Filled(rng, Activator.CreateInstance(FieldTypes[number]));

    /// <summary>The one field that C# has and doesn't read or write.</summary>
    public static bool IsUnread(Type type, string name) => type == typeof(FXActionData.ClusterAppearanceBillboardActionData71) && name == "Unk6";

    /// <summary>A record with these fields and numbers.</summary>
    public static object Fill(Type type, Func<Type, FXField> field, Func<int> number)
    {
        var record = Activator.CreateInstance(type);
        foreach (var member in Fields(type))
        {
            object value = member.FieldType == typeof(FXField) ? field(type)
                : member.FieldType == typeof(DS1RExtraNodes) ? Fill(member.FieldType, field, number)
                : member.FieldType == typeof(int) && !IsUnread(type, member.Name) ? number()
                : member.FieldType == typeof(float) ? (float)number()
                : member.FieldType == typeof(byte) ? (byte)number()
                : member.FieldType == typeof(List<ResourceEntry>) ? new List<ResourceEntry>()
                : null;
            if (value != null)
                member.SetValue(record, value);
        }
        return record;
    }

    /// <summary>An effect with an action for every type of record.</summary>
    public static FXR1 Records(FfxGame game, Func<Type, object> make)
    {
        var data = Subclasses(typeof(FXActionData)).Select(t => new FXContainer { FXNodes = [], ActionData = (FXActionData)make(t) });
        var modifiers = Subclasses(typeof(FXModifier)).Select(t => new FXContainer { FXNodes = [], Modifier = (FXModifier)make(t) });
        var actions = data.Concat(modifiers).Select((c, i) => new FXAction { ActionType = i, Container = c });
        return Alone(game, new FXState { Actions = actions.ToList(), Transitions = [] });
    }

    /// <summary>An effect with nothing but a state.</summary>
    public static FXR1 Alone(FfxGame game, FXState state) => New(game, new FXNode.EffectCreateNode133
    {
        EffectID = 5,
        Container1 = new FXContainer { FXNodes = [] },
        Container2 = game == FfxGame.BB ? null : new FXContainer { FXNodes = [] },
        States = [state]
    });

    private static FXR1 New(FfxGame game, FXNode root) => new()
    {
        Version = game == FfxGame.BB ? 2 : 1,
        Wide = game != FfxGame.DS1,
        RootFXNode = root
    };

    /// <summary>A node of this type. Those that hold others only have small ones below a depth.</summary>
    public FXNode Node(int id, int depth)
    {
        var node = (FXNode)Activator.CreateInstance(NodeTypes.First(t => t.Id == id).Type);
        Filled(rng, node);
        foreach (var field in Fields(node.GetType()))
        {
            if (field.Name == "NodeType")
                field.SetValue(node, id);
            else if (field.FieldType == typeof(FXNode))
                field.SetValue(node, id is >= 111 and <= 140 ? Condition(depth + 1) : Inner(depth + 1));
            else if (field.FieldType == typeof(FXContainer))
                field.SetValue(node, id is 37 or 38 && rng.Below(8) == 0 ? null : Container(depth + 1));
        }
        return node;
    }

    /// <summary>What another value has in it, which isn't a call as a rule.</summary>
    private FXNode Inner(int depth)
    {
        if (rng.Below(10) == 0)
            return null;
        if (isOdd && rng.Below(3) == 0)
            return Node(37 + rng.Below(2), depth);
        FXNode node;
        do
            node = Value(depth);
        while (Fxr1Text.Unwrapped(node) is FXNode.ActionCallNode or FXNode.EffectCallNode);
        return node;
    }

    private FXNode Value(int depth)
    {
        // Some are in several places
        if (_nodes.Count > 0 && rng.Below(12) == 0)
            return _nodes[rng.Below(_nodes.Count)];
        var type = NodeTypes[rng.Below(NodeTypes.Length)].Id;
        var isLarge = type is 37 or 38 or 82 or 84 or 91 or 95 or (>= 120 and <= 128) or (>= 141 and <= 148);
        var node = Node(depth > 3 && isLarge ? 1 : type, depth);
        _nodes.Add(node);
        return node;
    }

    /// <summary>One in three has only calls.</summary>
    private FXContainer Container(int depth)
    {
        if (_containers.Count > 0 && rng.Below(12) == 0)
            return _containers[rng.Below(_containers.Count)];
        var hasOnlyCalls = depth <= 3 && rng.Below(3) == 0;
        var container = new FXContainer { FXNodes = [] };
        for (var count = rng.Below(5); count > 0; count--)
        {
            var node = hasOnlyCalls ? Node(37 + rng.Below(2), depth) : Value(depth);
            if (isOdd || !container.FXNodes.Contains(node))
                container.FXNodes.Add(node);
        }
        FillContainer(container);
        _containers.Add(container);
        return container;
    }

    private void FillContainer(FXContainer container)
    {
        if (_isV2)
        {
            container.V2Count2 = rng.Below(3) == 0 ? rng.Below(container.FXNodes.Count + 1) : -1;
            (container.V2Unk10, container.V2Unk14) = (Int(rng), Int(rng));
            if (rng.Below(3) == 0)
            {
                container.Record = new FXRecord { Data = new byte[rng.Below(2) == 0 ? 8 : 48] };
                container.Record.Data[0] = (byte)(container.Record.Data.Length == 8 ? 0 : 1);
                container.Record.Data[7] = (byte)rng.Below(256);
            }
            return;
        }
        (container.UnkFlag1, container.UnkFlag2, container.UnkFlag3) = ((byte)rng.Below(3), (byte)rng.Below(3), (byte)rng.Below(3));
        object Record(Type type) => Fill(type, _ => Field(rng, rng.Below(FieldTypes.Length)), () => Int(rng));
        if (rng.Below(4) == 0)
        {
            var types = Subclasses(typeof(FXActionData));
            container.ActionData = (FXActionData)Record(types[rng.Below(types.Length)]);
            container.ActionData.Resources = List(rng.Below(3), () => new ResourceEntry { Unk = Int(rng), Data = Field(rng, rng.Below(FieldTypes.Length)) });
        }
        if (rng.Below(4) == 0)
        {
            var types = Subclasses(typeof(FXModifier));
            container.Modifier = (FXModifier)Record(types[rng.Below(types.Length)]);
        }
    }

    private FXNode Condition(int depth)
    {
        if (_conditions.Count > 0 && rng.Below(12) == 0)
            return _conditions[rng.Below(_conditions.Count)];
        if (isOdd && rng.Below(8) == 0)
            return rng.Below(2) == 0 ? null : Value(3);
        var type = ConditionTypes[rng.Below(ConditionTypes.Length)];
        var node = Node(depth > 5 && type is >= 120 and <= 128 ? 111 : type, depth);
        _conditions.Add(node);
        return node;
    }

    /// <summary>Half of them are small, so that some are the same.</summary>
    private FXAction Action()
    {
        if (rng.Below(2) == 0)
        {
            var container = new FXContainer { FXNodes = [new FXNode.IntNode { Value = rng.Below(3) }] };
            return new FXAction { ActionType = 1 + rng.Below(3), Container = container };
        }
        // Some of the types whose nodes are stored elsewhere in v2, and of those in the schema
        int[] types = [20, 27, 43, 59, 10000, 10600, 36, 130, .. schema.Actions.Keys.Order()];
        return new FXAction { ActionType = types[rng.Below(rng.Below(2) == 0 ? 8 : types.Length)], Container = Container(1) };
    }

    private FXNode.EffectCreateNode133 Root()
    {
        var root = new FXNode.EffectCreateNode133 { EffectID = Int(rng), Container1 = Container(2), States = List(1 + rng.Below(4), () => new FXState()) };
        if (!_isV2)
        {
            root.Unk = Int(rng);
            root.Container2 = Container(2);
            return root;
        }
        (root.V2Unk10, root.V2Unk18, root.V2Unk20) = (0, 0, 96);
        if (rng.Below(5) > 0)
        {
            var inner = Node(142, 2);
            var outer = (FXNode.ContainerNode)Node(141, 3);
            outer.Container = new FXContainer { FXNodes = [new FXNode.FloatNode { Value = 0.5f }, inner, new FXNode.IntNode { Value = 7 }] };
            root.V2Node = outer;
        }
        return root;
    }

    /// <summary>An effect, or three in one.</summary>
    public static FXR1 File(Rng rng, FfxGame game, FfxSchema schema, bool isOdd)
    {
        var make = new Fxr1Make(rng, game, schema, isOdd);
        var roots = List(isOdd || rng.Below(4) == 0 ? 3 : 1, make.Root);
        var all = roots.SelectMany(r => r.States).ToList();
        foreach (var root in roots)
            foreach (var state in root.States)
            {
                state.Actions = List(rng.Below(5), make.Action);
                // An odd one can lead to the state of another root
                var targets = isOdd && rng.Below(3) == 0 ? all : root.States;
                state.Transitions = List(rng.Below(4), () => new FXTransition
                {
                    TargetState = rng.Below(6) == 0 ? null : targets[rng.Below(targets.Count)],
                    EvaluatorNode = make.Condition(1)
                });
            }
        FXNode top = roots[0];
        if (roots.Count > 1)
        {
            var nodes = roots.Cast<FXNode>().ToList();
            if (isOdd)
                nodes.InsertRange(1, [new FXNode.IntNode { Value = 1 }, roots[0]]);
            top = new FXNode.EffectCreateNode134 { EffectID = Int(rng), Unk = Int(rng), Nodes = nodes };
        }
        return New(game, top);
    }
}

/// <summary>Random changes of values and exits. Each gives a letter for what was done.</summary>
internal static class Fxr1Edit
{
    public static string Value(Rng rng, IFxValue value)
    {
        while (value is IFxWrappedValue { Inner: { } inner })
            value = inner;
        switch (value.Kind)
        {
            case FxValueKind.Curve:
                var curves = (IFxCurveValue)value;
                var (curve, letter) = Curve(rng, curves.GetCurve(), value.Components);
                curves.SetCurve(curve);
                return letter;
            case FxValueKind.IntList:
                var list = ((IFxListValue)value).GetList();
                if (rng.Below(4) != 0)
                    list.Insert(rng.Below(list.Count + 1), Fxr1Make.Int(rng));
                ((IFxListValue)value).SetList(list);
                return "l";
            case FxValueKind.Other:
                return "-";
        }
        var numbers = value.Get();
        for (var i = 0; i < numbers.Length; i++)
            if (rng.Below(3) != 0)
                numbers[i] = Number(rng);
        value.Set(numbers);
        return "n";
    }

    private static double Number(Rng rng) => rng.Below(20) switch
    {
        0 => 0,
        1 => 1,
        2 => 0.5,
        3 => 1.5,
        4 => -2.5,
        5 => 3e9,
        6 => -1e20,
        7 => BitConverter.UInt64BitsToDouble(0x7FF8000000000000),
        8 => -0.0,
        9 => 123456789,
        _ => (rng.Below(2000001) - 1000000) / 1000.0
    };

    private static (FxrCurve, string) Curve(Rng rng, FxrCurve curve, int components)
    {
        switch (rng.Below(7))
        {
            case 0:
                return (curve, "s");
            case 1:
                // C# leaves the value as it is then
                curve.Function = curve.Function == Function.Linear ? Function.Bezier : Function.Linear;
                return (curve, "f");
            case 2:
                curve.Loop = !curve.Loop;
                return (curve, "f");
            case 3 when curve.Keyframes.Count > 0:
                curve.Keyframes.RemoveAt(rng.Below(curve.Keyframes.Count));
                return (curve, "r");
            case 4 or 5:
                var hasTangents = rng.Below(2) == 0;
                curve.Keyframes.Insert(rng.Below(curve.Keyframes.Count + 1), new FxrKeyframe
                {
                    Position = VisualFxModel.Make.Float(rng),
                    // Too few are filled with 0
                    Value = VisualFxModel.Make.Floats(rng, rng.Below(4) == 0 ? components - 1 : components),
                    In = hasTangents ? VisualFxModel.Make.Floats(rng, components) : null,
                    Out = hasTangents ? VisualFxModel.Make.Floats(rng, components) : null
                });
                return (curve, "a");
            default:
                VisualFxModel.Edit.Tweak(rng, curve);
                return (curve, "t");
        }
    }

    public static string Exit(Rng rng, IFxEditableTransition exit)
    {
        if (rng.Below(4) == 0)
        {
            var target = rng.Below(exit.StateCount + 1);
            exit.SetTarget(target);
            return target < exit.StateCount ? "t" : "x";
        }
        var parts = new List<IFxExpression>();
        void Add(IFxExpression e)
        {
            parts.Add(e);
            foreach (var operand in e.Operands)
                Add(operand);
        }
        Add(((IFxTransition)exit).Condition);
        var part = parts[rng.Below(parts.Count)];
        // Null in the conditions that are one node
        var editable = part as IFxEditableExpression;
        switch (part.Kind)
        {
            case FxExpressionKind.Compare or FxExpressionKind.And or FxExpressionKind.Or:
                string[] operators = ["==", "!=", "<", "<=", ">", ">=", "&&", "||", "?"];
                var op = operators[rng.Below(operators.Length)];
                editable?.SetOperator(op);
                return editable?.Operators.Contains(op) == true ? "o" : "x";
            case FxExpressionKind.Constant:
                editable?.SetValue(Fxr1Make.Int(rng));
                return editable == null ? "x" : "c";
            case FxExpressionKind.ArgumentA or FxExpressionKind.ArgumentB:
                editable.SetArgument(Fxr1Make.Int(rng), Fxr1Make.Int(rng));
                return "a";
            default:
                return "-";
        }
    }
}

/// <summary>The model as lines of text, with all that the interfaces tell. The Rust tests write the same.</summary>
internal static class Fxr1Text
{
    private static readonly MethodInfo At = typeof(Fxr1ValueAdapter).GetMethod("At", BindingFlags.NonPublic | BindingFlags.Instance)!;

    public static FXNode Unwrapped(FXNode node) => node switch
    {
        FXNode.FloatWrapNode82 w => Unwrapped(w.Node),
        FXNode.ColorWrapNode84 w => Unwrapped(w.Node),
        _ => node
    };

    /// <summary>All nodes, each once and before those below it.</summary>
    public static List<IFxNode> Nodes(IFxEffect effect)
    {
        var nodes = new List<IFxNode>();
        void Add(IFxNode node)
        {
            if (nodes.Contains(node))
                return;
            nodes.Add(node);
            foreach (var child in node.Children)
                Add(child);
        }
        if (effect.Root != null)
            Add(effect.Root);
        return nodes;
    }

    /// <summary>All actions, each once and before those that it calls.</summary>
    public static List<IFxAction> Actions(IFxEffect effect)
    {
        var actions = new List<IFxAction>();
        foreach (var node in Nodes(effect))
            foreach (var action in NodeActions(node))
                AddActions(actions, action);
        return actions;
    }

    private static IEnumerable<IFxAction> NodeActions(IFxNode node) =>
        node is IFxStatesNode s ? node.Actions.Concat(s.States.SelectMany(state => state.Actions)) : node.Actions;

    /// <summary>C# doesn't have the calls that are wrapped among those of the action.</summary>
    private static void AddActions(List<IFxAction> actions, IFxAction action)
    {
        if (actions.Contains(action))
            return;
        actions.Add(action);
        foreach (var value in Values(action).OfType<Fxr1ValueAdapter>())
        {
            IFxValue inner = value;
            while (inner is IFxWrappedValue { Inner: { } wrapped })
                inner = wrapped;
            if (((IFxCallValue)inner).Call is { } call)
                AddActions(actions, call);
        }
        foreach (var call in action.Calls)
            AddActions(actions, call);
    }

    /// <summary>The values of an action, but the one that isn't in the file.</summary>
    public static List<IFxValue> Values(IFxAction action) =>
        action.Values.Where(v => !Fxr1Make.IsUnread(action.Source.GetType(), v.Name)).ToList();

    public static List<string> Effect(IFxEffect effect)
    {
        var lines = new List<string> { $"effect {effect.Format} {effect.Id} {effect.States.Count}" };
        var done = new List<IFxAction>();
        foreach (var node in Nodes(effect))
        {
            lines.Add($"node {node.Kind} {node.TypeId} {string.Join(',', node.Children.Select(c => c.TypeId))}");
            AddLines(lines, done, node.Actions);
            foreach (var state in (node as IFxStatesNode)?.States ?? [])
            {
                lines.Add($"state {state.Index}");
                foreach (var exit in state.Transitions)
                    lines.Add($"exit {exit.TargetState} {((IFxEditableTransition)exit).StateCount} {Expression(exit.Condition)}");
                AddLines(lines, done, state.Actions);
            }
        }
        return lines;
    }

    private static void AddLines(List<string> lines, List<IFxAction> done, IEnumerable<IFxAction> actions)
    {
        foreach (var action in actions)
        {
            var count = done.Count;
            AddActions(done, action);
            lines.Add($"has {action.TypeId} {done.Count - count}");
            foreach (var added in done.Skip(count))
                lines.AddRange(Action(added));
        }
    }

    private static string Expression(IFxExpression e) => $"{e.Kind}[{e.Operator ?? "-"} {(e.Value is { } value ? value : "-")} {e.Index} " +
        $"{string.Join(',', (e as IFxEditableExpression)?.Operators ?? [])}{string.Concat(e.Operands.Select(o => " " + Expression(o)))}]";

    public static IEnumerable<string> Action(IFxAction action)
    {
        var role = action switch
        {
            IFxEffectParams list => list.ListIndex.ToString(),
            IFxPacked record => record.Kind.ToString(),
            _ => "-"
        };
        yield return string.Join('|', $"action {action.TypeId}", action.Name ?? "-", action.Slot ?? "-", Flag(action.IsAppearance, 'a') +
            Flag(action.HasLayout, 'l') + Flag(action.IsTyped, 't'), role,
            (action as IFxProxy)?.TargetEffect.ToString() ?? "-", string.Join(',', action.Calls.Select(c => c.TypeId)), action.Description ?? "-");
        var values = Values(action);
        for (var i = 0; i < values.Count; i++)
        {
            // Those that are there twice have the name of the place that was asked for last
            if (values[i] is Fxr1ValueAdapter value)
                At.Invoke(value, [action, i]);
            yield return "  " + Value(values[i]);
        }
    }

    private static string Flag(bool value, char flag) => value ? flag.ToString() : "";

    private static string Value(IFxValue v)
    {
        var flags = Flag(v.IsUnknown, 'u') + Flag(v.IsStored, 's') + Flag(v.IsConverted, 'c') + Flag(v.IsColor, 'k') + Flag(v is IFxFixedCurveShape, 'f');
        var members = string.Join(',', v.EnumMembers.Select(m => $"{m.Name}={m.Value}={m.Description ?? "-"}"));
        var type = (IFxTypedValue)v;
        return string.Join('|', v.Name, v.Kind, v.Components, flags, $"{type.FileType}={type.TypeName ?? "-"}", v.Resource ?? "-",
            v.TextureType ?? "-", v.Argument ?? "-", v.Enum ?? "-", members, v.Description ?? "-", Content(v));
    }

    private static string Content(IFxValue v)
    {
        switch (v.Kind)
        {
            case FxValueKind.Curve:
                var c = (IFxCurveValue)v;
                return $"{ModelText.Curve(c.GetCurve())} factors={ModelText.Floats(c.DisplayFactors)} modifiers={string.Join(',', c.ModifierTypes)}";
            case FxValueKind.IntList:
                return $"[{string.Join(',', ((IFxListValue)v).GetList())}]";
            case FxValueKind.Other:
                if (v is not Fxr1ValueAdapter value)
                    return "-";
                if (value.IsArgument)
                    return $"argument {value.ArgumentIndex} {string.Join(',', value.Extra)}";
                if (value.Call is { } call)
                    return $"call {call.TypeId}";
                return value.Inner is { } inner ? $"{Numbers(value.Factor)} * {Value(inner)}" : "-";
            default:
                return Numbers(v.Get());
        }
    }

    private static string Numbers(IEnumerable<double> numbers) =>
        string.Join(',', numbers.Select(n => double.IsNaN(n) ? "nan" : $"{BitConverter.DoubleToUInt64Bits(n):x}"));

    /// <summary>
    /// The texts of the comparison. C# has "argument -1 ()" for every value without a number, and so does the test. The
    /// value that isn't in the file is left out, and those after it are numbered as if it wasn't there.
    /// </summary>
    public static List<string> Flat(IFxEffect effect) =>
        FxModelCompare.Flatten(effect).Select(line => (Key: Renumbered(line.Key), line.Value)).Where(line => line.Key != null)
            .Select(line => $"{line.Key} = {line.Value}").ToList();

    public static List<string> Diff(IFxEffect a, IFxEffect b) =>
        FxModelCompare.Diff(a, b).Select(d => (Key: Renumbered(d.Key), d.A, d.B)).Where(d => d.Key != null)
            .Select(d => $"{d.Key} = {d.A ?? "-"} -> {d.B ?? "-"}").ToList();

    private static readonly Regex UnreadPlace = new(@"^(.*/Call 71 ClusterAppearanceBillboard(?:#\d+)?/)(\d+)( .*)$");

    private static string Renumbered(string key)
    {
        if (UnreadPlace.Match(key) is not { Success: true, Groups: var groups } || int.Parse(groups[2].Value) < 6)
            return key;
        var index = int.Parse(groups[2].Value);
        return index == 6 ? null : $"{groups[1].Value}{index - 1}{groups[3].Value}";
    }
}
