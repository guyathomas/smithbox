using System.Reflection;
using System.Text;
using Smithbox.Parity.VisualFxModel;
using SoulsFormats;
using StudioCore.Editors.FxEditor.Model;
using static SoulsFormats.FFXDLSE;
using Function = SoulsFormats.FxrPropertyFunction;
using Hash = Smithbox.Parity.VisualFxModel.Hash;

namespace Smithbox.Parity.VisualFxModelDlse;

/// <summary>
/// The model that the effect windows work on, for DLSE: what it shows of an effect, and what an edit through it writes.
///
/// As for FXR3, most of it is stored as hashes, and the Rust tests make the same random effects and edits. Build it with
/// -p:Only=VisualFxModel*, since it uses the helpers of <see cref="VisualFxModel.VisualFxModel"/>.
/// </summary>
public sealed class VisualFxModelDlse : IFixtureGenerator
{
    private const int RandomFiles = 40;

    public string Crate => "sb-fxmodel";

    private static readonly FfxGame[] Games = [FfxGame.DES, FfxGame.DS2, FfxGame.DS2S];

    private Fixtures _fixtures;
    private FfxSchema _schema;
    private SortedDictionary<string, byte[]> _files;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _schema = FfxSchema.Load(ModelFixtures.SchemaPath(fixtures, "ffx_schema.json"));
        _files = new(StringComparer.Ordinal);
        foreach (var folder in new[] { "", "_edited", "_lenient" })
            foreach (var path in Directory.GetFiles(Path.Join(fixtures.Directory, "../../../sb-fx/tests/fixtures/ffxdlse" + folder), "*.bin"))
                if (IsShown(File.ReadAllBytes(path)))
                    _files.Add($"ffxdlse{folder}-{Path.GetFileNameWithoutExtension(path)}", File.ReadAllBytes(path));

        Files();
        Readable();
        TypedActions();
        FileEdits();
        Structure();
        Types();
        Templates();
        Faults();
    }

    /// <summary>
    /// Whether C# can show an effect. It can't if the file isn't one, and it crashes if one holds other effects but none of
    /// them is a whole one.
    /// </summary>
    private bool IsShown(byte[] bytes)
    {
        FFXDLSE file;
        try
        {
            file = FFXDLSE.Read(bytes);
        }
        catch (Exception)
        {
            return false;
        }
        try
        {
            DlseText.Effect(Open(file, FfxGame.DES));
            return true;
        }
        catch (Exception)
        {
            if (file.Effect.Variants == null || file.Effect.Variants.Any(v => v.Effect.Variants == null))
                throw;
            return false;
        }
    }

    private void Text(string name, IEnumerable<string> lines) =>
        _fixtures.Bytes($"fx_model_dlse/{name}.txt", Encoding.UTF8.GetBytes(string.Join("\n", lines) + "\n"));

    private FfxEffectAdapter Open(FFXDLSE file, FfxGame game) => FfxModel.Adapt(file, _schema, game);

    private static FfxGame GameOf(FFXDLSE file) => file.Format == StreamFormat.DES ? FfxGame.DES : FfxGame.DS2;

    private static string Bytes(FFXDLSE file) => Hash.Of(file.Write());

    private static FFXDLSE Random(ulong seed) => DlseMake.File(new Rng(10000 + seed), seed % 2 == 0 ? StreamFormat.DES : StreamFormat.DS2, seed % 8 == 6);

    /// <summary>The effects of sb-fx, then random ones.</summary>
    private IEnumerable<(string Name, FFXDLSE File)> All() =>
    [
        .. _files.Select(f => (f.Key, FFXDLSE.Read(f.Value))),
        .. Enumerable.Range(0, RandomFiles).Select(seed => ($"random-{seed}", Random((ulong)seed)))
    ];

    #region Reading

    /// <summary>What the model tells of each file, read as one of every game, with what it uses.</summary>
    private void Files()
    {
        var lines = new List<string>();
        foreach (var (name, file) in All())
            foreach (var game in Games)
            {
                var effect = Open(file, game);
                var label = $"dlse-{name}-{game}";
                string[] uses =
                [
                    string.Join(' ', FxModelUsage.Actions(effect).Select(a => a.TypeId)),
                    string.Join(' ', FxModelUsage.Targets(effect)),
                    string.Join(' ', FxModelUsage.Resources(effect).Order(StringComparer.Ordinal))
                ];
                lines.Add(string.Join(' ', name, game, Hash.Of(label, DlseText.Effect(effect)), Hash.Of(label + "-flat", DlseText.Flat(effect)),
                    Hash.Of(label + "-uses", uses)));
            }
        Text("files", lines);

        // What a file has of numbers, and what saving adds to its lists
        lines.Clear();
        foreach (var (name, file) in All())
        {
            var result = new List<string> { name, $"{FfxEffectFile.GetId(file)}", FfxEffectFile.Signature(file).Replace(' ', '_') };
            result.Add(FfxResources.AppendMissing(file).ToString());
            result.Add(Bytes(file));
            var target = FfxEffectFile.CalledIds(file).FirstOrDefault();
            // C# misses the calls that are wrapped
            result.Add(HasWrappedCall(file) ? "-" : FfxEffectFile.RetargetCalls(file, target, 4321).ToString());
            result.Add(HasWrappedCall(file) ? "-" : Bytes(file));
            FfxEffectFile.SetId(file, -77);
            result.Add(HasWrappedCall(file) ? "-" : Bytes(file));
            result.Add(target.ToString());
            lines.Add(string.Join(' ', result));
        }
        Text("references", lines);
        Text("stems", new[] { 0, 5, -5, 1234567, 12345678, int.MinValue, int.MaxValue }.Select(id => $"{id} {FfxEffectFile.Stem(id, 7)}"));
    }

    private static bool HasWrappedCall(FFXDLSE file) => DlseText.Whole(file).SelectMany(AllLists)
        .SelectMany(l => l.Params).Any(p => p is Param82 or Param84 && DlseText.Unwrapped(p) is Param37 or Param38);

    private static IEnumerable<ParamList> AllLists(FXEffect effect)
    {
        var stack = new Stack<ParamList>([effect.ParamList1, effect.ParamList2]);
        foreach (var action in effect.StateMap.States.SelectMany(s => s.Actions))
            stack.Push(action.ParamList);
        while (stack.TryPop(out var list))
        {
            yield return list;
            foreach (var param in list.Params.Select(DlseText.Unwrapped))
                if (param is Param37 or Param38)
                    stack.Push((param as Param37)?.ParamList ?? ((Param38)param).ParamList);
        }
    }

    /// <summary>A few in full, for people to read.</summary>
    private void Readable()
    {
        foreach (var seed in new ulong[] { 3, 4, 6 })
        {
            var effect = Open(Random(seed), seed % 2 == 0 ? FfxGame.DES : FfxGame.DS2S);
            Text($"random_{seed}.model", DlseText.Effect(effect));
            Text($"random_{seed}.compare", DlseText.Flat(effect));
        }
    }

    #endregion

    #region Edits of values

    /// <summary>Every action of the schema, with every number of values that it can have.</summary>
    private void TypedActions()
    {
        var lines = new List<string>();
        foreach (var game in Games)
            foreach (var id in _schema.Actions.Keys.Order())
                foreach (var count in _schema.Layout(id, game)?.ParamCounts ?? [])
                {
                    var rng = new Rng((ulong)id * 1000 + (ulong)count * 8 + (ulong)game);
                    var format = game == FfxGame.DES ? StreamFormat.DES : StreamFormat.DS2;
                    var slots = _schema.Layout(id, game, count).Params;
                    var list = new ParamList();
                    for (var i = 0; i < count; i++)
                        list.Params.Add(DlseMake.Param(rng, format, slots[i].Types[rng.Below(slots[i].Types.Length)], 2));
                    var file = new FFXDLSE { Format = format };
                    file.Effect.StateMap.States.Add(new State { Actions = { new FFXDLSE.Action { ID = id, ParamList = list } } });
                    file = FFXDLSE.Read(file.Write());
                    lines.Add($"{game} {id} {count} {Edited(file, game, rng, $"dlse-typed-{game}-{id}-{count}")}");
                }
        Text("typed", lines);
    }

    /// <summary>The model and the file at each step, for a file with one action.</summary>
    private string Edited(FFXDLSE file, FfxGame game, Rng rng, string label)
    {
        var action = Open(file, game).States[0].Actions[0];
        if (!action.IsTyped)
            throw new Exception($"{label} doesn't fit");
        var first = file.Write();
        var result = new List<string> { Hash.Of(label, DlseText.Action(action)), Hash.Of(first) };
        void Step(string step, IEnumerable<int> values)
        {
            var before = ((IFxSnapshot)action).Snapshot();
            var isWrapped = false;
            var done = string.Concat(values.Select(i =>
            {
                isWrapped |= action.Values[i] is IFxWrappedValue { Inner: not null };
                return DlseEdit.Value(rng, action.Values[i]);
            }));
            result.Add(Hash.Of($"{label}-{step}", [done, .. DlseText.Action(action)]));
            result.Add(Bytes(file));
            ((IFxSnapshot)action).Restore(before);
            // C# doesn't put back a wrapped value
            if (!isWrapped && !file.Write().AsSpan().SequenceEqual(first))
                throw new Exception($"{label} isn't restored");
            file = FFXDLSE.Read(first);
            action = Open(file, game).States[0].Actions[0];
        }

        var count = action.Values.Count;
        Step("each", Enumerable.Range(0, count));
        Step("some", Enumerable.Range(0, count == 0 ? 0 : 8).Select(_ => rng.Below(count)).ToList());
        return string.Join(' ', result);
    }

    /// <summary>Changes of random values and exits, and what the comparison finds then.</summary>
    private void FileEdits()
    {
        var lines = new List<string>();
        foreach (var (name, file) in All())
        {
            var rng = new Rng((ulong)lines.Count);
            var game = GameOf(file);
            var effect = Open(file, game);
            var before = DlseText.Flat(effect);
            var actions = DlseText.Whole(effect).SelectMany(DlseText.Actions).ToList();
            var exits = DlseText.Whole(effect).SelectMany(e => e.States).SelectMany(s => s.Transitions).ToList();
            var done = new StringBuilder();
            for (var i = 0; i < 24; i++)
            {
                var action = actions[rng.Below(actions.Count)];
                if (action.Values.Count > 0)
                    done.Append(DlseEdit.Value(rng, action.Values[rng.Below(action.Values.Count)]));
                if (exits.Count > 0)
                    done.Append(DlseEdit.Exit(rng, (IFxEditableTransition)exits[rng.Below(exits.Count)]));
            }
            var label = $"dlse-edits-{name}";
            var first = Open(name.StartsWith("random") ? Random(ulong.Parse(name[7..])) : FFXDLSE.Read(_files[name]), game);
            lines.Add(string.Join(' ', name, Hash.Of(label, [done.ToString(), .. DlseText.Effect(effect)]), Bytes(file),
                Hash.Of(label + "-diff", DlseText.Diff(first, effect))));
            if (name is "random-4")
                Text("random_4.diff", DlseText.Diff(first, effect));
        }
        Text("edits", lines);

        var others = new List<string>();
        for (ulong seed = 0; seed + 1 < RandomFiles; seed++)
        {
            var (a, b) = (Random(seed), Random(seed + 1));
            others.Add($"{seed} {Hash.Of($"dlse-diff-{seed}", DlseText.Diff(Open(a, GameOf(a)), Open(b, GameOf(b))))}");
        }
        Text("diffs", others);
    }

    #endregion

    #region Changes of structure

    private void Structure()
    {
        var lines = new List<string>();
        for (ulong seed = 0; seed < 60; seed++)
        {
            var file = Random(seed);
            var rng = new Rng(500 + seed);
            // Of another copy, as in the app, since they are the objects themselves
            var effects = DlseText.Whole(Random(seed)).ToList();
            var templates = new FfxStructure.Templates(file.Format, effects).WithExits(effects);
            var result = Enumerable.Range(0, 24).Select(_ => Change(file, templates, rng)).ToList();
            result.Add(Hash.Of($"dlse-structure-{seed}", DlseText.Effect(Open(file, GameOf(file)))));
            lines.Add($"{seed} {string.Join(' ', result)}");
        }
        Text("structure", lines);
    }

    /// <summary>One change, and the file after it. "-" if there is nothing to change so.</summary>
    private string Change(FFXDLSE file, FfxStructure.Templates templates, Rng rng)
    {
        var kind = rng.Below(16);
        var effects = DlseText.Whole(file).ToList();
        var effect = effects[rng.Below(effects.Count)];
        var states = effect.StateMap.States;
        var (a, b, c) = (rng.Below(1000), rng.Below(1000), rng.Below(1000));
        // It doesn't get larger and larger
        if (file.Write().Length > 40000 && kind is 1 or 4 or 6 or 7 or 8 or 11 or 12 or 14)
            return "-";
        if (states.Count == 0)
        {
            FfxStructure.AddState(effect);
            return Bytes(file);
        }

        var index = a % states.Count;
        var state = states[index];
        var lists = CallLists(effect).ToList();
        var isDone = kind switch
        {
            0 => FfxStructure.AddState(effect) >= 0,
            1 => FfxStructure.DuplicateState(effect, file.Format, index) >= 0,
            2 => FfxStructure.DeleteState(effect, index),
            3 => FfxStructure.SwapStates(effect, index, b % states.Count),
            4 => state.Triggers.Count > 0 && FfxStructure.DuplicateExit(state, file.Format, b % state.Triggers.Count) >= 0,
            5 => state.Triggers.Count > 0 && FfxStructure.DeleteExit(state, b % state.Triggers.Count),
            6 => Added(state.Triggers, templates.NewExit()),
            7 => templates.Uses.Count > 0 && Added(state.Actions, templates.New(templates.Uses.Keys.ElementAt(b % templates.Uses.Count))),
            8 => state.Actions.Count > 0 && FfxStructure.Duplicate(state.Actions, b % state.Actions.Count, x => Clone(x, file.Format)) >= 0,
            9 => state.Actions.Count > 0 && FfxStructure.Delete(state.Actions, b % state.Actions.Count),
            10 => state.Actions.Count > 0 && FfxStructure.Move(state.Actions, b % state.Actions.Count, c % state.Actions.Count),
            11 or 12 when lists.Count > 0 => OfList(lists[a % lists.Count], l => FfxStructure.Duplicate(l, b % l.Count, x => Clone(x, file.Format)) >= 0),
            13 when lists.Count > 0 => OfList(lists[a % lists.Count], l => l.Count > 1 && FfxStructure.Delete(l, b % l.Count)),
            14 when lists.Count > 0 => OfList(lists[a % lists.Count], l => FfxStructure.Move(l, b % l.Count, c % l.Count)),
            15 => ChangeType(file, effect, b, c),
            _ => false
        };
        return isDone ? Bytes(file) : "-";
    }

    private static bool OfList(ParamList list, Func<List<Param>, bool> change) => change(list.Params);

    private static bool Added<T>(List<T> list, T item) where T : class
    {
        if (item != null)
            list.Add(item);
        return item != null;
    }

    private bool ChangeType(FFXDLSE file, FXEffect effect, int number, int type)
    {
        int[] Choices(Param param) => DlseMake.Types(file.Format).Where(t => FfxStructure.CanChangeType(param, t, file.Format)).ToArray();
        var lists = DlseText.Actions(Open(file, GameOf(file)), effect).Select(a => ((FfxActionAdapter)a).List);
        var places = lists.SelectMany(l => l.Params.Select((p, i) => (List: l, Index: i, Types: Choices(p)))).Where(p => p.Types.Length > 0).ToList();
        if (places.Count == 0)
            return false;
        var place = places[number % places.Count];
        return FfxStructure.ChangeType(place.List, place.Index, place.Types[type % place.Types.Length], file.Format);
    }

    /// <summary>The lists that entries can be added to: those of actions and of calls to actions.</summary>
    private static IEnumerable<ParamList> CallLists(FXEffect effect) => new[] { effect.ParamList1, effect.ParamList2 }.SelectMany(l => CallLists(l, false))
        .Concat(effect.StateMap.States.SelectMany(s => s.Actions).SelectMany(a => CallLists(a.ParamList, true)));

    private static IEnumerable<ParamList> CallLists(ParamList list, bool isAction)
    {
        if (isAction && FfxStructure.IsCallList(list))
            yield return list;
        foreach (var param in list.Params.Select(DlseText.Unwrapped))
            foreach (var inner in param switch
            {
                Param37 c => CallLists(c.ParamList, false),
                Param38 c => CallLists(c.ParamList, true),
                _ => []
            })
                yield return inner;
    }

    /// <summary>Every type changed to every other.</summary>
    private void Types()
    {
        var lines = new List<string>();
        foreach (var format in new[] { StreamFormat.DES, StreamFormat.DS2 })
            foreach (var from in DlseMake.Types(format))
                for (ulong seed = 0; seed < 3; seed++)
                {
                    var changed = new List<string>();
                    foreach (var to in Enumerable.Range(-1, 90))
                    {
                        var file = new FFXDLSE { Format = format };
                        var param = DlseMake.Param(new Rng(seed * 100 + (ulong)from), format, from, 3);
                        file.Effect.ParamList1.Params.Add(param);
                        // C# also takes DS2's numbers for DES, and writes files that can't be read
                        var isKnown = format == StreamFormat.DS2 || Param.DesBodyClass.ContainsKey(to);
                        if (isKnown && FfxStructure.ChangeType(file.Effect.ParamList1, 0, to, format))
                            changed.Add($"{to}:{Bytes(file)}");
                    }
                    if (changed.Count > 0)
                        lines.Add($"{format} {from} {seed} {string.Join(' ', changed)}");
                }
        Text("types", lines);
    }

    /// <summary>What new actions and exits start as after all the files.</summary>
    private void Templates()
    {
        foreach (var format in new[] { StreamFormat.DES, StreamFormat.DS2 })
        {
            var effects = All().Where(f => f.File.Format == format).SelectMany(f => DlseText.Whole(f.File)).ToList();
            var templates = new FfxStructure.Templates(format, effects).WithExits(effects);
            var lines = templates.Uses.Select(use => $"{use.Key} {use.Value} {Alone(format, new State { Actions = { templates.New(use.Key) } })}").ToList();
            lines.Add($"exit {templates.ExitUses} {Alone(format, new State { Triggers = { templates.NewExit() } })}");
            Text($"templates_{format}", lines);
        }
    }

    private static string Alone(StreamFormat format, State state)
    {
        var file = new FFXDLSE { Format = format };
        file.Effect.StateMap.States.Add(state);
        return Bytes(file);
    }

    #endregion

    /// <summary>What the report says is wrong in C#. Fails if it isn't so.</summary>
    private void Faults()
    {
        FFXDLSE Alone(params Param[] parameters)
        {
            var file = new FFXDLSE();
            var action = new FFXDLSE.Action { ID = 1, ParamList = new ParamList { Params = [.. parameters] } };
            file.Effect.StateMap.States.Add(new State { Actions = { action } });
            return file;
        }
        void Expect(bool isSo, string what)
        {
            if (!isSo)
                throw new Exception($"C# doesn't have this fault: {what}");
        }

        // A wrapped value isn't put back
        var wrapper = new Param82 { Param = new Param7 { Float = 1 } };
        var action = Open(Alone(wrapper), FfxGame.DS2).States[0].Actions[0];
        var before = ((IFxSnapshot)action).Snapshot();
        ((IFxWrappedValue)action.Values[0]).Inner.Set([5]);
        ((IFxSnapshot)action).Restore(before);
        Expect(((Param7)wrapper.Param).Float == 5, "snapshot of a wrapped value");

        // Large ints of a sequence are rounded when another key changes, and stay so when that is undone
        var sequence = new Param5 { TickInts = [new TickInt(0, 16777217), new TickInt(1, 5)] };
        action = Open(Alone(sequence), FfxGame.DS2).States[0].Actions[0];
        before = ((IFxSnapshot)action).Snapshot();
        var value = (IFxCurveValue)action.Values[0];
        var curve = value.GetCurve();
        curve.Keyframes[1].Value[0] = 6;
        value.SetCurve(curve);
        ((IFxSnapshot)action).Restore(before);
        Expect(sequence.TickInts[0].Int == 16777216 && sequence.TickInts[1].Int == 5, "rounded ints of a sequence");

        // And when the type of a constant changes
        var list = new ParamList { Params = { new Param1 { Int = 16777217 } } };
        FfxStructure.ChangeType(list, 0, 5, StreamFormat.DS2);
        Expect(((Param5)list.Params[0]).TickInts[0].Int == 16777216, "rounded int of another type");

        // A type of DS2 in a file of DES can't be read again
        var des = new FFXDLSE { Format = StreamFormat.DES };
        des.Effect.ParamList1.Params.Add(new Param7());
        var isUnreadable = false;
        FfxStructure.ChangeType(des.Effect.ParamList1, 0, 12, StreamFormat.DES);
        try { FFXDLSE.Read(des.Write()); } catch (Exception) { isUnreadable = true; }
        Expect(isUnreadable, "type of the wrong game");

        // A call that is wrapped still goes to the old effect
        var call = new Param37 { EffectID = 3 };
        var file = Alone(new Param82 { Param = call });
        Expect(FfxEffectFile.RetargetCalls(file, 3, 4) == 0 && call.EffectID == 3, "wrapped call");
        Expect(!FfxStructure.AllActions(Alone(new Param82 { Param = new Param38 { ActionID = 3 } }).Effect).Any(a => a.ID == 3), "wrapped call in templates");

        // A call is found as a value once the values of its action were read
        file = Alone(call);
        var effect = Open(file, FfxGame.DS2);
        action = effect.States[0].Actions[0];
        _ = action.Calls;
        Expect(effect.Adapt(call) is IFxAction, "call before its value");
        _ = action.Values;
        Expect(effect.Adapt(call) is not IFxAction, "call after its value");

        // What the comparison doesn't see
        void ExpectSame(FFXDLSE a, FFXDLSE b, string what) =>
            Expect(Bytes(a) != Bytes(b) && FxModelCompare.Diff(Open(a, FfxGame.DS2), Open(b, FfxGame.DS2)).Count == 0, "comparison of " + what);
        ExpectSame(Alone(new Param82 { Param = new Param7 { Float = 1 }, Float = 2 }), Alone(new Param82 { Param = new Param7 { Float = 3 }, Float = 4 }),
            "wrapped values");
        ExpectSame(Alone(new Param79 { Int1 = 1234567891 }), Alone(new Param79 { Int1 = 1234567892 }), "pairs of ints");
        ExpectSame(Alone(new Param5 { TickInts = [new TickInt(0, 16777217)] }), Alone(new Param5 { TickInts = [new TickInt(0, 16777216)] }), "large ints");
        file = Alone();
        file.Effect.ParamList1.Unk04 = 1;
        ExpectSame(Alone(), file, "the unknown number of a list");

        FFXDLSE Holding(uint hash, params FXEffect[] effects) => new()
        {
            Format = StreamFormat.DES,
            Effect = new FXEffect { Variants = [.. effects.Select(e => new FXEffect.Variant { Hash = hash, Effect = e })] }
        };
        ExpectSame(Holding(1, new FXEffect()), Holding(2, new FXEffect()), "what is stored beside an effect");
        foreach (var bytes in new[] { Holding(1).Write(), Holding(1, Holding(1, new FXEffect()).Effect).Write() })
        {
            FFXDLSE.Read(bytes);
            Expect(!IsShown(bytes), "a file with no effects or with files of them");
        }
    }
}

/// <summary>Random effects.</summary>
internal static class DlseMake
{
    private static readonly int[] Ds2Types = typeof(FFXDLSE).GetNestedTypes()
        .Where(t => t.IsSubclassOf(typeof(Param))).Select(t => int.Parse(t.Name[5..])).Where(t => t != 72).Order().ToArray();

    public static int[] Types(StreamFormat format) => format == StreamFormat.DES ? FFXDLSE.Param.DesBodyClass.Keys.Order().ToArray() : Ds2Types;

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

    private static List<int> Ints(Rng rng) => List(rng.Below(4), () => Int(rng));

    private static List<T> List<T>(int count, Func<T> make)
    {
        var list = new List<T>();
        for (var i = 0; i < count; i++)
            list.Add(make());
        return list;
    }

    private static PrimitiveColor Color(Rng rng) => new(Make.Float(rng), Make.Float(rng), Make.Float(rng), Make.Float(rng));

    private static List<T> Keys<T>(Rng rng, Func<float, T> make)
    {
        var tick = 0f;
        return List(rng.Below(4), () =>
        {
            var key = make(tick);
            tick += rng.Below(1000) / 300f;
            return key;
        });
    }

    public static Param Param(Rng rng, StreamFormat format, int type, int depth)
    {
        var bodyType = FfxStructure.BodyClass(type, format);
        if (depth > 3 && bodyType is 37 or 38 or 82 or 84)
            type = bodyType = 1;
        var param = (Param)Activator.CreateInstance(typeof(FFXDLSE).GetNestedType($"Param{bodyType}"));
        param.FileType = type;
        if (format == StreamFormat.DES)
            param.ClassVersion = 1 + rng.Below(2);
        var properties = param.GetType().GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly);
        foreach (var property in properties.OrderBy(p => p.MetadataToken))
            property.SetValue(param, Value(rng, format, property.PropertyType, depth));
        return param;
    }

    private static object Value(Rng rng, StreamFormat format, Type type, int depth)
    {
        if (type == typeof(int)) return Int(rng);
        if (type == typeof(float)) return Make.Float(rng);
        if (type == typeof(PrimitiveColor)) return Color(rng);
        if (type == typeof(List<int>)) return Ints(rng);
        if (type == typeof(List<TickInt>)) return Keys(rng, t => new TickInt(t, Int(rng)));
        if (type == typeof(List<TickFloat>)) return Keys(rng, t => new TickFloat(t, Make.Float(rng)));
        if (type == typeof(List<TickFloat3>)) return Keys(rng, t => new TickFloat3(t, Make.Float(rng), Make.Float(rng), Make.Float(rng)));
        if (type == typeof(List<TickColor>)) return Keys(rng, t => new TickColor(t, Color(rng)));
        if (type == typeof(List<TickColor3>)) return Keys(rng, t => new TickColor3(t, Color(rng), Color(rng), Color(rng)));
        if (type == typeof(Param)) return rng.Below(3) == 0 ? Call(rng, format, depth + 1) : AnyParam(rng, format, depth + 1);
        if (type == typeof(ParamList)) return List(rng, format, depth + 1);
        throw new NotSupportedException(type.Name);
    }

    private static Param Call(Rng rng, StreamFormat format, int depth) =>
        Param(rng, format, (format == StreamFormat.DES ? 31 : 37) + rng.Below(2), depth);

    private static Param AnyParam(Rng rng, StreamFormat format, int depth)
    {
        var types = Types(format);
        return Param(rng, format, types[rng.Below(types.Length)], depth);
    }

    /// <summary>One in three has only calls.</summary>
    private static ParamList List(Rng rng, StreamFormat format, int depth)
    {
        var hasOnlyCalls = depth <= 3 && rng.Below(3) == 0;
        var list = new ParamList { Unk04 = rng.Below(3) };
        if (format == StreamFormat.DES)
            list.ClassVersion = 1 + rng.Below(2);
        list.Params = List(rng.Below(4), () => hasOnlyCalls ? Call(rng, format, depth) : AnyParam(rng, format, depth));
        return list;
    }

    private static Evaluatable Evaluator(Rng rng, int depth)
    {
        T Two<T>() where T : EvaluatableBinary, new() => new() { Left = Evaluator(rng, depth + 1), Right = Evaluator(rng, depth + 1) };
        return rng.Below(depth > 5 ? 9 : 18) switch
        {
            0 => new EvaluatableConstant { Value = Int(rng) },
            1 => new Evaluatable2 { Unk00 = Int(rng), ArgIndex = Int(rng) },
            2 => new Evaluatable3 { Unk00 = Int(rng), ArgIndex = Int(rng) },
            3 => new EvaluatableCurrentTick(),
            4 => new EvaluatableTotalTick(),
            5 => new EvaluatableChildExists(),
            6 => new EvaluatableParentExists(),
            7 => new EvaluatableDistanceFromCamera(),
            8 => new EvaluatableEmittersStopped(),
            9 => Two<EvaluatableAnd>(),
            10 => Two<EvaluatableOr>(),
            11 => Two<EvaluatableGE>(),
            12 => Two<EvaluatableGT>(),
            13 => Two<EvaluatableLE>(),
            14 => Two<EvaluatableLT>(),
            15 => Two<EvaluatableEQ>(),
            16 => Two<EvaluatableNE>(),
            _ => new EvaluatableNot { Operand = Evaluator(rng, depth + 1) }
        };
    }

    private static State State(Rng rng, StreamFormat format, int stateCount) => new()
    {
        Actions = List(rng.Below(4), () => new FFXDLSE.Action { ID = Int(rng), ParamList = List(rng, format, 1) }),
        Triggers = List(rng.Below(4), () => new Trigger
        {
            StateIndex = rng.Below(6) == 0 ? Int(rng) : rng.Below(stateCount + 1) - 1,
            Evaluator = Evaluator(rng, 1)
        })
    };

    private static FXEffect Effect(Rng rng, StreamFormat format)
    {
        var effect = new FXEffect { ID = Int(rng) };
        if (format == StreamFormat.DES)
            effect.ClassVersion = 3 + rng.Below(2);
        effect.ParamList1 = List(rng, format, 1);
        effect.ParamList2 = List(rng, format, 1);
        var states = rng.Below(5);
        effect.StateMap.States = List(states, () => State(rng, format, states));
        effect.ResourceSet = new ResourceSet { Vector1 = Ints(rng), Vector2 = Ints(rng), Vector3 = Ints(rng), Vector4 = Ints(rng), Vector5 = Ints(rng) };
        return effect;
    }

    /// <summary>An effect, or a file with three of them, as it is after it was written.</summary>
    public static FFXDLSE File(Rng rng, StreamFormat format, bool isWrapper)
    {
        var file = new FFXDLSE { Format = format };
        file.Effect = isWrapper
            ? new FXEffect
            {
                ID = Int(rng),
                Variants = List(3, () => new FXEffect.Variant { Unk00 = (short)rng.Below(3), Hash = (uint)rng.Next(), Effect = Effect(rng, format) })
            }
            : Effect(rng, format);
        return FFXDLSE.Read(file.Write());
    }
}

/// <summary>Random changes of values and exits. Each gives a letter for what was done.</summary>
internal static class DlseEdit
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
                    list.Insert(rng.Below(list.Count + 1), DlseMake.Int(rng));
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
                    Position = Make.Float(rng),
                    // Too few are filled with 0
                    Value = Make.Floats(rng, rng.Below(4) == 0 ? components - 1 : components),
                    In = hasTangents ? Make.Floats(rng, components) : null,
                    Out = hasTangents ? Make.Floats(rng, components) : null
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
        var editable = (IFxEditableExpression)part;
        switch (part.Kind)
        {
            case FxExpressionKind.Compare or FxExpressionKind.And or FxExpressionKind.Or:
                string[] operators = ["==", "!=", "<", "<=", ">", ">=", "&&", "||", "?"];
                var op = operators[rng.Below(operators.Length)];
                editable.SetOperator(op);
                return editable.Operators.Contains(op) ? "o" : "x";
            case FxExpressionKind.Constant:
                editable.SetValue(DlseMake.Int(rng));
                return "c";
            case FxExpressionKind.ArgumentA or FxExpressionKind.ArgumentB:
                editable.SetArgument(DlseMake.Int(rng), DlseMake.Int(rng));
                return "a";
            default:
                return "-";
        }
    }
}

/// <summary>The model as lines of text, with all that the interfaces tell. The Rust tests write the same.</summary>
internal static class DlseText
{
    /// <summary>The effects of a file: itself, or those that it holds.</summary>
    public static IEnumerable<IFxEffect> Whole(IFxEffect effect) =>
        effect is IFxVariants { Variants.Count: > 0 } v ? v.Variants : [effect];

    public static IEnumerable<FXEffect> Whole(FFXDLSE file) =>
        file.Effect.Variants?.Select(v => v.Effect) ?? [file.Effect];

    public static Param Unwrapped(Param param) => param switch
    {
        Param82 w => Unwrapped(w.Param),
        Param84 w => Unwrapped(w.Param),
        _ => param
    };

    /// <summary>All actions of one effect, each before those that it calls.</summary>
    public static IEnumerable<IFxAction> Actions(IFxEffect effect) =>
        effect.Root.Actions.Concat(effect.States.SelectMany(s => s.Actions)).SelectMany(WithCalls);

    public static IEnumerable<IFxAction> Actions(IFxEffect file, FXEffect effect) =>
        Actions(Whole(file).First(e => ReferenceEquals(((FfxEffectAdapter)e).Effect, effect)));

    private static IEnumerable<IFxAction> WithCalls(IFxAction action) => action.Calls.SelectMany(WithCalls).Prepend(action);

    public static List<string> Effect(IFxEffect effect)
    {
        var lines = new List<string> { $"effect {effect.Format} {effect.Id}" };
        // What it shows itself is the first one
        lines.AddRange(One(effect));
        foreach (var variant in ((IFxVariants)effect).Variants)
        {
            lines.Add($"variant {variant.Id}");
            lines.AddRange(One(variant));
        }
        return lines;
    }

    private static IEnumerable<string> One(IFxEffect effect)
    {
        foreach (var state in effect.States)
        {
            yield return $"state {state.Index}";
            foreach (var exit in state.Transitions)
                yield return $"exit {exit.TargetState} {((IFxEditableTransition)exit).StateCount} {Expression(exit.Condition)}";
            foreach (var line in state.Actions.SelectMany(WithCalls).SelectMany(Action))
                yield return line;
        }
        var root = effect.Root;
        yield return $"node {root.Kind} {root.TypeId} {root.Children.Count}";
        foreach (var (kind, ids) in ((IFxResourceLists)root).ResourceLists)
            yield return $"list {kind} {string.Join(',', ids)}";
        foreach (var line in root.Actions.SelectMany(WithCalls).SelectMany(Action))
            yield return line;
    }

    private static string Expression(IFxExpression e) => $"{e.Kind}[{e.Operator ?? "-"} {(e.Value is { } value ? value : "-")} {e.Index} " +
        $"{string.Join(',', ((IFxEditableExpression)e).Operators)}{string.Concat(e.Operands.Select(o => " " + Expression(o)))}]";

    public static IEnumerable<string> Action(IFxAction action)
    {
        yield return string.Join('|', $"action {action.TypeId}", action.Name ?? "-", action.Slot ?? "-", Flag(action.IsAppearance, 'a') +
            Flag(action.HasLayout, 'l') + Flag(action.IsTyped, 't'), (action as IFxEffectParams)?.ListIndex.ToString() ?? "-",
            (action as IFxProxy)?.TargetEffect.ToString() ?? "-", string.Join(',', action.Calls.Select(c => c.TypeId)), action.Description ?? "-");
        foreach (var value in action.Values)
            yield return "  " + Value(value);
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
                if (((FfxValueAdapter)v).IsArgument)
                    return $"argument {((IFxArgumentValue)v).ArgumentIndex} {string.Join(',', ((IFxArgumentValue)v).Extra)}";
                if (((IFxCallValue)v).Call is { } call)
                    return $"call {call.TypeId}";
                var wrapped = (IFxWrappedValue)v;
                return $"{Numbers(wrapped.Factor)} * {Value(wrapped.Inner)}";
            default:
                return Numbers(v.Get());
        }
    }

    private static string Numbers(IEnumerable<double> numbers) =>
        string.Join(',', numbers.Select(n => double.IsNaN(n) ? "nan" : $"{BitConverter.DoubleToUInt64Bits(n):x}"));

    /// <summary>The texts of the comparison. C# has "argument -1 ()" for calls and wrapped values, and so does the test.</summary>
    public static List<string> Flat(IFxEffect effect) => FxModelCompare.Flatten(effect).Select(line => $"{line.Key} = {line.Value}").ToList();

    public static List<string> Diff(IFxEffect a, IFxEffect b) =>
        FxModelCompare.Diff(a, b).Select(d => $"{d.Key} = {d.A ?? "-"} -> {d.B ?? "-"}").ToList();
}
