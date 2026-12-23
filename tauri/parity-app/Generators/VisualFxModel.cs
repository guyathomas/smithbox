using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text;
using SoulsFormats;
using StudioCore.Editors.Common;
using StudioCore.Editors.FxEditor;
using StudioCore.Editors.FxEditor.Model;
using Function = SoulsFormats.FxrPropertyFunction;

namespace Smithbox.Parity.VisualFxModel;

/// <summary>
/// The model that the effect windows work on, for FXR3: what it shows of an effect, and what an edit through it writes.
///
/// Most of it is only stored as hashes of the text or the file. Random choices come from <see cref="Rng"/>, which the
/// Rust tests have as well, so the edits themselves aren't stored. With the environment variable FX_MODEL_TEXTS set to
/// a folder, the texts are written there, to compare them with those of the Rust tests.
/// </summary>
public sealed class VisualFxModel : IFixtureGenerator
{
    public string Crate => "sb-fxmodel";

    private static readonly FxrGame[] Games = Enum.GetValues<FxrGame>();

    private Fixtures _fixtures;
    private FxrSchema _schema;
    private SortedDictionary<string, byte[]> _files;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _schema = FxrSchema.Load(ModelFixtures.SchemaPath(fixtures, "fxr_schema.json"));
        _files = new(StringComparer.Ordinal);
        foreach (var path in Directory.GetFiles(Path.Join(fixtures.Directory, "../../../sb-fx/tests/fixtures/fxr3"), "*.fxr"))
            _files.Add(Path.GetFileNameWithoutExtension(path), File.ReadAllBytes(path));

        Numbers();
        Effects();
        Readable();
        OtherTexts();
        TypedActions();
        RawActions();
        FileEdits();
        Differences();
        States();
        Structure();
        SharedModifiers();
        Replacements();
        Curves();
        Modifiers();
    }

    private void Text(string name, IEnumerable<string> lines) =>
        _fixtures.Bytes($"fx_model/{name}.txt", Encoding.UTF8.GetBytes(string.Join("\n", lines) + "\n"));

    private FxrEffectAdapter Open(string file, FxrGame game) => new(FXR.Read(_files[file]), _schema, game);

    /// <summary>The game a file was made for, or ER.</summary>
    private static FxrGame GameOf(string file) =>
        Games.Cast<FxrGame?>().FirstOrDefault(g => file.Split('_').Contains(g.ToString())) ?? FxrGame.ER;

    private static string Bytes(FXR file) => Hash.Of(file.Write());

    #region Reading

    /// <summary>Numbers in the three ways that the comparison writes them.</summary>
    private void Numbers()
    {
        var values = new List<double>
        {
            0, -0.0, 1, -1, 0.1, 0.1f, 1.0 / 3, 1f / 3, 100, 123456789, 1234567890, 4294967295, 1e9, 999999999.5, 0.0001, 0.00001,
            0.00012345678912, 1e15, 1e16, 9e15, 8999999999999999, 1e17, 123456789012345680, 1e20, 1e-20, float.MaxValue, float.Epsilon,
            double.MaxValue, double.Epsilon, double.NaN, double.PositiveInfinity, double.NegativeInfinity, 5e-324, 9007199254740993,
            // Exactly between two texts of nine digits
            1048576.125, 1048576.375, 2097152.25, 2097152.75, 16777.0166015625, -1048576.125, 1234567885, 1234567895, 0.000244140625
        };
        var rng = new Rng(1);
        for (var i = 0; i < 50; i++)
        {
            values.Add(BitConverter.UInt32BitsToSingle((uint)rng.Next()));
            values.Add(BitConverter.UInt64BitsToDouble(rng.Next()));
            values.Add((rng.Below(2000001) - 1000000) / 1000f);
        }
        Text("numbers", values.Select(v => string.Join(' ',
            $"{BitConverter.DoubleToUInt64Bits(v):x16}",
            v.ToString("G9", CultureInfo.InvariantCulture),
            v.ToString("R", CultureInfo.InvariantCulture),
            ModelFixtures.Private<string>(typeof(FxModelCompare), "Exact", v))));
    }

    /// <summary>Each file, read as one of every game.</summary>
    private void Effects()
    {
        var lines = new List<string>();
        foreach (var file in _files.Keys)
            foreach (var game in Games)
            {
                var effect = Open(file, game);
                var label = $"effects-{file}-{game}";
                var actions = string.Join(' ', FxModelUsage.Actions(effect).Select(a => a.TypeId));
                // Those that the app uses for this format
                var targets = string.Join(' ', FxUsage.Targets(effect.Fxr));
                var resources = string.Join(' ', FxUsage.ResourceNames(effect.Fxr, _schema, game).Order(StringComparer.Ordinal));
                lines.Add(string.Join(' ', file, game,
                    Hash.Of(label, ModelText.Effect(effect)),
                    Hash.Of(label + "-flat", CompareText.Flatten(effect)),
                    Hash.Of(label + "-uses", [actions, targets, resources])));
            }
        Text("effects", lines);
    }

    /// <summary>A few in full, for people to read.</summary>
    private void Readable()
    {
        foreach (var file in new[] { "small_DS3", "small_NR", "operands_3FFF" })
        {
            var effect = Open(file, GameOf(file));
            Text($"{file}.model", ModelText.Effect(effect));
            Text($"{file}.compare", CompareText.Flatten(effect));
        }
    }

    /// <summary>How the comparison writes what only the older formats have.</summary>
    private void OtherTexts()
    {
        FxExpression Of(FxExpressionKind kind, int index, double? value = null, string op = null, params FxExpression[] operands) =>
            new() { Kind = kind, Index = index, Value = value, Operator = op, Operands = operands };

        var time = Of(FxExpressionKind.StateTime, -1);
        FxExpression[] expressions =
        [
            time,
            Of(FxExpressionKind.Constant, 0), Of(FxExpressionKind.Constant, 0, 0.1f), Of(FxExpressionKind.Constant, 0, 1e20),
            Of(FxExpressionKind.ArgumentB, 4, 2.5), Of(FxExpressionKind.Not, 0, null, null, time),
            Of(FxExpressionKind.And, 1, null, "&&", time, Of(FxExpressionKind.Compare, 2, null, ">", time)),
            Of(FxExpressionKind.Compare, 2)
        ];
        OtherValue[] values =
        [
            new() { Numbers = [16777217, -5], Kind = FxValueKind.Int }, new() { Numbers = [16777217, 0.1f], Kind = FxValueKind.Float },
            new() { TypeName = "Float", FileType = 7, Numbers = [1] }, new() { FileType = 7, Numbers = [1] },
            new() { Kind = FxValueKind.Curve }, new() { Kind = FxValueKind.IntList }, new() { IsStored = true }, new()
        ];
        Text("other_texts",
        [
            .. expressions.Select(e => ModelFixtures.Private<string>(typeof(FxModelCompare), "Expression", e)),
            .. values.Select(v => ModelFixtures.Private<string>(typeof(FxModelCompare), "Value", v)),
            ModelFixtures.Private<string>(typeof(FxModelCompare), "Value", new OtherArgument { ArgumentIndex = 3, Extra = [1, 2] })
        ]);
    }

    #endregion

    #region Edits of values

    private static FXR One(FxrGame game, FxrAction action)
    {
        var file = FXR.Create(game, 1);
        file.Root.Configs.Add(new FxrConfig { Actions = { action } });
        return file;
    }

    /// <summary>
    /// Every action of the schema: without any data, after changing each of its values, and after some more changes.
    /// </summary>
    private void TypedActions()
    {
        var lines = new List<string>();
        foreach (var game in Games)
            foreach (var type in _schema.Actions.Keys.Order().Where(type => _schema.GetLayout(type, game) != null))
            {
                var rng = new Rng((ulong)type * 8 + (ulong)game);
                var file = One(game, new FxrAction { Type = (short)type });
                lines.Add($"{game} {type} {Edited(file, game, rng, $"typed-{game}-{type}")}");
            }
        Text("typed", lines);
    }

    /// <summary>Actions that the schema has no layout for, or that don't fit it.</summary>
    private void RawActions()
    {
        var lines = new List<string>();
        foreach (var game in Games)
            for (var seed = 0; seed < 12; seed++)
            {
                var rng = new Rng(1000 + (ulong)seed * 8 + (ulong)game);
                var file = One(game, Make.Action(rng, game, seed % 2 == 0 ? 9999 : 600));
                lines.Add($"{game} {seed} {Edited(file, game, rng, $"raw-{game}-{seed}")}");
            }
        Text("raw", lines);
    }

    /// <summary>The model and the file at each step, for a file with one action.</summary>
    private string Edited(FXR file, FxrGame game, Rng rng, string label)
    {
        var effect = new FxrEffectAdapter(file, _schema, game);
        var action = ((FxrNodeAdapter)effect.Root).Configs[0].Actions[0];
        var snapshots = (IFxSnapshot)action;
        var first = file.Write();
        var result = new List<string> { Hash.Of(label, ModelText.Action(action)) };

        void Step(string step, IEnumerable<int> values)
        {
            var before = snapshots.Snapshot();
            var done = new StringBuilder();
            foreach (var i in values)
                done.Append(Edit.Value(rng, action, i, game));
            result.Add(Hash.Of($"{label}-{step}", [done.ToString(), .. ModelText.Action(action)]));
            result.Add(Bytes(file));
            snapshots.Restore(before);
            if (!file.Write().AsSpan().SequenceEqual(first))
                throw new Exception($"{label} isn't restored");
        }

        var count = action.Values.Count;
        var all = Enumerable.Range(0, count);
        Step("each", rng.Below(2) == 0 ? all : all.Reverse());
        Step("some", Enumerable.Range(0, count == 0 ? 0 : 8).Select(_ => rng.Below(count)).ToList());
        return string.Join(' ', result);
    }

    /// <summary>Changes of random values of random actions.</summary>
    private void FileEdits()
    {
        var lines = new List<string>();
        foreach (var (file, seed) in _files.Keys.SelectMany(f => new ulong[] { 1, 2 }.Select(s => (f, s))))
        {
            var game = GameOf(file);
            var effect = Open(file, game);
            var actions = effect.Fxr.AllActions().Select(a => (IFxAction)effect.Adapt(a)).ToList();
            if (actions.Count == 0)
                continue;
            var rng = new Rng(seed);
            var result = new StringBuilder();
            for (var i = 0; i < 12; i++)
            {
                var action = actions[rng.Below(actions.Count)];
                var count = action.Values.Count;
                if (count > 0)
                    result.Append(Edit.Value(rng, action, rng.Below(count), game));
            }
            effect.Fxr.RebuildReferences();
            var label = $"file-{file}-{seed}";
            lines.Add($"{file} {seed} {Hash.Of(label, [result.ToString(), .. ModelText.Effect(effect)])} {Bytes(effect.Fxr)}");
        }
        Text("files", lines);
    }

    /// <summary>What the comparison finds after some changes, and between effects that have little in common.</summary>
    private void Differences()
    {
        var lines = new List<string>();
        foreach (var game in Games)
        {
            var a = Open($"rich_{game}", game);
            var b = Open($"rich_{game}", game);
            var actions = b.Fxr.AllActions().Select(x => (IFxAction)b.Adapt(x)).ToList();
            var rng = new Rng(7);
            for (var i = 0; i < 10; i++)
            {
                var action = actions[rng.Below(actions.Count)];
                var count = action.Values.Count;
                if (count > 0)
                    Edit.Value(rng, action, rng.Below(count), game);
            }
            var other = Open($"small_{game}", game);
            lines.Add(string.Join(' ', game,
                Hash.Of($"diff-{game}", CompareText.Diff(a, b)),
                Hash.Of($"diff-{game}-other", CompareText.Diff(a, other)),
                Hash.Of($"diff-{game}-back", CompareText.Diff(other, a))));
            if (game == FxrGame.ER)
                Text("rich_ER.diff", CompareText.Diff(a, b));
        }
        Text("diff", lines);
    }

    #endregion

    #region Changes of structure

    /// <summary>Random changes of the states, with the file after each.</summary>
    private void States()
    {
        var lines = new List<string>();
        foreach (var game in Games)
            for (ulong seed = 0; seed < 8; seed++)
            {
                var file = Open($"small_{game}", game).Fxr;
                var rng = new Rng(seed);
                // Only one with lists counts
                if (seed % 2 == 1)
                    file.Root.Actions.Insert(0, new FxrAction { Type = 199 });
                foreach (var node in FXR.Walk(file.Root))
                    foreach (var map in node.Actions.Where(a => a.Type == 199 && a.Section10s.Count > 0).Select(a => a.Section10s[0]))
                    {
                        map.Clear();
                        for (var i = rng.Below(6); i > 0; i--)
                            map.Add(rng.Below(3));
                    }
                var (bank, entry) = Bank(file);
                var result = Enumerable.Range(0, 14).Select(_ => StateChange(file, bank, entry, rng)).ToList();
                lines.Add($"{game} {seed} {string.Join(' ', result)}");
            }
        Text("states", lines);
    }

    private static string StateChange(FXR file, FxBank bank, FxEntry entry, Rng rng)
    {
        var kind = rng.Below(5);
        var (a, b) = (rng.Below(file.States.Count), rng.Below(file.States.Count));
        var isDone = true;
        new FxStatesAction(bank, entry, fxr =>
        {
            switch (kind)
            {
                case 0: FxStateOps.Add(fxr); break;
                case 1: FxStateOps.Duplicate(fxr, a); break;
                case 2: isDone = FxStateOps.Delete(fxr, a); break;
                case 3: FxStateOps.Swap(fxr, a, b); break;
                case 4:
                    var condition = FxStateOps.NewCondition();
                    condition.TargetState = b;
                    fxr.States[a].Conditions.Insert(0, condition);
                    break;
            }
        }).Execute();
        return isDone ? Bytes(file) : "refused";
    }

    private static (FxBank, FxEntry) Bank(FXR file)
    {
        // The changes only tell it that the effect isn't saved
        var bank = (FxBank)RuntimeHelpers.GetUninitializedObject(typeof(FxBank));
        return (bank, new FxEntry { Fxr = file });
    }

    /// <summary>Random changes of nodes, configs and actions, with the file after each.</summary>
    private void Structure()
    {
        var lines = new List<string>();
        foreach (var game in Games)
            for (ulong seed = 0; seed < 8; seed++)
            {
                var file = Open($"small_{game}", game).Fxr;
                var rng = new Rng(100 + seed);
                var (bank, entry) = Bank(file);
                var result = Enumerable.Range(0, 20).Select(_ => StructureChange(file, bank, entry, rng)).ToList();
                lines.Add($"{game} {seed} {string.Join(' ', result)}");
            }
        Text("structure", lines);
    }

    private static string StructureChange(FXR file, FxBank bank, FxEntry entry, Rng rng)
    {
        var nodes = FXR.Walk(file.Root).ToList();
        var actions = file.AllActions().ToList();
        var configs = nodes.SelectMany(n => n.Configs).ToList();
        var kind = rng.Below(8);
        var (node, other) = (nodes[rng.Below(nodes.Count)], nodes[rng.Below(nodes.Count)]);
        var parent = FxNodeOps.FindParent(file.Root, node);
        var (action, source) = (actions[rng.Below(actions.Count)], actions[rng.Below(actions.Count)]);
        var number = rng.Below(6);
        EditorAction change = kind switch
        {
            0 when nodes.Count < 40 => FxNodeListAction.Add(bank, entry, other, FxClone.Node(node), number),
            1 when parent != null => FxNodeListAction.Remove(bank, entry, parent, node),
            2 when parent != null && !FxNodeOps.IsInBranch(node, other) => new FxNodeMoveAction(bank, entry, node, parent, other, number),
            3 when parent != null && nodes.Count < 40 => new FxNodeSpliceAction(bank, entry, parent, node,
                nodes.Take(number % 3).Select(n => new FxrNode { Type = n.Type, Actions = n.Actions.Select(FxClone.Action).ToList() }).ToList()),
            4 => FxConfigListAction.Add(bank, entry, node, new FxrConfig { Type = 1005, Actions = { FxClone.Action(source) } }),
            5 when node.Configs.Count > 0 => FxConfigListAction.Remove(bank, entry, node, node.Configs[number % node.Configs.Count]),
            6 when configs.Count > 0 => new FxSetSlotAction(bank, entry, configs[number % configs.Count], number, source),
            7 => new FxReplaceActionAction(bank, entry, action, source),
            _ => null
        };
        if (change == null)
            return "-";
        change.Execute();
        return Bytes(file);
    }

    /// <summary>A change of each modifier, which other curves can share.</summary>
    private void SharedModifiers()
    {
        var lines = new List<string>();
        foreach (var name in _files.Keys.Where(f => f.StartsWith("modifiers") || f.StartsWith("small")))
        {
            var file = Open(name, GameOf(name)).Fxr;
            var result = new List<string>();
            foreach (var action in file.AllActions())
                foreach (var modifier in action.Properties1.Concat(action.Properties2).SelectMany(p => p.Modifiers))
                {
                    FxCurveOps.SetSeed(modifier, 0, 12345);
                    result.Add(Bytes(file));
                    modifier.Fields.Add(6);
                    result.Add(Bytes(file));
                }
            lines.Add($"{name} {string.Join(' ', result)}");
        }
        Text("modifiers_shared", lines);
    }

    /// <summary>
    /// Each action replaced with what it already has, in files whose records share data. It is still the same record, so
    /// what it shares stays, but not what its properties do.
    /// </summary>
    private void Replacements()
    {
        var lines = new List<string>();
        foreach (var name in _files.Keys.Where(f => f.StartsWith("shared") || f.StartsWith("mixed") || f.StartsWith("unused")))
        {
            var file = Open(name, GameOf(name)).Fxr;
            var (bank, entry) = Bank(file);
            var result = new List<string>();
            // C# has another list then, which no longer shares its numbers
            foreach (var action in file.AllActions().Where(a => a.Section10s.Count == 0))
            {
                new FxReplaceActionAction(bank, entry, action, action).Execute();
                result.Add(Bytes(file));
            }
            if (result.Count > 0)
                lines.Add($"{name} {string.Join(' ', result)}");
        }
        Text("replaced", lines);
    }

    #endregion

    #region Curves

    private void Curves()
    {
        var lines = new List<string>();
        foreach (var game in Games)
            lines.Add($"functions {game} {string.Join(' ', FxCurveOps.Functions(game).Select(f => (int)f))}");
        lines.AddRange(Enum.GetValues<Function>().Select(f => $"keyed {(int)f} {FxCurveOps.IsKeyed(f)}"));

        // One of each kind in full, then many more
        foreach (var function in Enum.GetValues<Function>())
            lines.AddRange(CurveChanges(new Rng((ulong)function), function, FxrValueType.Vector2, $"{(int)function}"));
        Text("curves", lines);

        var hashes = new List<string>();
        foreach (var function in Enum.GetValues<Function>())
            foreach (var type in Enum.GetValues<FxrValueType>())
                for (ulong seed = 0; seed < 12; seed++)
                {
                    var label = $"{(int)function} {(int)type} {seed}";
                    var rng = new Rng(500 + seed * 64 + (ulong)function * 4 + (ulong)type);
                    hashes.Add($"{label} {Hash.Of($"curves-{label}", CurveChanges(rng, function, type, ""))}");
                }
        Text("curves_more", hashes);
    }

    private static List<string> CurveChanges(Rng rng, Function function, FxrValueType type, string prefix)
    {
        var curve = Make.Curve(rng, function, type);
        // C# makes NaN out of a loop without a length
        if (curve.Loop && curve.SequenceDuration == 0)
            curve.Loop = false;
        var isKeyed = FxCurveOps.IsKeyed(function);
        var isComponent = function == Function.ComponentHermite;
        var lines = new List<string> { $"{prefix} curve {ModelText.Curve(curve)}" };
        void Add(string what, FxrCurve result) => lines.Add($"{prefix} {what} {ModelText.Curve(result)}");

        foreach (var to in Enum.GetValues<Function>())
        {
            var from = FxrActionView.Clone(curve);
            // The last key of a loop gets the value of the start, which C# only means for how it is played
            if (isComponent && to != function)
                from.Loop = false;
            Add($"to {(int)to}", FxCurveOps.Convert(from, to));
        }
        foreach (var position in new[] { -1, 0, 0.5f, 1.25f, 100, float.NaN })
            lines.Add($"{prefix} at {ModelText.Bits(position)} {ModelText.Floats(FxCurveOps.Value(curve, position))}");

        var normalized = FxrActionView.Clone(curve);
        FxCurveOps.Normalize(normalized);
        Add("normal", normalized);
        if (normalized.Constant != null)
        {
            normalized.Constant[^1] = 0.5f;
            FxCurveOps.Normalize(normalized);
            Add("normal", normalized);
        }

        for (var i = 0; isKeyed && i < 6; i++)
        {
            var changed = FxrActionView.Clone(curve);
            var component = isComponent ? rng.Below(curve.Components) : 0;
            var position = rng.Below(1000) / 200f;
            FxCurveOps.AddKey(changed, component, position);
            Add($"add {component} {ModelText.Bits(position)}", changed);
            FxCurveOps.Keys(changed, component)[0].Position = rng.Below(1000) / 100f;
            FxCurveOps.SortKeys(changed);
            Add("sort", changed);
            var index = rng.Below(4);
            var isRemoved = FxCurveOps.RemoveKey(changed, component, index);
            Add($"remove {component} {index} {isRemoved}", changed);
        }

        float[] factors = [2, 1, 0, -0.1f];
        Add("editable", FxCurveOps.ToEditable(curve, factors));
        Add("display", FxCurveOps.ToDisplay(curve, factors));
        Add("display", FxCurveOps.ToDisplay(curve, [3]));

        var other = FxrActionView.Clone(curve);
        lines.Add($"{prefix} same {FxrModel.CurveEquals(curve, other)}");
        Edit.Tweak(rng, other);
        lines.Add($"{prefix} same {FxrModel.CurveEquals(curve, other)}");
        // NaN is the same as another one in a list, but not as a position
        other = FxrActionView.Clone(curve);
        curve.Min = [float.NaN];
        other.Min = [float.NaN];
        lines.Add($"{prefix} same {FxrModel.CurveEquals(curve, other)}");
        curve.Duration = other.Duration = float.NaN;
        lines.Add($"{prefix} same {FxrModel.CurveEquals(curve, other)}");
        return lines;
    }

    private void Modifiers()
    {
        var lines = new List<string>();
        foreach (var game in Games)
        {
            var types = FxCurveOps.ModifierTypes(game).ToList();
            lines.Add($"{game} {string.Join(' ', types)}");
            foreach (var type in types)
                foreach (var valueType in Enum.GetValues<FxrValueType>())
                {
                    var rng = new Rng((ulong)type);
                    var modifier = FxCurveOps.CreateModifier(game, type, valueType, new Seeds(rng));
                    lines.Add($"{game} {FxCurveOps.ModifierName(type)} {FxCurveOps.IsRandom(type)} {ModelText.Modifier(modifier)}");
                    if (game != FxrGame.ER)
                        continue;

                    float[] factors = [2, -0.1f, 0];
                    if (FxCurveOps.IsRandom(type))
                    {
                        FxCurveOps.SetRange(modifier, type == FxCurveOps.RandomRange ? 1 : 0, [1, 2.5f, 3, 4, 5], factors);
                        FxCurveOps.SetSeed(modifier, (int)valueType, 77);
                    }
                    else
                        FxCurveOps.SetExternalId(modifier, -10023);
                    lines.Add($"set {ModelText.Modifier(modifier)}");
                    modifier.Fields.RemoveAt(modifier.Fields.Count - 1);
                    lines.Add(string.Join(' ', "get",
                        string.Join('/', FxCurveOps.GetRanges(modifier, factors).Select(ModelText.Floats)),
                        string.Join(',', FxCurveOps.GetSeeds(modifier)), FxCurveOps.GetExternalId(modifier)));
                }
        }
        lines.Add($"unknown {FxCurveOps.ModifierName(7)}");
        Text("modifiers", lines);
    }

    #endregion
}

/// <summary>A value that FXR3 doesn't have.</summary>
internal class OtherValue : IFxValue, IFxTypedValue, IFxCurveValue, IFxListValue
{
    public double[] Numbers { get; init; }
    public int FileType { get; init; } = 1;
    public string TypeName { get; init; }
    public FxValueKind Kind { get; init; } = FxValueKind.Other;
    public bool IsStored { get; init; }
    public string Name => "";
    public int Components => 1;
    public bool IsUnknown => false;
    public string Description => null;
    public string Enum => null;
    public string Resource => null;
    public string TextureType => null;
    public IReadOnlyList<FxEnumMember> EnumMembers => [];
    public string Argument => null;
    public bool IsConverted => false;
    public bool IsColor => false;
    public double[] Get() => Numbers;
    public void Set(double[] display) => throw new NotSupportedException();
    public FxrCurve GetCurve() => null;
    public void SetCurve(FxrCurve curve) => throw new NotSupportedException();
    public float[] DisplayFactors => null;
    public IReadOnlyList<int> ModifierTypes => null;
    public List<int> GetList() => null;
    public void SetList(List<int> values) => throw new NotSupportedException();
}

internal sealed class OtherArgument : OtherValue, IFxArgumentValue
{
    public int ArgumentIndex { get; init; }
    public IReadOnlyList<int> Extra { get; init; }
}

/// <summary>For the generators of the other formats too.</summary>
internal static class ModelFixtures
{
    public static string SchemaPath(Fixtures fixtures, string name) =>
        Path.Join(fixtures.Directory, "../../../../../src/Smithbox.Data/Assets/FXR", name);

    public static T Private<T>(Type type, string method, params object[] arguments) => (T)type
        .GetMethod(method, System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.NonPublic)!
        .Invoke(null, arguments);
}

/// <summary>Random numbers that are the same in the Rust tests (SplitMix64).</summary>
internal sealed class Rng(ulong seed)
{
    private ulong _state = seed;

    public ulong Next()
    {
        _state += 0x9E3779B97F4A7C15;
        var z = _state;
        z = (z ^ z >> 30) * 0xBF58476D1CE4E5B9;
        z = (z ^ z >> 27) * 0x94D049BB133111EB;
        return z ^ z >> 31;
    }

    public int Below(int count) => (int)(Next() >> 33) % count;
}

internal sealed class Seeds(Rng rng) : Random
{
    public override int Next() => rng.Below(int.MaxValue);
}

internal static class Hash
{
    private static readonly string Texts = Environment.GetEnvironmentVariable("FX_MODEL_TEXTS");

    /// <summary>FNV-1a.</summary>
    public static string Of(byte[] data) => $"{data.Aggregate(2166136261u, (hash, b) => (hash ^ b) * 16777619):x8}";

    public static string Of(string label, IEnumerable<string> lines)
    {
        var text = string.Join("\n", lines);
        if (Texts != null)
            File.WriteAllText(Path.Join(Texts, label + ".txt"), text);
        return Of(Encoding.UTF8.GetBytes(text));
    }
}

/// <summary>Random data.</summary>
internal static class Make
{
    public static float Float(Rng rng) => rng.Below(8) switch
    {
        0 => 0,
        1 => 1,
        _ => (rng.Below(20001) - 10000) / 128f
    };

    public static float[] Floats(Rng rng, int count)
    {
        var values = new float[count];
        for (var i = 0; i < count; i++)
            values[i] = Float(rng);
        return values;
    }

    private static List<FxrKeyframe> Keyframes(Rng rng, int components, bool hasTangents)
    {
        var keyframes = new List<FxrKeyframe>();
        var position = 0f;
        for (var count = rng.Below(4) + 1; count > 0; count--)
        {
            keyframes.Add(new FxrKeyframe
            {
                Position = position,
                Value = Floats(rng, components),
                In = hasTangents ? Floats(rng, components) : null,
                Out = hasTangents ? Floats(rng, components) : null
            });
            position += rng.Below(1000) / 300f;
        }
        return keyframes;
    }

    public static FxrCurve Curve(Rng rng, Function function, FxrValueType type)
    {
        var components = (int)type + 1;
        var curve = new FxrCurve { Function = function, ValueType = type };
        switch (function)
        {
            case Function.Zero or Function.One:
                curve.Constant = Enumerable.Repeat(function == Function.Zero ? 0f : 1, components).ToArray();
                break;
            case Function.Constant:
                curve.Constant = Floats(rng, components);
                break;
            case Function.ComponentHermite:
                curve.Loop = rng.Below(4) == 0;
                curve.ComponentKeyframes = new List<FxrKeyframe>[components];
                for (var i = 0; i < components; i++)
                    curve.ComponentKeyframes[i] = Keyframes(rng, 1, true);
                curve.Duration = curve.SequenceDuration + rng.Below(2);
                break;
            default:
                curve.Loop = rng.Below(4) == 0;
                curve.Keyframes = Keyframes(rng, components, function is Function.Bezier or Function.Hermite);
                break;
        }
        return curve;
    }

    public static FxrAction Action(Rng rng, FxrGame game, int type)
    {
        var action = new FxrAction { Type = (short)type };
        // Far more words than any action has
        var words = type == 600 ? 200 : 6;
        for (var i = rng.Below(3) + words; i > 0; i--)
            action.Fields1.Add(rng.Below(2) == 0 ? (uint)rng.Next() : (uint)rng.Below(100));
        for (var i = rng.Below(4); i > 0; i--)
            action.Fields2.Add((uint)rng.Below(1000));
        for (var i = 0; i < 6; i++)
        {
            var functions = FxCurveOps.Functions(game);
            var property = new FxrProperty();
            Curve(rng, functions[rng.Below(functions.Count)], (FxrValueType)rng.Below(4)).EncodeInto(property);
            property.TypeEnumB = rng.Below(2) == 0 ? property.PackTypeEnumB() : 0;
            (i < 4 ? action.Properties1 : action.Properties2).Add(property);
        }
        // Too short to be read
        action.Properties2.Add(new FxrProperty { Function = Function.Linear, ValueType = FxrValueType.Vector3, Fields = { 5, 1 } });
        for (var i = rng.Below(3); i >= 0; i--)
            action.Section10s.Add(Enumerable.Range(0, i).ToList());
        return action;
    }
}

/// <summary>A random change of one of an action's values.</summary>
internal static class Edit
{
    /// <summary>What happened: one letter.</summary>
    public static string Value(Rng rng, IFxAction action, int index, FxrGame game)
    {
        var value = action.Values[index];
        var before = ((IFxSnapshot)action).Snapshot();
        try
        {
            switch (value.Kind)
            {
                case FxValueKind.Curve:
                    var curve = ((IFxCurveValue)value).GetCurve();
                    ((IFxCurveValue)value).SetCurve(Curve(rng, curve, game));
                    return "c";
                case FxValueKind.IntList:
                    var list = ((IFxListValue)value).GetList()?.ToList() ?? [];
                    if (rng.Below(4) != 0)
                        list.Insert(rng.Below(list.Count + 1), rng.Below(1000) - 1);
                    ((IFxListValue)value).SetList(list);
                    return "l";
                default:
                    var numbers = value.Get();
                    for (var i = 0; i < numbers.Length; i++)
                        if (rng.Below(3) != 0)
                            numbers[i] = Number(rng);
                    value.Set(numbers);
                    return "n";
            }
        }
        catch (Exception)
        {
            // Rust leaves the action as it was
            ((IFxSnapshot)action).Restore(before);
            return "-";
        }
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
        _ => (rng.Below(2000001) - 1000000) / 1000.0
    };

    private static FxrCurve Curve(Rng rng, FxrCurve old, FxrGame game)
    {
        var curve = FxrActionView.Clone(old);
        switch (rng.Below(6))
        {
            case 0:
                return curve;
            case 1 or 2:
                Tweak(rng, curve);
                return curve;
            case 3:
                // These can be changed on their own
                if (curve.Min != null)
                    curve.Min[0] = Make.Float(rng);
                return curve;
        }
        List<Function> functions = [Function.Zero, Function.One, .. FxCurveOps.Functions(game)];
        var function = functions[rng.Below(functions.Count)];
        var type = rng.Below(6) == 0 ? (FxrValueType)rng.Below(4) : old.ValueType;
        return Make.Curve(rng, function, type);
    }

    /// <summary>Changes one number.</summary>
    public static void Tweak(Rng rng, FxrCurve curve)
    {
        var keys = curve.Keyframes;
        if (curve.ComponentKeyframes != null)
            keys = curve.ComponentKeyframes[rng.Below(curve.ComponentKeyframes.Length)];
        else if (curve.Constant != null)
        {
            curve.Constant[rng.Below(curve.Constant.Length)] = Make.Float(rng);
            FxCurveOps.Normalize(curve);
            return;
        }
        if (keys.Count == 0)
            return;
        var key = keys[rng.Below(keys.Count)];
        var list = rng.Below(4) switch { 0 => null, 1 => key.Value, 2 => key.In, _ => key.Out };
        if (list == null)
            key.Position += 0.25f;
        else
            list[rng.Below(list.Length)] = Make.Float(rng);
    }
}

/// <summary>The model as lines of text, with all that the interfaces tell. The Rust tests write the same.</summary>
internal static class ModelText
{
    public static List<string> Effect(IFxEffect effect)
    {
        var lines = new List<string> { $"effect {effect.Format} {effect.Id}" };
        lines.AddRange(effect.States.SelectMany(State));
        if (effect.Root != null)
            lines.AddRange(Node(effect.Root));
        return lines;
    }

    private static IEnumerable<string> State(IFxState state) =>
    [
        $"state {state.Index}",
        .. state.Transitions.Select(t => $"exit {t.TargetState} {Expression(t.Condition)}"),
        .. state.Actions.SelectMany(Action)
    ];

    private static string Expression(IFxExpression e) =>
        $"{e.Kind}[{e.Operator ?? "-"} {(e.Value is { } value ? Bits(value) : "-")} {e.Index}{string.Concat(e.Operands.Select(o => " " + Expression(o)))}]";

    private static IEnumerable<string> Node(IFxNode node)
    {
        var configured = node as IFxConfigured;
        yield return string.Join(' ', "node", node.Kind, node.TypeId, (node as IFxProxy)?.TargetEffect.ToString() ?? "-",
            configured?.StateConfigMap is { } map ? $"[{string.Join(',', map)}]" : "-", node.Children.Count);
        foreach (var line in node.Actions.SelectMany(Action))
            yield return line;
        foreach (var config in configured?.Configs ?? [])
        {
            var slots = config.SlotTypes == null ? "-" : $"[{string.Join('/', config.SlotTypes.Select(s => string.Join(',', s)))}]";
            yield return $"config {config.Kind} {config.TypeId} {slots}";
            foreach (var line in config.Actions.SelectMany(Action))
                yield return line;
        }
        foreach (var line in node.Children.SelectMany(Node))
            yield return line;
    }

    public static IEnumerable<string> Action(IFxAction action)
    {
        yield return string.Join('|', $"action {action.TypeId}", action.Name ?? "-", action.Slot ?? "-", Flag(action.IsAppearance, 'a') +
            Flag(action.HasLayout, 'l') + Flag(action.IsTyped, 't'), action.Calls.Count, action.Description ?? "-");
        foreach (var value in action.Values)
            yield return Value(value);
    }

    private static string Flag(bool value, char flag) => value ? flag.ToString() : "";

    private static string Value(IFxValue v)
    {
        var flags = Flag(v.IsUnknown, 'u') + Flag(v.IsStored, 's') + Flag(v.IsConverted, 'c') + Flag(v.IsColor, 'k');
        var members = string.Join(',', v.EnumMembers.Select(m => $"{m.Name}={m.Value}={m.Description ?? "-"}"));
        return string.Join('|', $"  {v.Name}", v.Kind, v.Components, flags, Content(v), v.Resource ?? "-", v.TextureType ?? "-",
            v.Argument ?? "-", v.Enum ?? "-", members, v.Description ?? "-");
    }

    private static string Content(IFxValue v)
    {
        try
        {
            return v.Kind switch
            {
                FxValueKind.Curve when v is IFxCurveValue c =>
                    $"{Curve(c.GetCurve())} factors={Floats(c.DisplayFactors)} modifiers={string.Join(',', c.ModifierTypes)}",
                FxValueKind.IntList when v is IFxListValue l => l.GetList() is { } list ? $"[{string.Join(',', list)}]" : "none",
                // C# makes a float of an int, which rounds it from 2^24 on
                FxValueKind.Int => string.Join(',', v.Get().Select(n => Bits((float)n))),
                _ => string.Join(',', v.Get().Select(Bits))
            };
        }
        catch (Exception)
        {
            return "unreadable";
        }
    }

    public static string Curve(FxrCurve c)
    {
        var components = c.ComponentKeyframes == null ? "-" : string.Join(' ', c.ComponentKeyframes.Select(Keys));
        return $"{(int)c.Function}.{(int)c.ValueType}{(c.Loop ? "loop" : "")} {Floats(c.Constant)} {Keys(c.Keyframes)} " +
            $"{components} {Bits(c.Duration)} {Floats(c.Min)} {Floats(c.Max)}";
    }

    private static string Keys(List<FxrKeyframe> keys) =>
        $"[{string.Join(' ', keys.Select(k => $"{Bits(k.Position)}:{Floats(k.Value)}:{Floats(k.In)}:{Floats(k.Out)}"))}]";

    public static string Modifier(FxrModifier m) =>
        $"{m.TypeEnumA:x} {m.TypeEnumB} {string.Join(',', m.Fields)}" + string.Concat(m.Properties.Select(p =>
            $" ({(int)p.Function}.{(int)p.ValueType} {p.TypeEnumB} {string.Join(',', p.Fields.Select(f => f.ToString("x")))})"));

    public static string Floats(float[] values) => values == null ? "-" : string.Join(',', values.Select(Bits));

    public static string Bits(float value) => float.IsNaN(value) ? "nan" : $"{BitConverter.SingleToUInt32Bits(value):x}";

    private static string Bits(double value) => double.IsNaN(value) ? "nan" : $"{BitConverter.DoubleToUInt64Bits(value):x}";
}

/// <summary>
/// The texts of the comparison, without what Rust has different on purpose: the keyframes of ComponentHermite, and
/// numbers that C# rounds: raw words to nine digits, and ints to a float. The texts of errors aren't the same either.
/// </summary>
internal static class CompareText
{
    public static List<string> Flatten(IFxEffect effect) =>
        FxModelCompare.Flatten(effect).Select(line => $"{line.Key} = {Common(line.Value)}").ToList();

    public static List<string> Diff(IFxEffect a, IFxEffect b) => FxModelCompare.Diff(a, b)
        .Select(d => (d.Key, A: Common(d.A), B: Common(d.B)))
        .Where(d => d.A != d.B)
        .Select(d => $"{d.Key} = {d.A ?? "-"} -> {d.B ?? "-"}").ToList();

    private static string Common(string text)
    {
        if (text == null)
            return null;
        if (text.StartsWith("ComponentHermite"))
            return "ComponentHermite";
        if (text.StartsWith("(unreadable"))
            return "(unreadable)";
        return double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var number) && Math.Abs(number) >= 1 << 24
            ? "(big)" : text;
    }
}
