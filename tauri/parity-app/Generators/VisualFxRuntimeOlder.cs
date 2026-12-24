using System.Numerics;
using System.IO.Compression;
using System.Text;
using Smithbox.Parity.VisualFxModel;
using Smithbox.Parity.VisualFxModelDlse;
using Smithbox.Parity.VisualFxModelFxr1;
using SoulsFormats;
using StudioCore.Editors.FxEditor;
using StudioCore.Editors.FxEditor.Model;
using static SoulsFormats.FFXDLSE;

namespace Smithbox.Parity;

/// <summary>
/// The definitions that previews of the older effects (DES, DS2, DS1, BB) are made from.
///
/// The effects are made here, with the schema: each template, emitter, movement and appearance of a game, with every
/// number of values that it has, and random values of the types that the schema found there. The definition of each node
/// is written as a line, which the Rust test writes too. Some small effects with random conditions are also run.
/// </summary>
public sealed class VisualFxRuntimeOlder : IFixtureGenerator
{
    public string Crate => "sb-fxmodel";

    private const string Folder = "fx_runtime_older/";

    public void Generate(Fixtures fixtures)
    {
        var schema = FfxSchema.Load(ModelFixtures.SchemaPath(fixtures, "ffx_schema.json"));
        var lines = new List<string>();
        void Add(FfxGame game, string kind, byte[] bytes)
        {
            var name = $"{game}-{kind}";
            fixtures.Bytes($"{Folder}{name}.bin.gz", Packed(bytes));
            IFxEffect effect = OlderEffect.IsDlse(game) ? FfxModel.Adapt(FFXDLSE.Read(bytes), schema, game) : Fxr1Model.Adapt(FXR1.Read(bytes), schema, game);
            var def = FfxEffectDefBuilder.Build(effect, schema, game);
            var unmapped = def.Unmapped.Select(p => $"{p.Value} {p.Key}");
            lines.Add($"{{\"name\":\"{name}\",\"game\":\"{game}\",\"id\":{def.Id},\"unmapped\":{Strings(unmapped)},\n\"nodes\":[\n{string.Join(",\n", Nodes(def).Select(Text))}\n],\n\"run\":{(kind.StartsWith("all") || Nodes(def).Count() > 400 || !IsSmall(def.Root) ? "null" : Text(Run(def)))}}}");
        }

        foreach (var game in Enum.GetValues<FfxGame>())
        {
            ulong seed = (ulong)game * 100 + 40000;
            // The actions of DS2S are those of DS2
            if (game != FfxGame.DS2S)
                Add(game, "all", new OlderEffect(new Rng(seed), game, schema).All());
            Add(game, "conditions", new OlderEffect(new Rng(seed + 5), game, schema).Conditions());
            for (int i = 0; i < 3; i++)
                Add(game, $"states{i}", new OlderEffect(new Rng(seed + 50 + (ulong)i), game, schema).States(!OlderEffect.IsDlse(game) && i % 3 == 2));
        }
        fixtures.Bytes(Folder + "expected.json.gz", Packed(Encoding.UTF8.GetBytes("[\n" + string.Join(",\n", lines) + "\n]\n")));
    }

    private static byte[] Packed(byte[] bytes)
    {
        using var stream = new MemoryStream();
        using (var gzip = new GZipStream(stream, CompressionLevel.SmallestSize))
            gzip.Write(bytes);
        return stream.ToArray();
    }

    private static string Text(string text) => System.Text.Json.JsonSerializer.Serialize(text, new System.Text.Json.JsonSerializerOptions { Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
    private static string Strings(IEnumerable<string> texts) => "[" + string.Join(",", texts.Select(Text)) + "]";

    /// <summary>Whether no node emits very many at once, for which C# takes minutes.</summary>
    private static bool IsSmall(FxNodeDef node)
    {
        static bool Few(FxValue value) => value == null || (value.IsConstant ? value.Curve.Constant : value.Curve.Keyframes.SelectMany(k => k.Value.Concat(k.In ?? []).Concat(k.Out ?? []))).All(v => MathF.Abs(v) < 200);
        return node.Configs.All(c => Few(c.PerEmission) && Few(c.TotalEmissions) && c.Appearances.All(a => a.GpuParticles is not { PerEmission: > 200 })) && node.Children.All(IsSmall) && (node.ProxyDef == null || IsSmall(node.ProxyDef.Root));
    }

    /// <summary>The state and what is there after each tenth of a second, with how often it stays so.</summary>
    private static string Run(FxEffectDef def)
    {
        var context = new FxRuntimeContext { External = id => id % 5, CameraPosition = new Vector3(3, 4, 0) };
        var effect = new FxEffectInstance(def, context, 7);
        var steps = new List<(int Count, string Text)>();
        for (int i = 0; i < 300 && !effect.Finished; i++)
        {
            effect.Update(0.1f);
            var text = $"{effect.State} {context.NodeCount} {context.ParticleCount}";
            if (steps.Count > 0 && steps[^1].Text == text)
                steps[^1] = (steps[^1].Count + 1, text);
            else
                steps.Add((1, text));
        }
        return string.Join(", ", steps.Select(s => $"{s.Count}x {s.Text}")) + (effect.Finished ? " end" : "");
    }

    #region Text

    private static uint BitsOf(float v) => v == 0 ? 0 : float.IsNaN(v) ? 1 : BitConverter.SingleToUInt32Bits(v);

    private static string Number(float v) => v == MathF.Truncate(v) && MathF.Abs(v) < 1e6f ? ((int)v).ToString() : $"x{BitsOf(v):X8}";

    /// <summary>The numbers that aren't 0, with their places.</summary>
    private static string Numbers(IEnumerable<float> numbers) =>
        string.Join(' ', numbers.Select((v, i) => (v, i)).Where(p => BitsOf(p.v) != 0).Select(p => $"{p.i}={Number(p.v)}"));

    private static string Values(IEnumerable<FxValue> values) =>
        string.Join(' ', values.Select((v, i) => (v, i)).Where(p => p.v != null).Select(p => $"{p.i}:{Value(p.v)}"));

    private static string Value(FxValue value)
    {
        var curve = value.Curve;
        bool isConstant = curve.Function <= FxrPropertyFunction.Constant;
        var numbers = isConstant ? curve.Constant : curve.Keyframes.SelectMany(k => k.Value.Prepend(k.Position).Concat(k.In ?? []).Concat(k.Out ?? []));
        if (isConstant && curve.Constant.Length == 1)
            return $"{(int)value.Argument}({Number(curve.Constant[0])})";
        var hash = numbers.Select(BitsOf).Aggregate(2166136261u, (h, v) => (h ^ v) * 16777619);
        return $"{(int)value.Argument}{(isConstant ? "C" : curve.Function.ToString()[..1])}{(curve.Loop ? "L" : "")}{curve.Components}#{hash:X8}";
    }

    private sealed class Row : List<float>
    {
        public Row Add(params float[] values) { AddRange(values); return this; }
        public Row Add(Vector3 v) => Add(v.X, v.Y, v.Z);
        public Row Add(Vector4 v) => Add(v.X, v.Y, v.Z, v.W);
    }

    private static float B(bool value) => value ? 1 : 0;

    private static IEnumerable<string> Nodes(FxEffectDef effect)
    {
        IEnumerable<string> Walk(FxNodeDef node, int depth)
        {
            var map = node.StateMap == null ? "" : $" [{string.Join(' ', node.StateMap)}]";
            var proxy = node.ProxyDef != null ? $" part {node.ProxyDef.Id}" : node.ProxyEffectId != -1 ? $" plays {node.ProxyEffectId}" : "";
            yield return $"{depth} {node.Kind}{map}{proxy}{string.Concat(node.Configs.Select(Config))}";
            foreach (var line in node.Children.SelectMany(c => Walk(c, depth + 1)).Concat(node.ProxyDef == null ? [] : Walk(node.ProxyDef.Root, depth + 1)))
                yield return line;
        }
        return Walk(effect.Root, 0);
    }

    private static string Config(FxConfigDef c)
    {
        var numbers = new Row().Add(c.Delay, c.Attachment).Add(c.Offset).Add(c.Rotation).Add(c.OffsetVariance).Add(c.RotationVariance)
            .Add((int)c.NodeMove, (int)c.Emitter, (int)c.Shape, c.Direction, B(c.EmitInside), B(c.CylinderYAxis), (int)c.Spread, c.ParticleAttachment, B(c.UniformScale), (int)c.ParticleMove,
                B(c.ParticleFollowRotation), (int)c.NodeForceMove, (int)c.ParticleForceMove, (int)c.Termination)
            .Add((c.LodThresholds ?? []).Select(v => (float)v).ToArray());
        FxValue[] values =
        [
            c.Duration, c.EmissionTime, c.Interval, c.PerEmission, c.TotalEmissions, c.MaxConcurrent, c.Threshold,
            c.NodeSpeedZ, c.NodeSpeedMultiplierZ, c.NodeAccelerationZ, c.NodeAccelerationMultiplierZ, c.NodeAccelerationY, c.NodeTranslation, .. c.NodeSpin ?? new FxValue[6],
            c.ShapeRadius, c.ShapeSizeX, c.ShapeSizeY, c.ShapeSizeZ, c.ShapeHeight, c.ShapeDistribution, c.SpreadAngle, c.SpreadAngleX, c.SpreadAngleY, c.SpreadDistribution,
            c.ParticleDuration, c.ParticleSpeed, c.ParticleScaleX, c.ParticleScaleY, c.ParticleScaleZ, c.ParticleColor,
            c.ParticleGravity, c.ParticleMoveSpeed, c.ParticleMoveSpeedMultiplier, c.ParticleAcceleration, c.ParticleAccelerationMultiplier, c.ParticleFollowFactor,
            c.NodeForceValue, c.NodeForceMultiplier, c.ParticleForceValue, c.ParticleForceMultiplier, c.FadeDuration
        ];
        return $" | {Numbers(numbers)} / {Values(values)}{string.Concat(c.Appearances.Select(Appearance))}";
    }

    private static string Appearance(FxAppearanceDef a)
    {
        var (kind, numbers, values) = Look(a);
        return $" | {a.Name}{(a.IsParticle ? "" : "!")} {kind} {Numbers(numbers)} / {Values(values)}";
    }

    private static (string, Row, FxValue[]) Look(FxAppearanceDef a)
    {
        if (a.Billboard is { } b)
            return ("Billboard", new Row().Add((int)b.Kind, b.Texture, b.Layer2, b.Layer3, b.BlendMode, b.Orientation, b.Columns, b.TotalFrames, B(b.InterpolateFrames), B(b.DepthBlend),
                    B(b.UniformScale), B(b.ScaleBeforeRotation), B(b.PremultiplyAlpha), b.LayerOpacityMode, B(b.Octagonal), b.ScaleVariationX, b.ScaleVariationY, b.MinFadeDistance, b.MinDistance,
                    b.MaxFadeDistance, b.MaxDistance, b.MinDistanceThreshold, b.MaxDistanceThreshold, b.DistortionMode, b.DistortionShape, b.Iterations),
                [b.Width, b.Height, b.Size, b.OffsetX, b.OffsetY, b.OffsetZ, b.Color1, b.Color2, b.Color3, b.RgbMultiplier, b.AlphaMultiplier, b.AlphaThreshold, b.AlphaFadeThreshold,
                    b.RotationX, b.RotationY, b.RotationZ, .. b.AngularSpeed ?? new FxValue[6], b.FrameIndex, b.FrameIndexOffset, b.DepthOffset, b.Intensity, b.Radius, b.StirSpeed, b.BlurRadius,
                    .. new[] { b.LayerColor, b.LayerSpeedU, b.LayerSpeedV, b.LayerOffsetU, b.LayerOffsetV, b.LayerScaleU, b.LayerScaleV }.SelectMany(l => l)]);
        if (a.Tracer is { } t)
            return ("Tracer", new Row().Add(t.Texture, t.BlendMode, t.Orientation, t.Columns, t.TotalFrames, t.ConcurrentSegments, t.SegmentInterval, t.SegmentDuration, t.FadeOutTime, B(t.AttachedUV),
                    B(t.PremultiplyAlpha)),
                [t.Width, t.WidthMultiplier, t.StartFade, t.EndFade, t.Color1, t.Color2, t.Color3, t.Rgb, t.Alpha, t.AlphaThreshold, t.AlphaFadeThreshold, t.FrameIndex, t.FrameIndexOffset,
                    t.TextureFraction, t.SpeedU, t.VarianceV]);
        if (a.Line is { } l)
            return ("Line", new Row().Add(B(l.Quad), l.BlendMode),
                [l.Length, l.LengthMultiplier, l.Width, l.WidthMultiplier, l.Color1, l.Color2, l.Color3, l.StartColor, l.EndColor, l.Rgb, l.Alpha, l.AlphaThreshold]);
        if (a.Model is { } m)
            return ("Model", new Row().Add(m.Model, m.Orientation, B(m.UniformScale), m.VariationX, m.VariationY, m.VariationZ, m.BlendModeValue, m.Columns, m.TotalFrames, m.Anibnd, m.Animation,
                    B(m.LoopAnimation), m.AnimationSpeed, B(m.IsEffectColoured)),
                [m.SizeX, m.SizeY, m.SizeZ, m.RotationX, m.RotationY, m.RotationZ, m.Color1, m.Color2, m.Color3, m.Rgb, m.Alpha, .. m.AngularSpeed ?? new FxValue[6], m.BlendMode, m.OffsetU, m.OffsetV,
                    m.SpeedU, m.SpeedV, m.SpeedMultiplierU, m.SpeedMultiplierV, m.FrameIndex, m.FrameIndexOffset]);
        if (a.Light is { } i)
            return ("Light", new Row().Add(B(i.Spot)), [i.Diffuse, i.DiffuseMultiplier, i.Radius, i.Far, i.RadiusX, i.RadiusY]);
        if (a.LightShaft is { } s)
            return ("LightShaft", new Row().Add(s.Texture, s.BlendMode, s.Layers, s.Spread, s.Weight), [s.Width, s.Height, s.Color1, s.Color2, s.Color3]);
        if (a.GpuParticles is { } g)
            return ("GpuParticles", new Row().Add(B(g.Spark), g.Shape).Add(g.EmitterSize).Add(g.EmitterRotation)
                    .Add(g.Distribution, g.PerEmission, g.PerEmissionMin, g.PerEmissionMax, g.IntervalMin, g.IntervalMax, B(g.LimitEmissions), g.LimitEmissions ? g.EmissionLimit : 0, g.Duration)
                    .Add(g.Offset).Add(g.OffsetMin).Add(g.OffsetMax).Add(g.Speed).Add(g.SpeedMin).Add(g.SpeedMax).Add(g.AccelerationMin).Add(g.AccelerationMax)
                    .Add(g.AngularAccelerationMin).Add(g.AngularAccelerationMax)
                    .Add(B(g.RotationRanges), g.RotationMinZ, g.RotationMaxZ, g.AngularSpeedMinZ, g.AngularSpeedMaxZ, B(g.UniformScale))
                    .Add(g.SizeX, g.SizeXMin, g.SizeXMax, g.GrowthStaticX, g.GrowthXMin, g.GrowthXMax, g.GrowthAccelXMin, g.GrowthAccelXMax)
                    .Add(g.SizeY, g.SizeYMin, g.SizeYMax, g.GrowthStaticY, g.GrowthYMin, g.GrowthYMax, g.GrowthAccelYMin, g.GrowthAccelYMax, g.SizeMultiplier)
                    .Add(g.ColorMin).Add(g.ColorMax)
                    .Add(g.RgbMultiplier, g.AlphaMultiplier, g.Desaturate, B(g.RandomTurns), g.TurnIntervalMax, g.Texture, g.BlendMode, g.Columns, g.TotalFrames, g.MaxFrameIndex, B(g.RandomFrame),
                        B(g.Trace), g.TraceLength),
                [g.AccelerationX, g.AccelerationY, g.AccelerationZ, g.Gravity, g.FollowFactor, g.AngularAccelerationZ, g.GrowthRateX, g.GrowthRateY, g.Color, g.RandomTurnAngle, g.SparkLength, g.SparkWidth]);
        return ("None", new Row(), []);
    }

    #endregion
}

/// <summary>Makes effects of an older game. A value is a Param or an FXNode.</summary>
internal sealed class OlderEffect(Rng rng, FfxGame game, FfxSchema schema)
{
    public static bool IsDlse(FfxGame game) => game is FfxGame.DES or FfxGame.DS2 or FfxGame.DS2S;

    private static readonly Dictionary<int, Type> Records = Fxr1Make.Subclasses(typeof(FXR1.FXActionData))
        .Select(t => (((FXR1.FXActionData)Activator.CreateInstance(t)).Type, t)).DistinctBy(p => p.Type).ToDictionary(p => p.Type, p => p.t);

    private readonly StreamFormat _format = game == FfxGame.DES ? StreamFormat.DES : StreamFormat.DS2;
    private readonly Fxr1Make _nodes = IsDlse(game) ? null : new Fxr1Make(rng, game, schema, false);

    private T Any<T>(IReadOnlyList<T> items) => items[rng.Below(items.Count)];

    private FfxActionDef[] Actions(params string[] categories) =>
        schema.Actions.Values.Where(a => a.Games.ContainsKey(game) && categories.Contains(a.Category ?? "")).ToArray();

    private FfxActionDef[] Templates(Func<string[], bool> has) =>
        schema.NodeTypes.Values.Where(t => t.Games.TryGetValue(game, out var l) && has(l.Params.Select(p => p.Name).ToArray())).ToArray();

    // ---- Values ----

    private object Plain(int type) => IsDlse(game) ? DlseMake.Param(rng, _format, type, 3) : _nodes.Node(type, 4);

    private object Call(bool isEffect, int id, List<object> values, FXR1.FXActionData record = null)
    {
        if (!IsDlse(game))
        {
            var container = new FXR1.FXContainer { FXNodes = values.Cast<FXR1.FXNode>().ToList(), ActionData = record };
            return isEffect ? new FXR1.FXNode.EffectCallNode { EffectID = id, Container = container } : new FXR1.FXNode.ActionCallNode { ActionType = id, Container = container };
        }
        var list = new ParamList { Params = values.Cast<Param>().ToList() };
        Param call = isEffect ? new Param37 { EffectID = id, ParamList = list } : new Param38 { ActionID = id, ParamList = list };
        call.FileType = (game == FfxGame.DES ? 31 : 37) + (isEffect ? 0 : 1);
        if (game == FfxGame.DES)
            (list.ClassVersion, call.ClassVersion) = (1, 1);
        return call;
    }

    private static bool IsCall(FfxGame game, int type) => type is 37 or 38 && game != FfxGame.DES || type is 31 or 32 && game == FfxGame.DES;

    /// <summary>A value for a place in a layout, of a type that was found there.</summary>
    private object Value(FfxParamDef def, int depth)
    {
        if (def.Types.Length == 0)
            return Plain(1);
        int type = Any(def.Types);
        if (!IsCall(game, type))
            return Plain(type);
        bool isEffect = type is 37 or 31;
        if (isEffect)
            return depth > 2 || rng.Below(2) == 0 ? Call(true, rng.Below(3) * 50, []) : Template(Any(Templates(_ => true)), depth + 1);
        return rng.Below(4) == 0 ? Call(false, 0, []) : Action(Any(Actions("NodeMovement", "NodeTransform", "NodeAudio", "Children")), null, depth + 1);
    }

    /// <summary>With as many values as it has somewhere.</summary>
    private object Action(FfxActionDef def, int? count, int depth)
    {
        var layout = def.Games[game];
        int n = count ?? Any(layout.ParamCounts);
        if (depth > 3 && def.Category == "Children")
            n = Math.Min(n, 1);
        FXR1.FXActionData record = null;
        if (game is FfxGame.DS1 or FfxGame.DS1R && Records.TryGetValue(def.Id, out var type) && rng.Below(12) > 0)
        {
            // Constants are common
            FXR1.FXField Field(Type _) => Fxr1Make.Field(rng, rng.Below(3) == 0 ? Array.IndexOf(Fxr1Make.FieldTypes, typeof(FXR1.FXField.ConstFloat)) : rng.Below(Fxr1Make.FieldTypes.Length));
            record = (FXR1.FXActionData)Fxr1Make.Fill(type, Field, () => rng.Below(3) == 0 ? OlderMake.Int(rng) : rng.Below(200));
            record.Resources = [];
        }
        var slots = layout.ForCount(n).Params;
        return Call(false, def.Id, Enumerable.Range(0, n).Select(i => i < slots.Count ? Value(slots[i], depth) : Plain(1)).ToList(), record);
    }

    private object Template(FfxActionDef def, int depth, Dictionary<string, object> calls = null)
    {
        var layout = def.Games[game];
        int n = calls == null ? Any(layout.ParamCounts) : layout.ParamCounts.Max();
        var slots = layout.ForCount(n).Params;
        object Slot(FfxParamDef slot) => calls != null && calls.TryGetValue(slot.Name, out var call) ? call : slot.Name switch
        {
            "emitter" => Action(Any(Actions("Emitter")), null, depth),
            "movement" => Action(Any(Actions("Movement")), null, depth),
            "appearance" => Action(Any(Actions("Appearance", "DrawEntity", "Force")), null, depth),
            _ => Value(slot, depth)
        };
        return Call(true, def.Id, slots.Take(n).Select(Slot).ToList());
    }

    // ---- Conditions ----

    private sealed record Condition(string Kind, int Value, Condition[] Parts);

    private static Evaluatable Evaluator(Condition c)
    {
        T Two<T>() where T : EvaluatableBinary, new() => new() { Left = Evaluator(c.Parts[0]), Right = Evaluator(c.Parts[1]) };
        return c.Kind switch
        {
            "number" => new EvaluatableConstant { Value = c.Value },
            "time" => new EvaluatableCurrentTick(),
            "total" => new EvaluatableTotalTick(),
            "distance" => new EvaluatableDistanceFromCamera(),
            "child" => new EvaluatableChildExists(),
            "parent" => new EvaluatableParentExists(),
            "stopped" => new EvaluatableEmittersStopped(),
            "a" => new Evaluatable2(),
            "b" => new Evaluatable3(),
            "!" => new EvaluatableNot { Operand = Evaluator(c.Parts[0]) },
            ">=" => Two<EvaluatableGE>(),
            ">" => Two<EvaluatableGT>(),
            "<=" => Two<EvaluatableLE>(),
            "<" => Two<EvaluatableLT>(),
            "==" => Two<EvaluatableEQ>(),
            "!=" => Two<EvaluatableNE>(),
            "&&" => Two<EvaluatableAnd>(),
            "||" => Two<EvaluatableOr>(),
            _ => throw new NotSupportedException(c.Kind)
        };
    }

    private static FXR1.FXNode EvaluatorNode(Condition c)
    {
        FXR1.FXNode Part(int i) => EvaluatorNode(c.Parts[i]);
        return c.Kind switch
        {
            "number" => new FXR1.FXNode.IntNode111 { Value = c.Value },
            "time" => new FXR1.FXNode.EmptyNode112(),
            "total" => new FXR1.FXNode.EmptyNode113(),
            "distance" => new FXR1.FXNode.EmptyNode131(),
            "child" => new FXR1.FXNode.EmptyNode129(),
            "parent" => new FXR1.FXNode.EmptyNode130(),
            "stopped" => new FXR1.FXNode.EmptyNode132(),
            "a" => new FXR1.FXNode.UnkIndexedValueNode114(),
            "b" => new FXR1.FXNode.UnkIndexedValueNode115(),
            "!" => new FXR1.FXNode.NodeNode128 { Node = Part(0) },
            ">=" => new FXR1.FXNode.Node2Node120 { Node1 = Part(0), Node2 = Part(1) },
            ">" => new FXR1.FXNode.Node2Node121 { Node1 = Part(0), Node2 = Part(1) },
            "<=" => new FXR1.FXNode.Node2Node122 { Node1 = Part(0), Node2 = Part(1) },
            "<" => new FXR1.FXNode.Node2Node123 { Node1 = Part(0), Node2 = Part(1) },
            "==" => new FXR1.FXNode.Node2Node124 { Node1 = Part(0), Node2 = Part(1) },
            "!=" => new FXR1.FXNode.Node2Node125 { Node1 = Part(0), Node2 = Part(1) },
            "&&" => new FXR1.FXNode.Node2Node126 { Node1 = Part(0), Node2 = Part(1) },
            "||" => new FXR1.FXNode.Node2Node127 { Node1 = Part(0), Node2 = Part(1) },
            "136" => new FXR1.FXNode.EmptyNode136(),
            "137" => new FXR1.FXNode.FXNode137 { Unk1 = 1, Unk2 = 1, Unk3 = 1 },
            "138" => new FXR1.FXNode.FXNode138 { Unk1 = 1 },
            "139" => new FXR1.FXNode.FXNode139 { Unk1 = 1 },
            "140" => new FXR1.FXNode.FXNode140 { Unk1 = 1, Unk2 = 1 },
            _ => throw new NotSupportedException(c.Kind)
        };
    }

    // ---- Files ----

    /// <summary>A node for each template and action of the game, and some that there aren't.</summary>
    public byte[] All()
    {
        var nodes = Templates(_ => true).SelectMany(t => t.Games[game].ParamCounts.Select(_ => Template(t, 2))).ToList();
        // BB has up to ten for an action
        static IEnumerable<int> Some(int[] counts) => counts.Length < 4 ? counts : [counts[0], counts[counts.Length / 2], counts[^1]];
        void Each(string slot, params string[] categories)
        {
            var templates = Templates(names => names.Contains(slot));
            foreach (var def in Actions(categories))
                foreach (int count in Some(def.Games[game].ParamCounts))
                    nodes.Add(Template(Any(templates), 3, new() { [slot] = Action(def, count, 3) }));
        }
        Each("emitter", "Emitter");
        Each("movement", "Movement");
        Each("appearance", "Appearance", "DrawEntity", "Force");
        Each("appearance", "NodeAudio");
        Each("movement", "NodeTransform");
        Each("emitter", "NodeAudio");
        nodes.Add(Call(true, 123456, []));
        nodes.Add(Call(true, -3, []));
        nodes.Add(Call(true, 123457, [Plain(1), Action(Any(Actions("NodeTransform")), null, 2)]));

        // Not all are listed directly
        var half = nodes.Count / 2;
        var lists = Actions("Children");
        var states = new List<List<(int, List<object>)>>
        {
            new() { (lists[0].Id, nodes.Take(half).ToList()) },
            new() { (0, []), (8, [Plain(1), Call(false, lists[1].Id, [.. nodes.Skip(half)])]) },
            new() { (5, []) }
        };
        return File(states, _ => [], false);
    }

    /// <summary>
    /// A state for each condition, which leads to the next one when it holds, or after a second. So the time that each
    /// takes shows whether it holds.
    /// </summary>
    public byte[] Conditions()
    {
        Condition Of(string kind, params Condition[] parts) => new(kind, 0, parts);
        Condition Number(int value) => new("number", value, []);
        Condition time = Of("time"), total = Of("total"), distance = Of("distance"), child = Of("child"), parent = Of("parent");
        List<Condition> conditions =
        [
            Of(">=", time, Number(1)), Of(">", total, Number(2)), Of("<=", time, Number(0)), Of("<", distance, Number(6)), Of(">", distance, Number(6)), Of("==", distance, Number(5)),
            Of("!=", distance, Number(5)), Of("!=", distance, Number(4)), child, Of("!", child), Of("stopped"), Of("!", Of("stopped")), parent, Of("!", parent), Of("a"), Of(">=", Of("b"), Number(0)),
            Of("&&", parent, Number(0)), Of("&&", parent, Number(-3)), Of("||", Number(0), parent), Of("||", Number(0), Of("a")), Number(0), Number(7), Of("<", time, total)
        ];
        if (!IsDlse(game))
            conditions.AddRange(new[] { "136", "137", "138", "139", "140" }.Select(kind => new Condition(kind, 1, [])));
        var templates = Templates(names => names.Contains("duration"));
        // Nodes that emit a few at once and stop after half a second
        object Node() => Template(Any(templates), 4, new()
        {
            ["duration"] = Tick(0.5f), ["delay"] = Tick(0), ["emissionTime"] = Tick(0.2f), ["emissionInterval"] = Tick(0.1f), ["perEmission"] = Tick(2), ["emissionCount"] = Tick(3),
            ["movement"] = Call(false, 0, [])
        });
        var states = conditions.Select(_ => new List<(int, List<object>)> { (Actions("Children")[0].Id, [Node(), Node()]) }).ToList();
        states.Add([(5, [])]);
        return File(states, i => i < conditions.Count ? [(i + 1, conditions[i]), (i + 1, Of(">=", time, Number(1)))] : [], false);
    }

    private object Tick(float seconds)
    {
        if (!IsDlse(game))
            return new FXR1.FXNode.TickNode { Tick = seconds };
        var param = new Param70 { Tick = seconds, FileType = DlseMake.Types(_format).First(t => FfxStructure.BodyClass(t, _format) == 70) };
        if (game == FfxGame.DES)
            param.ClassVersion = 1;
        return param;
    }

    /// <summary>With some nodes and random conditions, perhaps in several roots.</summary>
    public byte[] States(bool hasRoots)
    {
        var lists = Actions("Children");
        List<List<(int, List<object>)>> Some() => Enumerable.Range(0, 2 + rng.Below(3)).Select(i => i > 0 && rng.Below(4) == 0
            ? new List<(int, List<object>)> { (5, []) }
            : [(Any(lists).Id, Enumerable.Range(0, 1 + rng.Below(2)).Select(_ => Template(Any(Templates(names => names.Contains("duration"))), 3)).ToList())]).ToList();
        var states = Some();
        int[] exits = states.Select(s => s[0].Item1 == 5 ? 0 : rng.Below(4)).ToArray();
        return File(states, i => Enumerable.Range(0, exits[i]).Select(_ => (rng.Below(states.Count + 1) - 1, (Condition)null)).ToList(), hasRoots);
    }

    private byte[] File(List<List<(int Id, List<object> Values)>> states, Func<int, List<(int Target, Condition Condition)>> exits, bool hasRoots)
    {
        // Without a condition, it is a random one
        if (IsDlse(game))
        {
            ParamList List(List<object> values)
            {
                var list = new ParamList { Params = values.Cast<Param>().ToList() };
                if (game == FfxGame.DES) list.ClassVersion = 1;
                return list;
            }
            var effect = new FXEffect { ID = 1000 + rng.Below(1000), ParamList1 = List([]), ParamList2 = List([]), ResourceSet = new ResourceSet() };
            if (game == FfxGame.DES) effect.ClassVersion = 4;
            effect.StateMap.States = states.Select((s, i) => new State
            {
                Actions = s.Select(a => new FFXDLSE.Action { ID = a.Id, ParamList = List(a.Values) }).ToList(),
                Triggers = exits(i).Select(e => new Trigger { StateIndex = e.Target, Evaluator = e.Condition == null ? DlseMake.Evaluator(rng, 3) : Evaluator(e.Condition) }).ToList()
            }).ToList();
            return FFXDLSE.Read(new FFXDLSE { Format = _format, Effect = effect }.Write()).Write();
        }

        FXR1.FXNode.EffectCreateNode133 Root(List<List<(int Id, List<object> Values)>> states, bool hasExits)
        {
            var made = states.Select(_ => new FXR1.FXState()).ToList();
            for (int i = 0; i < made.Count; i++)
            {
                made[i].Actions = states[i].Select(a => new FXR1.FXAction { ActionType = a.Id, Container = new FXR1.FXContainer { FXNodes = a.Values.Cast<FXR1.FXNode>().ToList() } }).ToList();
                made[i].Transitions = (hasExits ? exits(i) : []).Select(e => new FXR1.FXTransition
                {
                    TargetState = e.Target < 0 ? null : made[e.Target],
                    EvaluatorNode = e.Condition == null ? _nodes.Condition(3) : EvaluatorNode(e.Condition)
                }).ToList();
            }
            return new FXR1.FXNode.EffectCreateNode133
            {
                EffectID = 1000 + rng.Below(1000), V2Unk20 = 96, States = made,
                Container1 = new FXR1.FXContainer { FXNodes = [] }, Container2 = game == FfxGame.BB ? null : new FXR1.FXContainer { FXNodes = [] }
            };
        }
        FXR1.FXNode root = Root(states, true);
        if (hasRoots)
        {
            var other = Root([[(14, [Template(Any(Templates(names => names.Contains("duration"))), 3)])], [(5, [])]], false);
            root = new FXR1.FXNode.EffectCreateNode134 { EffectID = 77, Nodes = [root, other] };
        }
        var file = new FXR1 { Version = game == FfxGame.BB ? 2 : 1, Wide = game != FfxGame.DS1, RootFXNode = root };
        return FXR1.Read(file.Write()).Write();
    }
}
