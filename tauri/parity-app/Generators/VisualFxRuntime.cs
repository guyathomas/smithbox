using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using SoulsFormats;
using StudioCore.Editors.FxEditor;
using Function = SoulsFormats.FxrPropertyFunction;

namespace Smithbox.Parity.VisualFxRuntime;

/// <summary>Running effects of made-up FXRs. The operations and edits in the files are the ones the tests repeat.</summary>
public sealed class VisualFxRuntime : IFixtureGenerator
{
    public string Crate => "sb-fxmodel";

    private const string Folder = "fx_runtime/";
    private const float Tick = 1 / 30f;

    private static readonly FxrGame[] Games = Enum.GetValues<FxrGame>();

    private Fixtures _fixtures;
    private FxrSchema _schema;
    private Dictionary<string, int> _types;

    /// <summary>The game that actions are made for.</summary>
    private FxrGame _game;
    private Random _random;

    private sealed record Effect(string Name, FxrGame Game, FXR File, string More = "");

    private readonly List<Effect> _effects = new();
    private readonly List<string> _runs = new();

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        var project = typeof(Fixtures).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        _schema = FxrSchema.Load(Path.Join(project, "..", "..", "src", "Smithbox.Data", "Assets", "FXR", "fxr_schema.json"));
        _types = _schema.Actions.Values.ToDictionary(a => a.Name, a => a.Type);

        Numbers();
        Values();
        Shapes();
        MadeByHand();
        RandomEffects();
        Edges();
        foreach (var game in Games)
            Bare(game);
        Lines("runs.json", _runs);
        Strange();
        OlderFormats();
        Lines("effects.json", _effects.Select(e => $"{{\"name\":\"{e.Name}\",\"game\":\"{e.Game}\",\"id\":{e.File.Id}{e.More}}}"));
        Lines("definitions.json", _effects.Select((e, i) =>
        {
            _isInFull = i % 20 == 9;
            return $"{{\"name\":\"{e.Name}\",{Definition(FxEffectDef.Build(_schema, e.Game, e.File))}}}";
        }));
    }

    #region Text

    private void Lines(string name, IEnumerable<string> lines) =>
        _fixtures.Bytes(Folder + name, Encoding.UTF8.GetBytes("[\n" + string.Join(",\n", lines) + "\n]\n"));

    /// <summary>JSON has no numbers for NaN and infinity.</summary>
    private static string Num(double value, string format = "G6")
    {
        if (double.IsNaN(value)) return "\"nan\"";
        if (double.IsInfinity(value)) return value > 0 ? "\"inf\"" : "\"-inf\"";
        var text = value.ToString(format, CultureInfo.InvariantCulture);
        return text == "-0" ? "0" : text;
    }

    private static string Exact(float value) => Num(value, "G9");

    private static string List(IEnumerable<string> items) => "[" + string.Join(",", items) + "]";
    private static string List(IEnumerable<float> items) => List(items.Select(v => Num(v)));
    private static string List(IEnumerable<int> items) => List(items.Select(v => v.ToString()));

    private static string Hex(float value) => float.IsNaN(value) ? "\"NaN\"" : $"\"{BitConverter.SingleToUInt32Bits(value):X8}\"";

    /// <summary>The same for each NaN, and for 0 and -0.</summary>
    private static uint BitsOf(float value) => value == 0 ? 0 : float.IsNaN(value) ? 1 : BitConverter.SingleToUInt32Bits(value);

    /// <summary>For what takes too much space.</summary>
    private static string Hash(IEnumerable<uint> values) => $"\"#{values.Aggregate(2166136261u, (hash, v) => (hash ^ v) * 16777619):X8}\"";

    /// <summary>A list of numbers of which a vector is several.</summary>
    private sealed class Row : List<float>
    {
        public Row Add(params float[] values) { AddRange(values); return this; }
        public Row Add(Vector2 v) => Add(v.X, v.Y);
        public Row Add(Vector3 v) => Add(v.X, v.Y, v.Z);
        public Row Add(Vector4 v) => Add(v.X, v.Y, v.Z, v.W);
        public Row Add(Matrix4x4 m) => Add(new Vector3(m.M11, m.M12, m.M13)).Add(new Vector3(m.M21, m.M22, m.M23))
            .Add(new Vector3(m.M31, m.M32, m.M33)).Add(m.Translation);
    }

    /// <summary>Many rows of the same kind: the first one, and the sum of all.</summary>
    private sealed class Rows
    {
        private int _count;
        private uint _seeds;
        private double[] _sum;
        private Row _first;
        private readonly int[] _odd = new int[4];

        public void Add(uint seed, Row row)
        {
            _count++;
            _seeds ^= seed * (uint)_count;
            _first ??= row;
            _sum ??= new double[row.Count];
            // Beside large numbers, small ones are what is left of others, so they can have any error
            bool isLarge = row.Any(v => float.IsFinite(v) && Math.Abs(v) >= 1e5f);
            for (int i = 0; i < row.Count; i++)
            {
                float v = row[i];
                if (float.IsNaN(v)) _odd[0]++;
                else if (float.IsInfinity(v)) _odd[v > 0 ? 1 : 2]++;
                else if (isLarge) _odd[3]++;
                else _sum[i] += v;
            }
        }

        /// <summary>Or only a list of the count, the seeds, the sum of all numbers and how many of them are odd.</summary>
        public string Text(bool isShort)
        {
            bool hasOdd = _odd.Any(n => n > 0);
            if (isShort)
                return $"[{_count},{_seeds},{Num(_sum.Sum(), "G8")}{(hasOdd ? "," + List(_odd) : "")}]";
            var odd = hasOdd ? $",\"odd\":{List(_odd)}" : "";
            var sum = _count > 1 ? $",\"sum\":{List(_sum.Select(v => Num(v)))}" : "";
            return $"{{\"n\":{_count},\"x\":{_seeds}{odd},\"first\":{List(_first)}{sum}}}";
        }
    }

    #endregion

    #region Making effects

    private float Float(double min, double max) => (float)Math.Round(min + (max - min) * _random.NextDouble(), 3);
    private bool Chance(double chance) => _random.NextDouble() < chance;
    private T Pick<T>(params T[] items) => items[_random.Next(items.Length)];

    /// <summary>A curve with modifiers.</summary>
    private sealed record Curve(FxrCurve Of, params FxrModifier[] Modifiers);

    /// <summary>An action with values by name, in the units they are shown in. Null if the game doesn't have it.</summary>
    private FxrAction Act(string name, params object[] values)
    {
        var action = new FxrAction { Type = (short)_types[name] };
        var view = new FxrActionView(_schema, action, _game);
        if (view.Layout == null)
            return null;
        for (int i = 0; i < values.Length; i += 2)
            SetValue(view, (string)values[i], values[i + 1]);
        return action;
    }

    private static void SetValue(FxrActionView view, string name, object value)
    {
        switch (view.KindOf(name), value)
        {
            case (FxrValueKind.None, _):
                break;
            case (FxrValueKind.Section10, int[] list):
                view.SetSection10(name, list.ToList());
                break;
            case (FxrValueKind.Field, float[] list):
                view.SetValue(name, list.Select(v => (double)v).ToArray());
                break;
            case (FxrValueKind.Field, _):
                view.SetValue(name, [Convert.ToDouble(value)]);
                break;
            case (FxrValueKind.Property, Curve curve):
                view.SetCurve(name, curve.Of);
                view.GetProperty(name).Modifiers.AddRange(curve.Modifiers);
                break;
            case (FxrValueKind.Property, float[] list):
                view.SetCurve(name, new FxrCurve { Function = Function.Constant, ValueType = (FxrValueType)(list.Length - 1), Constant = list });
                break;
            case (FxrValueKind.Property, _):
                view.SetCurve(name, new FxrCurve { Function = Function.Constant, Constant = [Convert.ToSingle(value)] });
                break;
        }
    }

    private static FxrConfig Config(params FxrAction[] actions) => new() { Type = 1004, Actions = actions.Where(a => a != null).ToList() };

    private static FxrNode Node(int type, FxrConfig[] configs, params FxrNode[] children) =>
        new() { Type = (short)type, Configs = configs.ToList(), Children = children.ToList() };

    private static FxrNode Basic(params FxrAction[] actions) => Node(2200, [Config(actions)]);
    private static FxrNode Emitter(FxrAction[] actions, params FxrNode[] children) => Node(2202, [Config(actions)], children);
    private static FxrNode Levels(FxrAction[] actions, params FxrNode[] children) => Node(2002, [Config(actions)], children);

    private FxrNode Proxy(int id)
    {
        var node = Node(2001, []);
        node.Actions.Add(Act("SFXReference", "sfx", id));
        return node;
    }

    private static FxrNode With(FxrNode node, params FxrAction[] actions)
    {
        node.Actions.AddRange(actions.Where(a => a != null));
        return node;
    }

    private FxrAction Map(params int[] configs) =>
        new() { Type = 199, Unk03 = 0, Section10s = { configs.ToList() } };

    private static FxrModifier Modifier(int type, FxrValueType value, params uint[] fields) =>
        new() { TypeEnumA = (ushort)((type >> 4) << 12 | (type & 15) << 4 | (int)value), Fields = fields.ToList() };

    /// <summary>State time (-1) or an external value (-3) compared with a number.</summary>
    private static FxrStateCondition When(short left, int id, byte op, float value, int target) => new()
    {
        Operator = op,
        TargetState = target,
        Left = left == -3 ? new FxrOperand { Type = left, HasValue = true, IntValue = id } : new FxrOperand { Type = left },
        Right = new FxrOperand { Type = -4, HasValue = true, FloatValue = value },
    };

    private FXR File(FxrGame game, string name, IEnumerable<FxrNode> nodes, params FxrState[] states)
    {
        var file = FXR.Create(game, 1000 + _effects.Count);
        if (states.Length > 0)
            file.States = states.ToList();
        file.Root.Children = nodes.ToList();
        return Save(game, name, file);
    }

    private FXR Save(FxrGame game, string name, FXR file)
    {
        file.RebuildReferences();
        var data = file.Write();
        _fixtures.Bytes($"{Folder}{name}.fxr", data);
        // As it is read, so that both work with the same
        file = FXR.Read(data);
        _effects.Add(new Effect(name, game, file));
        return file;
    }

    #endregion

    #region Running effects

    private static readonly Vector3 Eye = new(1.5f, 2, -6);
    private static readonly Vector3 Forward = new(0.1f, -0.2f, 1);

    private sealed class Run
    {
        private readonly VisualFxRuntime _owner;
        private readonly List<string> _operations = new();
        private readonly Dictionary<int, float> _external = new();
        private readonly HashSet<object> _hidden = new();
        private readonly FXR _file;
        private readonly FxEffectDef _def;
        private readonly string _header;

        public FxRuntimeContext Context { get; private set; }
        public FxEffectInstance Effect { get; private set; }
        public bool IsShort;

        public Run(VisualFxRuntime owner, string name, uint seed, string more = "", FxEffectDef def = null, FXR file = null)
        {
            _owner = owner;
            _header = $"\"effect\":\"{name}\",{more}\"seed\":{seed}";
            if (def == null)
            {
                var effect = owner._effects.Single(e => e.Name == name);
                _file = file ?? effect.File;
                _def = FxEffectDef.Build(owner._schema, effect.Game, _file);
                _library = owner._effects.Where(e => e.Game == effect.Game).ToDictionary(e => e.File.Id);
            }
            else
            {
                _def = def;
                _library = new();
            }
            Start(seed);
        }

        private readonly Dictionary<int, Effect> _library;

        private void Start(uint seed)
        {
            Context = new FxRuntimeContext
            {
                External = id => _external.GetValueOrDefault(id),
                ResolveEffect = id => _library.TryGetValue(id, out var e) ? FxEffectDef.Build(_owner._schema, e.Game, e.File) : null,
            };
            Effect = new FxEffectInstance(_def, Context, seed);
        }

        private Run Did(string operation, params string[] arguments)
        {
            _operations.Add(List(arguments.Prepend($"\"{operation}\"")));
            return this;
        }

        /// <summary>The same effect from its start, with everything as it was but the time.</summary>
        public Run Restart(uint seed)
        {
            var old = Context;
            Start(seed);
            Context.Motion = old.Motion;
            Context.CameraPosition = old.CameraPosition;
            Context.Forces.Wind = old.Forces.Wind;
            return Did("restart", seed.ToString());
        }

        public Run External(int id, float value)
        {
            _external[id] = value;
            return Did("external", id.ToString(), Exact(value));
        }

        public Run Camera(float x, float y, float z)
        {
            Context.CameraPosition = new Vector3(x, y, z);
            return Did("camera", Exact(x), Exact(y), Exact(z));
        }

        public Run Wind(float x, float y, float z)
        {
            Context.Forces.Wind = new Vector3(x, y, z);
            return Did("wind", Exact(x), Exact(y), Exact(z));
        }

        public Run Volumes(bool use)
        {
            Context.Forces.UseVolumes = use;
            return Did("volumes", use ? "1" : "0");
        }

        public Run Limits(int particles, int nodes, int depth, int emissions)
        {
            (Context.MaxParticles, Context.MaxNodes, Context.MaxProxyDepth, Context.MaxEmissionsPerUpdate) = (particles, nodes, depth, emissions);
            return Did("limits", particles.ToString(), nodes.ToString(), depth.ToString(), emissions.ToString());
        }

        public Run Motion(int kind)
        {
            Context.Motion = kind switch
            {
                1 => t => Matrix4x4.CreateTranslation(3.07f * t, 0, 0),
                2 => t => Matrix4x4.CreateRotationY(t * 2) * Matrix4x4.CreateTranslation(2 * t, t * t, MathF.Sin(t * 3)),
                _ => null,
            };
            return Did("motion", kind.ToString());
        }

        public Run World(float angle, float x, float y, float z)
        {
            Effect.World = Matrix4x4.CreateRotationX(angle) * Matrix4x4.CreateTranslation(x, y, z);
            return Did("world", Exact(angle), Exact(x), Exact(y), Exact(z));
        }

        /// <summary>Hides nodes by their place among all nodes of the file, or shows all.</summary>
        public Run Hide(params int[] nodes)
        {
            var all = new List<FxrNode>();
            void Walk(FxrNode n) { all.Add(n); n.Children.ForEach(Walk); }
            Walk(_file.Root);
            _hidden.Clear();
            foreach (int i in nodes)
                _hidden.Add(all[i % all.Count]);
            Context.IsHidden = source => _hidden.Contains(source);
            return Did("hide", List(nodes.Select(i => i % all.Count)));
        }

        public Run Terminate()
        {
            Effect.Terminate();
            return Did("terminate");
        }

        public Run SimulateTo(float time, float step)
        {
            Effect.SimulateTo(time, step);
            return Did("simulate", Exact(time), Exact(step), $"\"{Count()}\"");
        }

        /// <summary>Whether nodes that are gone still count towards the limit, which only C# has.</summary>
        public bool Leaks => Context.NodeCount != Effect.AllNodes().Count();

        public bool HasLeaked;

        private string Count() => $"{Context.ParticleCount}/{Effect.AllNodes().Count()}/{Effect.State}";

        /// <summary>The numbers of particles and nodes and the state after each step, with how often the same comes again.</summary>
        public Run Step(int count, float dt = Tick)
        {
            var counts = new List<(string Text, int Times)>();
            for (int i = 0; i < count; i++)
            {
                Effect.Update(dt);
                HasLeaked |= Leaks;
                var text = Count();
                if (counts.Count > 0 && counts[^1].Text == text)
                    counts[^1] = (text, counts[^1].Times + 1);
                else
                    counts.Add((text, 1));
            }
            var texts = string.Join(" ", counts.Select(c => c.Times > 1 ? $"{c.Text}*{c.Times}" : c.Text));
            return Did("step", count.ToString(), Exact(dt), IsShort ? Hash(texts.Select(c => (uint)c)) : $"\"{texts}\"");
        }

        public Run Snap()
        {
            _operations.Add("\n[\"snap\"," + _owner.Snapshot(Effect, IsShort) + "]");
            return this;
        }

        public override string ToString() => $"{{{_header},\"operations\":{List(_operations)}}}";

        public void Done() => _owner._runs.Add(ToString());
    }

    private string Snapshot(FxEffectInstance effect, bool isShort)
    {
        var context = effect.Context;
        var rows = new Dictionary<string, Rows>();
        void Add(string kind, uint seed, Row row)
        {
            if (!rows.TryGetValue(kind, out var list))
                rows[kind] = list = new Rows();
            list.Add(seed, row);
        }

        int nodes = 0, dead = 0;
        foreach (var node in effect.AllNodes())
        {
            nodes++;
            if (node.Dead) dead++;
            int config = node.Config == null ? -1 : node.Def.Configs.IndexOf(node.Config);
            Add("node", node.Seed, new Row().Add(node.World).Add((int)node.Def.Kind, config, node.Expired ? 1 : 0, node.Dead ? 1 : 0, node.Age, node.ActiveTime,
                node.FadeAlpha, node.Particles.Count, node.Children.Count));
        }

        var particles = new List<FxParticleOutput>();
        effect.CollectParticles(particles);
        var segments = new List<FxSegment>();
        foreach (var at in particles)
        {
            var (node, p, position) = (at.Node, at.Particle, at.Position);
            Add("particle", p.Seed, new Row().Add(position).Add(p.Position).Add(p.Direction).Add(p.Velocity).Add(p.GravityVelocity).Add(p.ForceVelocity)
                .Add(p.Local ? 1 : 0, p.Age, p.Duration, p.EmissionTime, p.Trail?.Count ?? 0));
            foreach (var point in p.Trail ?? new())
                Add("trail", (uint)point.Index, new Row().Add(point.Position).Add(point.Axis).Add(point.Travel).Add(point.Time));

            foreach (var a in node.Config.Appearances)
            {
                if (a.Billboard != null && a.Billboard.Evaluate(node, p, position, out var b))
                    Add("billboard", p.Seed, new Row().Add(b.Position).Add(b.Size).Add(b.Rotation).Add(b.Frame).Add(b.Color)
                        .Add(b.AlphaThreshold, b.AlphaFadeThreshold, b.DepthOffset).Add(b.NodeRight).Add(b.NodeUp)
                        .Add(b.Layer1Uv).Add(b.Layer2Uv).Add(b.Layer3Uv).Add(b.Layer1Color).Add(b.Layer2Color).Add(b.Layer3Color));
                segments.Clear();
                a.Tracer?.Segments(node, p, position, Eye, segments);
                foreach (var s in segments)
                    Add("tracer", p.Seed, Segment(s));
                if (a.Line != null && a.Line.Evaluate(node, p, position, Eye, out var line))
                    Add("line", p.Seed, Segment(line));
                if (a.Model != null && a.Model.EvaluateInstance(node, p, position, Eye, Forward, out var m))
                    Add("model", p.Seed, new Row().Add(m.World).Add(m.Color).Add(m.UvOffset).Add(m.Frame, a.Model.BlendModeAt(node, p), a.Model.AnimationTime(p, 1.5f)));
                if (a.Light != null && a.Light.Evaluate(node, p, position, out var l))
                    Add("light", p.Seed, new Row().Add(l.Position).Add(l.Color).Add(l.Intensity, l.Range, l.Spot ? 1 : 0).Add(l.Spot ? l.Direction : Vector3.Zero).Add(l.Spot ? l.ConeDegrees : 0));
                for (int layer = 0; layer < 4 && a.LensFlare != null; layer++)
                    for (int i = 0; i <= FxLensFlareDef.MaxCount; i++)
                        if (a.LensFlare.Evaluate(node, p, position, layer, i, out var f))
                            Add("flare", p.Seed, Flare(f));
                for (int layer = 0; a.LightShaft != null && layer < a.LightShaft.Layers; layer++)
                    if (a.LightShaft.Evaluate(node, p, position, layer, out var f))
                        Add("shaft", p.Seed, Flare(f));
            }
        }

        int dropped = 0;
        foreach (var node in effect.Root.VisibleDescendants())
            foreach (var system in node.GpuSystems.Values)
            {
                dropped += system.Dropped;
                foreach (var p in system.Particles)
                    Add("gpu", p.Seed, new Row().Add(p.Position).Add(p.Velocity).Add(p.Acceleration).Add(p.Age, p.Duration).Add(p.Size).Add(p.Growth)
                        .Add(p.GrowthAcceleration).Add(p.Rotation, p.AngularSpeed, p.AngularAcceleration).Add(p.ColorOffset)
                        .Add(p.Frame, p.NextTurn, p.SparkLength, p.SparkWidth).Add(system.ColorOf(p, node)).Add(system.FrameOf(p)));
            }

        if (!context.Forces.IsEmpty)
            foreach (var point in new[] { new Vector3(0.13f, 0.07f, -0.21f), new Vector3(1.11f, 0.53f, -0.97f), new Vector3(-2.03f, 1.17f, 2.89f) })
                Add("force", 0, new Row().Add(context.Forces.At(point)));

        var state = new[]
        {
            effect.State, effect.Finished ? 1 : 0, nodes, dead, context.ParticleCount, particles.Count, context.ParticleCapHits, context.NodeCapHits,
            context.ProxyMissing, context.ProxyDepthHits, context.Forces.Volumes.Count, dropped,
        };
        var times = new[] { effect.Time, effect.StateTime, effect.Terminated ? effect.TerminatedTime : -1 };
        var separator = isShort ? "," : ",\n";
        return $"{{\"counts\":{List(state)}{(isShort ? "" : $",\"times\":{List(times)}")}" + string.Concat(rows.Select(r => $"{separator}\"{r.Key}\":{r.Value.Text(isShort)}")) + "}";
    }

    private static Row Segment(FxSegment s) => new Row().Add(s.A).Add(s.B).Add(s.HalfA).Add(s.HalfB).Add(s.ColorA).Add(s.ColorB)
        .Add(s.U0, s.U1, s.V0, s.Frame, s.AlphaThreshold, s.AlphaFadeThreshold);

    private static Row Flare(FxLensFlareInstance f) => new Row().Add(f.Position).Add(f.Size).Add(f.Color).Add(f.Offset, f.Reflection, f.AttenuationRadius, f.SourceSize);

    #endregion

    #region Numbers and values

    private static float Special(Random random) => random.Next(12) switch
    {
        0 => float.NaN,
        1 => float.PositiveInfinity,
        2 => float.NegativeInfinity,
        3 => 0,
        4 => -0f,
        5 => -1,
        6 => 1e30f,
        7 => -1e30f,
        8 => 1e-30f,
        9 => 3e9f,
        10 => -3e9f,
        _ => 1e5f,
    };

    private void Numbers()
    {
        var random = new Random(1);
        var lines = new List<string>();
        foreach (uint seed in new uint[] { 0, 1, 2, 0x80000000, uint.MaxValue, 12345 })
        {
            FxRandom a = new(seed), b = new(seed), c = new(seed);
            lines.Add($"{{\"random\":{seed},\"words\":{List(Enumerable.Range(0, 6).Select(_ => a.NextUInt().ToString()))}," +
                $"\"units\":{List(Enumerable.Range(0, 6).Select(_ => Hex(b.Next())))},\"signed\":{List(Enumerable.Range(0, 6).Select(_ => Hex(c.NextSigned())))}}}");
        }
        for (int i = 0; i < 20; i++)
        {
            uint a = i < 4 ? (uint)i : (uint)random.NextInt64(1L << 32), b = i % 4 == 0 ? 0 : (uint)random.NextInt64(1L << 32);
            lines.Add($"{{\"hash\":[{a},{b},{FxValue.Hash(a)}],\"values\":[{Hex(FxValue.Unit(a, b))},{Hex(FxValue.Signed(a, b))}]}}");
        }
        for (int i = 0; i < 60; i++)
        {
            float N() => i < 40 ? (float)(random.NextDouble() * 40 - 20) : i < 45 ? random.Next(-3, 4) : random.Next(3) == 0 ? Special(random) : (float)random.NextDouble();
            var p = new Vector3(N(), N(), N());
            lines.Add($"{{\"noise\":[{Hex(p.X)},{Hex(p.Y)},{Hex(p.Z)}],\"value\":{Hex(FxForceField.Noise(p))}}}");
            var (min, max, time, seed) = (i % 7 == 0 ? 1 : N(), i % 7 == 0 ? 1 : N(), Math.Abs(N()), (uint)random.NextInt64(1L << 32));
            lines.Add($"{{\"wander\":[{Hex(min)},{Hex(max)},{Hex(time)}],\"seed\":{seed},\"value\":{Hex(FxForceField.Wander(min, max, time, seed))}}}");
        }
        // Where the next whole number is no int any more
        lines.Add($"{{\"noise\":[{Hex(2147483904f)},{Hex(0.5f)},{Hex(-3e9f)}],\"value\":{Hex(FxForceField.Noise(new Vector3(2147483904f, 0.5f, -3e9f)))}}}");
        lines.Add($"{{\"wander\":[{Hex(0)},{Hex(1)},{Hex(1.5e9f)}],\"seed\":5,\"value\":{Hex(FxForceField.Wander(0, 1, 1.5e9f, 5))}}}");
        foreach (var kind in Enum.GetValues<FxForceKind>())
            foreach (var shape in Enum.GetValues<FxForceShape>())
                lines.Add(ForceAt(random, kind, shape));
        Lines("numbers.json", lines);
    }

    /// <summary>What a force does at some places, beside another one that is always there.</summary>
    private static string ForceAt(Random random, FxForceKind kind, FxForceShape shape)
    {
        float N(double min, double max) => (float)(min + random.NextDouble() * (max - min));
        Vector3 V(double range) => new(N(-range, range), N(-range, range), N(-range, range));
        var def = new FxForceDef
        {
            Kind = kind, Shape = shape, SphereRadius = N(1, 3), BoxSize = new Vector3(N(1, 5), N(1, 5), N(1, 5)), CylinderHeight = N(1, 5), CylinderRadius = N(1, 3),
            PrismHeight = N(1, 4), PrismApothem = N(1, 3), NoiseScale = random.Next(3) == 0 ? 0 : N(0.5, 3), SoftRadiusEnabled = random.Next(3) > 0, SoftRadius = random.Next(4) == 0 ? 0 : N(1, 4),
        };
        var world = Matrix4x4.CreateRotationX(N(-3, 3)) * Matrix4x4.CreateRotationY(N(-3, 3)) * Matrix4x4.CreateTranslation(V(1));
        Matrix4x4.Invert(world, out var inverse);
        var volume = new FxForceVolume { Def = def, World = world, Inverse = inverse, Strength = N(-3, 3), NoiseOffset = V(5) };
        var other = new FxForceVolume { Def = new FxForceDef { Kind = FxForceKind.Wind, Shape = FxForceShape.Boundless }, World = world, Inverse = inverse, Strength = 1 };
        var field = new FxForceField { Wind = V(1) };
        field.Volumes.AddRange([other, volume]);
        var row = new Row().Add((int)kind, (int)shape).Add(def.SphereRadius).Add(def.BoxSize).Add(def.CylinderHeight, def.CylinderRadius, def.PrismHeight, def.PrismApothem, def.NoiseScale)
            .Add(def.SoftRadiusEnabled ? def.SoftRadius : -1, volume.Strength).Add(volume.NoiseOffset).Add(field.Wind);
        for (int i = 0; i < 4; i++)
            row.Add(world[i, 0], world[i, 1], world[i, 2]);
        var places = Enumerable.Range(0, 8).Select(i => i < 2 && kind == FxForceKind.Gravity && shape != FxForceShape.SquarePrism ? world.Translation + new Vector3(i * 0.005f, 0, 0) : V(3)).Select(p => List(new Row().Add(p).Add(field.At(p)).Select(v => Num(v, "G9"))));
        return $"{{\"force\":{List(row.Select(v => Num(v, "G9")))},\"places\":{List(places)}}}";
    }

    private FxrCurve RandomCurve(int components, Func<int, float> value, bool isWild = false)
    {
        var function = isWild ? (Function)_random.Next(8) : Chance(0.45) ? Function.Constant : (Function)_random.Next(3, 8);
        var curve = new FxrCurve { Function = function, ValueType = (FxrValueType)(components - 1), Loop = function > Function.Constant && Chance(0.3) };
        float[] Every(Func<int, float> of) => Enumerable.Range(0, components).Select(of).ToArray();
        if (function <= Function.Constant)
        {
            curve.Constant = Every(value);
            return curve;
        }
        List<FxrKeyframe> Keys(Func<Func<int, float>, float[]> every)
        {
            float position = Chance(0.7) ? 0 : Float(0, 0.3);
            return Enumerable.Range(0, _random.Next(isWild ? 0 : 2, 5)).Select(_ =>
            {
                var key = new FxrKeyframe { Position = position, Value = every(value) };
                if (function is Function.Bezier)
                    (key.In, key.Out) = (every(value), every(value));
                if (function is Function.Hermite or Function.ComponentHermite)
                    (key.In, key.Out) = (every(_ => Float(-1, 1)), every(_ => Float(-1, 1)));
                position += Float(0.1, 0.9);
                return key;
            }).ToList();
        }
        if (function == Function.ComponentHermite)
        {
            curve.ComponentKeyframes = Enumerable.Range(0, components).Select(c => Keys(_ => [value(c)])).ToArray();
            curve.Duration = curve.ComponentKeyframes.Max(k => k.Count == 0 ? 0 : k[^1].Position);
        }
        else
        {
            curve.Keyframes = Keys(Every);
        }
        return curve;
    }

    private FxrModifier RandomModifier(FxrValueType type)
    {
        int components = (int)type + 1;
        uint[] Seeds() => Enumerable.Range(0, components).Select(_ => (uint)_random.NextInt64(1L << 32)).ToArray();
        uint[] Floats(double min, double max) => Enumerable.Range(0, components).Select(_ => BitConverter.SingleToUInt32Bits(Float(min, max))).ToArray();
        int kind = Pick(21, 24, 53, 38, 39);
        if (kind is 21 or 53)
            return Modifier(kind, type, [.. Seeds(), .. Floats(0, 0.4)]);
        if (kind == 24)
            return Modifier(kind, type, [.. Seeds(), .. Floats(-0.3, 0), .. Floats(0, 0.4)]);
        // A factor with one component, or as many as the value
        var modifier = Modifier(kind, type, Pick(0u, 1u, 2u, 70200u));
        var factor = new FxrProperty();
        RandomCurve(Chance(0.5) ? 1 : components, _ => Float(0.3, 1.5)).EncodeInto(factor);
        factor.TypeEnumB = factor.PackTypeEnumB();
        modifier.Properties.Add(factor);
        return modifier;
    }

    /// <summary>Every kind of curve, modifier and conversion, exactly.</summary>
    private void Values()
    {
        _random = new Random(2);
        string[] names = ["width", "offsetX", "color1", "rotationX", "rotationZ", "alphaMultiplier", "angularSpeedY", "frameIndex"];
        FxEvalContext[] contexts =
        [
            new() { ParticleAge = 0, Seed = 1 },
            new() { ActiveTime = 0.1f, ParticleAge = 0.3f, EmissionTime = 0.2f, Seed = 77 },
            new() { ActiveTime = 1, ParticleAge = 1.1f, EmissionTime = 0.5f, Seed = 0xFFFFFFFF },
            new() { ActiveTime = 2, ParticleAge = 2.5f, EmissionTime = 5, Seed = 12345678 },
            new() { ActiveTime = 3, ParticleAge = 1e9f, EmissionTime = 6, Seed = 0 },
            new() { ActiveTime = float.NaN, ParticleAge = float.NaN, EmissionTime = float.NaN, Seed = 5 },
        ];
        var lines = new List<string>();
        foreach (var game in new[] { FxrGame.DS3, FxrGame.ER })
        {
            _game = game;
            var actions = new List<FxrAction>();
            for (int i = 0; i < 14; i++)
            {
                var values = new List<object>();
                foreach (var name in names.Where(_ => i > 0 && Chance(0.8)))
                {
                    int components = name == "color1" ? 4 : 1;
                    var curve = RandomCurve(components, _ => i % 8 == 7 && Chance(0.2) ? Special(_random) : Float(-3, 3), true);
                    var modifiers = Enumerable.Range(0, _random.Next(4)).Select(_ => RandomModifier(curve.ValueType)).ToList();
                    if (Chance(0.1))
                        modifiers.Add(Modifier(Pick(0, 5, 40), curve.ValueType, 1, 2, 3));
                    if (Chance(0.1))
                        modifiers.Add(Modifier(Pick(21, 24, 53, 38), curve.ValueType, 9));
                    values.AddRange([name, new Curve(curve, modifiers.ToArray())]);
                }
                actions.Add(Act("BillboardEx", values.ToArray()));
            }
            var file = File(game, $"values_{game}", [Basic(actions.ToArray())]);
            var config = FxEffectDef.Build(_schema, game, file).Root.Children[0].Configs[0];
            for (int i = 0; i < config.Appearances.Count; i++)
            {
                var b = config.Appearances[i].Billboard;
                FxValue[] values = [b.Width, b.OffsetX, b.Color1, b.RotationX, b.RotationZ, b.AlphaMultiplier, b.AngularSpeed[2], b.FrameIndex];
                foreach (var (value, name) in values.Zip(names))
                {
                    if (value == null)
                    {
                        lines.Add($"{{\"effect\":\"values_{game}\",\"action\":{i},\"name\":\"{name}\",\"bits\":null}}");
                        continue;
                    }
                    var results = contexts.SelectMany(c =>
                    {
                        var context = c;
                        context.External = id => id * 0.5f;
                        var v = value.Vector4(context);
                        return new[] { v.X, v.Y, v.Z, v.W }.Take(value.Components);
                    });
                    lines.Add($"{{\"effect\":\"values_{game}\",\"action\":{i},\"name\":\"{name}\",\"argument\":\"{value.Argument}\",\"constant\":{(value.IsConstant ? 1 : 0)},\"bits\":{Hash(results.Select(BitsOf))}}}");
                }
            }
        }
        Lines("values.json", lines);
    }

    /// <summary>Where the particles of every shape and spread are emitted: they don't move.</summary>
    private void Shapes()
    {
        _random = new Random(3);
        var lines = new List<string>();
        foreach (var game in new[] { FxrGame.DS3, FxrGame.NR })
        {
            _game = game;
            var nodes = new List<FxrNode>();
            for (int i = 0; i < 36; i++)
            {
                object Distribution() => Chance(0.3) ? 0 : Float(-1.3, 1.3);
                float Size() => i % 5 == 4 ? 0 : Float(0.2, 4);
                string shape = new[] { "Point", "Disk", "Rectangle", "Sphere", "Box", "Cylinder" }[i % 6], spread = new[] { "No", "Circular", "Elliptical", "Rectangular" }[i / 6 % 4];
                nodes.Add(Basic(
                    Act("StaticNodeTransform", "offset", new[] { Float(-1, 1), Float(-1, 1), Float(-1, 1) }, "rotation", new[] { Float(-180, 180), Float(-180, 180), Float(-180, 180) }),
                    Act("PeriodicEmitter", "interval", 0, "perEmission", 2),
                    Act(shape + "EmitterShape", "direction", i < 12 ? 0 : _random.Next(7), "radius", Size(), "sizeX", Size(), "sizeY", Size(), "sizeZ", Size(), "height", Size(),
                        "distribution", Distribution(), "emitInside", Chance(0.5), "yAxis", Chance(0.5)),
                    Act(spread + "Spread", "angle", Float(0, 120), "angleX", Float(0, 100), "angleY", Float(0, 100), "distribution", Distribution()),
                    Act("ParticleAttributes", "attachment", _random.Next(2)),
                    Act("PointSprite")));
            }
            var file = File(game, $"shapes_{game}", nodes);
            var effect = new FxEffectInstance(FxEffectDef.Build(_schema, game, file), new FxRuntimeContext(), 9);
            effect.Update(Tick);
            foreach (var node in effect.AllNodes())
                foreach (var p in node.Particles)
                    lines.Add($"{{\"effect\":\"shapes_{game}\",\"seed\":{p.Seed},\"values\":{List(new Row().Add(p.Position).Add(p.Direction).Select(v => Num(v, "G8")))}}}");
        }
        Lines("shapes.json", lines);
    }

    #endregion

    #region Effects made by hand

    private static float[] V(float x, float y, float z) => [x, y, z];

    private static Curve Line(float from, float to, float seconds, bool loops = false) => new(new FxrCurve
    {
        Function = Function.Linear,
        Loop = loops,
        Keyframes = [new() { Position = 0, Value = [from] }, new() { Position = seconds, Value = [to] }],
    });

    /// <summary>A sprite that is always seen.</summary>
    private FxrAction Sprite(float size = 1) => Act("PointSprite", "texture", 1, "size", size, "color1", new[] { 1f, 0.5f, 0.2f, 0.9f });

    /// <summary>The actions of a node that emits particles which live for some time.</summary>
    private FxrAction[] Particles(float interval, float life, params FxrAction[] more) =>
        [Act("PeriodicEmitter", "interval", interval), Act("ParticleAttributes", "duration", life, "attachment", 0), .. more];

    private FxrAction Attributes(float duration, float delay = 0, int attachment = 1) =>
        Act("NodeAttributes", "duration", duration, "delay", delay, "attachment", attachment);

    private void MadeByHand()
    {
        foreach (var game in new[] { FxrGame.DS3, FxrGame.ER })
        {
            _game = game;
            Emitters(game);
            Proxies(game);
        }
        Ends(FxrGame.ER);
        _game = FxrGame.DS3;
        Movement(FxrGame.DS3);
        _game = FxrGame.SDT;
        Forces(FxrGame.SDT);
        _game = FxrGame.AC6;
        StatesAndLevels(FxrGame.AC6);
        _game = FxrGame.NR;
        Trails(FxrGame.NR);
        foreach (var game in new[] { FxrGame.SDT, FxrGame.ER })
        {
            _game = game;
            Looks(game);
        }
    }

    private void Emitters(FxrGame game)
    {
        FxrNode Periodic(float interval, float each, float total, float concurrent, float duration, float life, object angle = null) => Basic(
            Attributes(duration),
            Act("PeriodicEmitter", "interval", interval, "perEmission", each, "totalEmissions", total, "maxConcurrent", concurrent),
            Act("ParticleAttributes", "duration", life, "attachment", 0), Act("ParticleSpeed", "speed", 1),
            Act("CircularSpread", "angle", angle ?? 20), Sprite());
        FxrNode Small(float duration) => Basic([Attributes(duration), .. Particles(0.1f, 0.2f, Sprite())]);
        FxrNode Selecting(int[] weights, params FxrNode[] children) => Emitter(
            [Attributes(-1), Act("PeriodicEmitter", "interval", 0.09f, "perEmission", 2, "maxConcurrent", 9), Act("DiskEmitterShape", "radius", 2),
            Act("CircularSpread", "angle", 60), weights == null ? Act("SelectAllNodes") : Act("SelectRandomNode", "weights", weights)], children);

        var name = $"emitters_{game}";
        File(game, name,
        [
            Periodic(0.11f, 2.5f, -1, -1, -1, 0.4f), Periodic(0.07f, 3.5f, -1, 7, 0.8f, 0.35f), Periodic(0.13f, 1.5f, 5, -1, -1, 0.3f), Periodic(-1, 4, -1, -1, -1, 0.9f),
            Periodic(0, 1, 12, 5, -1, 0.21f), Periodic(0.001f, 1, 300, 80, -1, 0.5f), Periodic(0.2f, 0, -1, -1, 0.5f, 1), Periodic(0.2f, 1, 0, -1, -1, 1),
            Periodic(0.05f, 1, -1, 0, -1, 1), Periodic(0.1f, 1, -1, -1, 0, -1), Periodic(0.1f, 1, -1, -1, 0.7f, -1, Line(0, 90, 0.5f, true)),
            Basic(Attributes(0.5f, 0.2f), Act("OneTimeEmitter"), Act("ParticleAttributes", "duration", -1), Sprite()),
            Basic(Act("OneTimeEmitter"), Act("ParticleAttributes", "duration", 0.3f), Sprite()),
            // Without an appearance or an emitter, nothing is emitted
            Basic(Act("OneTimeEmitter")), Basic(Sprite()),
            Selecting(null, Small(0.3f), Small(0.5f)), Selecting([1, 3, 0], Small(0.3f), Small(0.5f), Small(0.2f)), Selecting([0, 0], Small(0.3f), Small(0.5f)),
            Selecting([-5, 2, 1, 9, 9], Small(0.3f), Small(0.4f)), Selecting([], Small(0.25f)), Selecting([3, 1]),
            Emitter([Attributes(-1), Act("OneTimeEmitter"), Act("BoxEmitterShape", "sizeX", 2, "direction", 1), Act("RectangularSpread")], Small(0.6f), Small(-1)),
        ]);
        // The games differ in how the file is read, so one of them is enough in full
        Run Play(uint seed) => new(this, name, seed) { IsShort = game == FxrGame.DS3 };
        Play(5).Step(20).Snap().Step(25).Snap().Terminate().Step(20).Snap().Done();
        // The same again, and in other steps
        Play(5).Step(45).Snap().Restart(5).Step(45).Snap().Restart(6).Step(8, 0.125f).Snap().Done();
        Play(5).SimulateTo(0.7f, Tick).Snap().SimulateTo(0.71f, 0.25f).SimulateTo(1.5f, 0.05f).Snap().SimulateTo(1, 0.1f).Snap().Done();
        Play(5).Limits(60, 45, 6, 4).Step(20).Snap().Done();
        Play(7).Limits(0, 10, 6, 4).Step(20).Snap().Done();
        Play(5).Hide(1, 2, 16).Step(15).Snap().Hide().Snap().Hide(0).Snap().Done();
        Play(5).Terminate().Step(3).Snap().Done();
        // Steps that do nothing, and shorter and shorter ones
        Play(5).Step(3).Step(2, 0).Step(2, -1).Step(1).Snap().Step(2, 0.05f).Step(2, 0.03f).Step(3, 0.02f).Snap().Done();
    }

    private void Movement(FxrGame game)
    {
        FxrNode Following(int attachment, bool rotation, float factor, string action) => Basic([Attributes(-1, 0, attachment), .. Particles(0.1f, 0.5f,
            Act(action, "speed", 0.5f, "acceleration", 1, "gravity", 2, "followFactor", factor, "followRotation", rotation),
            Act("ParticleModifier", "speed", 1, "scaleX", 2, "color", new[] { 0.5f, 1, 1, 1 }), Act("CircularSpread", "angle", 30), Sprite())]);
        FxrNode Moving(string action, params object[] values) => Basic(
            [Act("StaticNodeTransform", "offset", V(1, 0, 2), "rotation", V(20, 70, -30)), Act(action, values), .. Particles(0.15f, 0.4f, Sprite())]);
        FxrAction Distance(object threshold, float total) => Act("EqualDistanceEmitter", "threshold", threshold, "totalEmissions", total, "maxConcurrent", 6);

        var name = $"movement_{game}";
        File(game, name,
        [
            Following(1, true, 0.5f, "ParticleSpeedPartialFollow"), Following(1, false, 1, "ParticleAccelerationPartialFollow"), Following(0, true, 1, "ParticleSpeedPartialFollow"),
            Following(3, true, 0.3f, "ParticleSpeed"), Following(4, false, 0, "ParticleSpeedPartialFollow"), Following(2, true, -1, "ParticleAccelerationPartialFollow"),
            Moving("NodeAcceleration", "speedZ", 1, "accelerationZ", -3, "accelerationMultiplierZ", Line(0, 2, 1), "accelerationY", 1),
            Moving("NodeSpeed", "speedZ", 2, "speedMultiplierZ", Line(1, -1, 0.7f, true), "accelerationY", -2),
            Moving("NodeSpin", "angularSpeedX", 100, "angularSpeedMultiplierX", 2, "angularSpeedY", Line(0, 300, 1), "angularSpeedZ", -50),
            Moving("NodeTranslation", "translation", new Curve(new FxrCurve { Function = Function.Linear, ValueType = FxrValueType.Vector3,
                Keyframes = [new() { Position = 0, Value = [0, 0, 0] }, new() { Position = 1, Value = [1, 2, 3] }] })),
            Moving("NodeAttachToCamera"), Moving("NodeAccelerationSpin", "speedZ", 1, "angularSpeedX", 90),
            Basic(Distance(0.31f, -1), Act("ParticleAttributes", "duration", 0.4f, "attachment", 0), Sprite()),
            Basic(Distance(0.57f, 3), Act("ParticleAttributes", "duration", -1), Sprite()), Basic(Distance(0, -1), Sprite()), Basic(Distance(-1, -1), Sprite()),
            Emitter([Distance(0.45f, -1), Act("PointEmitterShape", "direction", 1)], Basic([Attributes(0.5f, 0, 0), .. Particles(0.1f, 0.2f, Sprite())]),
                With(Basic([Attributes(0.4f, 0, 3), .. Particles(0.1f, 0.2f, Sprite())]))),
            Basic([Act("RandomNodeTransform", "offset", V(1, 1, 1), "rotation", V(10, 20, 30), "offsetVariance", V(0.5f, 1, 2), "rotationVariance", V(90, 45, 0)), .. Particles(0.1f, 0.3f, Sprite())]),
        ]);
        new Run(this, name, 21).Motion(2).Step(15).Snap().Step(20).Snap().Motion(0).Step(5).Snap().Done();
        new Run(this, name, 22).World(0.5f, 1, 2, 3).Step(12).World(-0.7f, 4, 2, 3).Step(12).Snap().Terminate().World(0, 0, 0, 0).Step(4).Snap().Done();
        new Run(this, name, 23).Motion(1).Step(25, 0.05f).Snap().Done();
    }

    private void Ends(FxrGame game)
    {
        FxrNode[] Children() => _random.Next(2) == 0 ? [Basic(Particles(0.1f, 0.5f, Sprite()))] :
        [
            Basic(Particles(0.1f, 0.5f, Sprite())), Basic([Attributes(3), .. Particles(0.1f, -1, Sprite())]),
            Emitter([Attributes(-1), Act("PeriodicEmitter", "interval", 0.2f)], Basic(Particles(0.1f, 0.3f, Sprite()))),
            Basic(Act("OneTimeEmitter"), Act("GPUStandardParticle", "emissionParticleCount", 3, "particleDuration", 0.6f, "emissionIntervalMin", 0.1f, "emissionIntervalMax", 0.2f)),
            Proxy(999), Proxy(1000 + _effects.Count - 2),
        ];
        FxrNode Ending(params FxrAction[] actions) => Node(2200, [Config([.. Particles(0.1f, 0.5f, Sprite()), .. actions])], Children());
        _random = new Random(6);
        var name = $"ends_{game}";
        File(game, name,
        [
            Ending(), Ending(Act("SimulateTermination")), Ending(Act("InstantTermination")), Ending(Act("FadeTermination", "duration", 0.5f)), Ending(Act("FadeTermination", "duration", 0)),
            Ending(Attributes(0.4f)), Ending(Attributes(0.6f, 0.3f), Act("FadeTermination", "duration", Line(0.3f, 1, 1))),
            // A node without a config for the state
            With(Ending(), Map(1, 0)), With(Ending(), Map(0, 3)), With(Ending(), Map(-1)), With(Ending(), Map()),
        ],
        new FxrState { Conditions = { When(-1, 0, 2, 0, 1) } });
        new Run(this, name, 31).Step(25).Snap().Terminate().Step(8).Snap().Step(12).Snap().Step(80).Snap().Done();
        new Run(this, name, 32).Step(2).Terminate().Step(8).Snap().Step(40, 0.1f).Snap().Done();
    }

    private void Proxies(FxrGame game)
    {
        int first = 1000 + _effects.Count;
        File(game, $"started_{game}", [Basic(Particles(0.1f, 0.3f, Sprite()))], new FxrState { Conditions = { When(-1, 0, 4 - 1, 1000, 1) } },
            new FxrState { Conditions = { When(-3, 5, 1, 0, -1), When(-1, 0, 2, -1, 0) } });
        var name = $"proxies_{game}";
        // The last one starts the effect itself
        File(game, name,
        [
            Proxy(first), Proxy(-1), Proxy(987654), Node(2001, []), Emitter(Particles(0.2f, 1), Proxy(first)), Basic([.. Particles(0.3f, 0.2f, Sprite()), Act("StaticNodeTransform", "offset", V(0, 1, 0))]),
            With(Node(2001, [Config(Attributes(0.5f, 0.1f), Act("StaticNodeTransform", "rotation", V(0, 40, 0)))]), Act("SFXReference", "sfx", first)), Proxy(first + 1),
        ]);
        Run Play(uint seed) => new(this, name, seed) { IsShort = game == FxrGame.DS3 };
        Play(41).Step(10).Snap().External(5, 1).Step(10).Snap().Terminate().Step(20).Snap().Done();
        Play(41).Limits(1000, 4000, 2, 256).Hide(1, 6).Step(10).Snap().Done();
        Play(41).Limits(1000, 20, 6, 256).Step(3).Snap().Done();
        Play(41).Limits(1000, 4000, 0, 256).Step(3).Snap().Done();
    }

    private void Forces(FxrGame game)
    {
        var volumes = new List<FxrNode>();
        for (int i = 0; i < 15; i++)
            volumes.Add(Basic(Act("StaticNodeTransform", "offset", V(i - 7, i % 3, 0), "rotation", V(i * 20, i * 50, 0)), Act("NodeSpin", "angularSpeedY", 40), Act("OneTimeEmitter"),
                Act(new[] { "WindForce", "GravityForce", "TurbulenceForce" }[i % 3], "shape", i / 3, "sphereRadius", 6, "boxSize", V(7, 8, 9), "cylinderHeight", 6, "cylinderRadius", 5,
                    "squarePrismHeight", 5, "squarePrismApothem", 4, "force", Line(2, 4, 1), "forceMultiplier", 1.5f, "forceRandomMultiplierMin", i % 2 == 0 ? 1 : 0.5f,
                    "forceRandomMultiplierMax", i % 2 == 0 ? 1 : 1.7f, "noiseOffsetX", 1.5f, "noiseOffsetY", Line(0, 3, 1), "noiseScale", i % 4 == 0 ? 0.8f : 1.5f, "enableSoftRadius", i > 5, "softRadius", 6)));
        FxrNode Moved(string node, string particle, int attachment) => Basic(
            Act("StaticNodeTransform", "rotation", V(0, 90, 45)), Act("PeriodicEmitter", "interval", 0.1f, "perEmission", 2), Act("SphereEmitterShape", "radius", 5),
            Act("ParticleAttributes", "duration", 0.8f, "attachment", attachment), Sprite(),
            Act(node, "speed", 1, "speedMultiplier", Line(0, 1, 1), "acceleration", 2, "accelerationMultiplier", 0.5f), Act(particle, "speed", 0.7f, "acceleration", 3, "accelerationMultiplier", Line(1, 0, 1)));
        FxrNode[] moved =
        [
            Moved("NodeForceSpeed", "ParticleForceSpeed", 0), Moved("NodeForceSpeed", "ParticleForceSpeed", 1),
            Moved("NodeForceAcceleration", "ParticleForceAcceleration", 0), Moved("NodeForceAcceleration", "ParticleForceAcceleration", 1),
        ];
        File(game, "forces", [.. moved, .. volumes]);
        File(game, "cancelled", [.. moved, .. volumes.Take(3), Basic(Act("OneTimeEmitter"), Act("CancelForce", "shape", 1, "sphereRadius", 4)), Basic(Act("OneTimeEmitter"), Act("ForceCollision"))]);
        new Run(this, "forces", 51).Step(12).Snap().Step(12).Snap().Volumes(false).Step(5).Snap().Wind(1, 0, 3).Step(5).Snap().Done();
        new Run(this, "forces", 52).Motion(2).Wind(0, -2, 0).Step(20).Snap().Terminate().Step(2).Snap().Done();
        new Run(this, "cancelled", 53).Wind(0, 0, 1).Step(20).Snap().Done();
    }

    private void StatesAndLevels(FxrGame game)
    {
        FxrNode Level(float size) => Basic(Particles(0.1f, 0.6f, Act("ParticleSpeed", "speed", size), Sprite(size)));
        FxrNode Leveled(params int[] thresholds) => Levels([Attributes(-1), Act("LevelsOfDetailThresholds",
            thresholds.SelectMany((t, i) => new object[] { $"threshold{i}", t }).ToArray())], Level(1), Emitter(Particles(0.2f, 1), Level(2)), Level(3));
        FxrConfig Moving(string action, float interval, float size) => Config([Act(action, "speedZ", size, "accelerationZ", 2, "accelerationY", 1), .. Particles(interval, 0.5f, Sprite(size)),
            Act("StaticNodeTransform", "offset", V(size, 0, 0)), Act("GPUSparkParticle", "emissionParticleCount", 2, "particleDuration", 0.5f)]);
        var name = "states";
        File(game, name,
        [
            Leveled(1, 5, 10), Leveled(0, 4), Levels([Attributes(-1)], Level(1), Level(2)), Levels([Act("LevelsOfDetailThresholds", "threshold1", 6)]),
            With(Node(2200, [Moving("NodeSpeed", 0.1f, 1), Moving("NodeAcceleration", 0.07f, 2)]), Map(0, 1, 0)),
            With(Node(2200, [Moving("NodeAcceleration", 0.1f, 1), Moving("NodeSpeed", 0.07f, 2)]), Map(1, 0)),
            With(Emitter(Particles(0.15f, 1), With(Node(2200, [Moving("NodeSpin", 0.1f, 1), Moving("NodeSpeed", 0.07f, 2)]), Map(0, 1, -1, 1))), Map(0, 0, 0, 5)),
            // An action that has too much, and one that the schema doesn't know
            Basic([.. Particles(0.1f, 1, Sprite()), new FxrAction { Type = 60, Fields1 = Enumerable.Range(0, 50).Select(i => (uint)i).ToList() }, new FxrAction { Type = 9999 }]),
        ],
        new FxrState { Conditions = { When(-3, 1, 0, 1, 2), When(-1, 0, 7, 0, 3), When(-1, 0, 1, When(-1, 0, 0, 0, 0).Right.FloatValue, 0), When(-2, 0, 3, 1, 1) } },
        new FxrState { Conditions = { When(-3, 1, 2, 0, -2), When(-3, 2, 0, 1, 1), When(-3, 1, 0, 2, 3) } },
        new FxrState { Conditions = { When(-3, 1, 0, 0, 1), When(-3, 2, 3, -1, 7) } },
        new FxrState { Conditions = { When(-3, 1, 0, 3, -1) } });
        new Run(this, name, 61).Step(8).Snap().External(1, 1).Camera(0, 0, 7).Step(8).External(1, 0).Step(8).Snap().External(1, 2).Camera(20, 0, 0).Step(8).External(1, 0).Step(8).Snap()
            .External(1, 3).Step(1).External(1, 0).Step(8).Snap().Done();
        new Run(this, name, 62).Camera(0, 3, 4).Step(8).External(2, 1).Step(6).External(2, 0).Step(6).Snap().External(1, -1).Step(3).Snap().Done();
        new Run(this, name, 63).External(1, 1).External(2, -2).Step(4).Snap().Step(10).Snap().Terminate().Step(1).Snap().Done();
    }

    private void Trails(FxrGame game)
    {
        var nodes = new List<FxrNode>();
        for (int i = 0; i < 12; i++)
            nodes.Add(Basic(
                Act("StaticNodeTransform", "offset", V(i % 4, 0, 0), "rotation", V(i * 30, 0, 0)), Act("PeriodicEmitter", "interval", 0.3f), Act("CircularSpread", "angle", 40),
                Act("ParticleAttributes", "duration", 0.7f, "attachment", i % 2), Act("ParticleModifier", "speed", 3, "color", new[] { 1, 0.5f, 1, 1 }), Act("ParticleAcceleration", "gravity", 3),
                Act(i % 5 == 4 ? "LegacyTracer" : "Tracer", "texture", i, "orientation", i % 7, "concurrentSegments", i % 3 == 0 ? 4 : 50, "segmentInterval", i % 4 * 0.05f, "segmentDuration", i % 3 == 1 ? 0.25f : 2,
                    "attachedUV", i % 2, "width", 0.3f, "widthMultiplier", Line(1, 0.2f, 0.7f), "startFadeEndpoint", i % 3 * 40, "endFadeEndpoint", i % 4 * 20, "color1", new[] { 1, 1, 0.4f, 0.8f },
                    "textureFraction", 0.3f, "speedU", 0.5f, "varianceV", i % 2 * 0.7f, "alphaThreshold", 20, "frameIndex", i, "columns", i, "totalFrames", 3 * i),
                // Only the first tracer counts for the points
                i == 3 ? Act("Tracer", "segmentInterval", 0, "concurrentSegments", 1) : null, i == 2 ? Act("QuadLine", "length", 2, "width", 0.2f) : null));
        File(game, "trails", nodes);
        new Run(this, "trails", 71).Step(10).Snap().Step(17).Snap().Done();
        new Run(this, "trails", 72).Motion(2).Step(25, 0.021f).Snap().Terminate().Step(5).Snap().Done();
    }

    /// <summary>What each appearance does with its own fields, one particle each.</summary>
    private void Looks(FxrGame game)
    {
        var nodes = new List<FxrNode>();
        void Add(string name, int i, params object[] values)
        {
            // ER has all but light shafts
            if (game == FxrGame.ER != (name != "LightShaft"))
                return;
            nodes.Add(Basic(
                Act("StaticNodeTransform", "offset", V(i % 5, i % 3, 0), "rotation", V(i * 25, i * 70, 0)), Act("OneTimeEmitter"), Act("PointEmitterShape", "direction", i is 1 or 2 ? 4 : 0), Act("CircularSpread", "angle", 9),
                Act("ParticleSpeed", "speed", 1), Act("ParticleAttributes", "attachment", i / 2 % 2), Act(name, values)));
        }
        for (int i = 0; i < 6; i++)
        {
            Add("Distortion", i, "mode", i - 1, "shape", i % 4, "orientation", i, "normalMap", i, "mask", 3, "intensity", 0.4f, "stirSpeed", 50, "radius", 0.8f, "normalMapOffsetU", 0.3f, "normalMapSpeedU", 0.2f,
                "normalMapSpeedV", Line(0, 1, 2), "normalMapScaleV", 3, "scaleVariationX", 0.5f, "color", new[] { 0.5f, 1.4f, 1, 0.7f });
            Add("RadialBlur", i, "iterations", 3 * i, "blurRadius", 0.1f * i, "width", 2, "height", Line(0, 3, 2), "uniformScale", i % 2, "mask", 7);
            Add("BillboardEx", i, "columns", i - 1, "totalFrames", 4 * (i - 1), "orientation", i, "interpolateFrames", i % 2, "frameIndex", 2.5f, "frameIndexOffset", 1, "scaleVariationY", 0.2f * i);
            Add("Model", i, "model", i, "orientation", i, "loopAnimation", i % 2, "animationSpeed", 0.7f * i, "scaleVariationX", 0.3f, "scaleVariationZ", 0.6f, "uniformScale", i / 3, "blendMode", i,
                "angularSpeedY", 40, "speedU", 0.3f, "speedMultiplierV", 2, "speedV", 0.5f, "sizeY", 2);
            Add("RichModel", i, "model", i, "orientation", 6 - i, "loopAnimation", 1, "animationSpeed", 0.7f * i, "scaleVariationY", 0.3f, "rotationX", 20, "sizeX", 0.5f);
            Add("LightShaft", i, "texture", 1, "layers", i == 3 ? 2 : 2 * i + 1, "width", i == 3 ? -2 : 2, "color1", new[] { 1, 0, 0.5f, 1 }, "color2", new[] { 0, 1, 0.2f, 0.4f }, "color3", new[] { 1, 1, 0, 0.9f }, "unk_ds3_f1_4", i);
            var flare = new List<object> { "sourceSize", 2 };
            for (int k = 1; k <= 4; k++)
                flare.AddRange([$"layer{k}", k, $"layer{k}Count", 4 - k + i, $"layer{k}Reflection", (i + k) % 3, $"layer{k}Offset", k - 2.5f, $"layer{k}OffsetVariation", 0.25f * i, $"layer{k}AttenuationRadius", k == 3 ? -1 : 2,
                    $"layer{k}UniformScale", k % 2, $"layer{k}ScaleVariationX", k > 2 ? 1 : 0.4f, $"layer{k}ScaleVariationY", k == 2 ? 1 : 0.7f, $"layer{k}ColorMultiplier", new[] { 1, 1, 0.5f, 0.8f }, $"layer{k}Height", 2]);
            Add("LensFlare", i, flare.ToArray());
            Add("GPUStandardParticle", i, "emitterShape", i, "emitterSize", V(2, 3, 4), "emitterRotation", V(0, 30, i * 20), "emitterDistribution", i * 0.15f, "emissionParticleCount", 3, "emissionIntervalMin", 0.3f,
                "emissionIntervalMax", 0.5f, "particleDuration", 1, "columns", 2, "totalFrames", 4, "randomTextureFrame", i % 2, "maxFrameIndex", i / 2, "particleGravity", 2);
        }
        var name = $"looks_{game}";
        File(game, name, nodes);
        new Run(this, name, 91).Step(20, 0.1f).Snap().Done();
        new Run(this, name, 92).Motion(2).Step(5, 0.1f).Snap().Done();
    }

    /// <summary>What lies right at a limit that the code tests for, or beyond what the other effects have.</summary>
    private void Edges()
    {
        _game = FxrGame.ER;
        // Emits one particle, which goes up for a direction of 1 and down for 2
        FxrNode One(float[] offset, int direction, params FxrAction[] more) => Basic(
            [Act("StaticNodeTransform", "offset", offset), Act("OneTimeEmitter"), Act("PointEmitterShape", "direction", direction), Act("ParticleAttributes", "attachment", 0), .. more]);
        FxrAction Speed(float speed, float multiplier = 1, float gravity = 0) => Act("ParticleSpeed", "speed", speed, "speedMultiplier", multiplier, "gravity", gravity);
        FxrAction Emissions(params object[] more) => Act("GPUStandardParticle", [.. more, "emissionParticleCountMax", 1, "particleSpeedMax", V(1, 2, 3)]);
        var bright = new[] { 1.5f, 1.4f, 0.5f, 1 };

        int fading = 1000 + _effects.Count;
        File(_game, "fading", [Basic([Act("FadeTermination", "duration", 0.5f), .. Particles(0.1f, 0.3f, Sprite())])]);
        File(_game, "edges",
        [
            // A crossed trail and others along a movement that is only speed and gravity
            One(V(0, 1, 0), 1, Speed(0.5f, 1, 3), Act("Tracer", "orientation", 4, "width", 0.3f), Act("QuadLine", "length", 2), Act("Model", "orientation", 2, "sizeY", 2)),
            // Hardly moves
            One(V(1, 0, 0), 1, Act("ParticleModifier", "speed", 0.0001f), Act("ParticleAcceleration"), Act("Line", "length", -2, "startColor", bright, "endColor", bright)),
            // Right under the eye, and nearly there
            One(V(Eye.X, 0, Eye.Z), 2, Act("QuadLine"), Act("Model", "orientation", 4)), One(V(Eye.X + 0.005f, 0, Eye.Z), 2, Act("Model", "orientation", 4)),
            One(V(0, 0, 1), 0, Act("Model", "sizeX", 0, "sizeY", 0, "sizeZ", 0), Act("MultiTextureBillboardEx", "layer1Color", bright, "layer2Color", bright, "layer3Color", new[] { float.NaN, -1, 2, 1 }),
                Act("PointLight", "diffuseColor", new[] { 1, -1, 0.5f, 1 }, "radius", 0), Act("SpotLight", "far", 0, "radiusX", 0, "radiusY", 0),
                Act("LensFlare", "layer1", 1, "layer1Count", 1, "layer1Reflection", 1, "layer1Offset", 0, "layer1AttenuationRadius", 2, "layer2", 1, "layer2Width", 0)),
            // Turned by a number that is none, and so fast that it is infinitely far away
            Basic(Act("StaticNodeTransform", "rotation", V(float.NaN, 0, 0)), Act("OneTimeEmitter"), Act("ParticleAttributes", "attachment", 0), Act("QuadLine", "length", 0), Sprite()),
            One(V(2, 0, 0), 6, Act("CircularSpread", "angle", 30), Speed(3e38f, 10), Sprite()),
            Basic(Emissions("limitEmissionCount", 1, "emissionCountLimit", 0, "particleDuration", 2)), Basic(Emissions("limitEmissionCount", 1, "emissionCountLimit", 2, "particleDuration", 2, "particleGravity", 3e38f)),
            Basic(Emissions("emissionIntervalMin", 0, "emissionIntervalMax", 0, "particleDuration", 0)),
            Basic(Attributes(0.2f), Emissions("emissionIntervalMin", 0, "emissionIntervalMax", 0, "particleDuration", 2, "particleRandomTurns", 1, "particleRandomTurnAngle", 90, "particleRandomTurnIntervalMax", 0.1f, "particleAccelerationMax", V(3, 2, 1),
                "particleSizeMultiplier", 0.5f, "particleSizeXMax", 2, "particleGrowthAccelerationXMin", 1, "particleGrowthAccelerationXMax", 2, "particleGrowthAccelerationYMax", 2)),
            // It moves by the threshold in each step of 0.25 seconds
            Basic(Act("NodeSpeed", "speedZ", 2), Act("EqualDistanceEmitter", "threshold", 0.5f), Act("ParticleAttributes", "duration", 0.6f), Sprite()),
            Basic(Act("OneTimeEmitter"), Act("ParticleAttributes", "duration", 9), Act("WindForce", "shape", 0, "force", 3), Act("FadeTermination", "duration", 0.6f)),
            Proxy(fading), Levels([Act("StaticNodeTransform", "offset", V(5, 0, 0)), Act("LevelsOfDetailThresholds", "threshold1", 1, "threshold2", 2, "threshold3", 9)], Basic(Sprite()), Basic(Sprite())),
            // Its own actions come before those of its config
            With(Basic([.. Particles(0.2f, 0.6f), Act("QuadLine")]), Act("ParticleAttributes", "duration", 0.1f), Sprite(), Speed(2)),
        ],
        new FxrState { Conditions = { When(-1, 0, 3, 0.25f, 1) } });
        new Run(this, "edges", 95).Step(5).Snap().Step(10).Snap().Terminate().Step(10).Snap().Terminate().Step(12).Snap().Done();
        new Run(this, "edges", 96) { IsShort = true }.Step(4, 0.25f).Snap().Step(1, 0.5f).Step(3, 0.01f).Snap().Done();
    }

    /// <summary>Every action of a game without any value, so that all have their defaults. The tests make the same.</summary>
    private void Bare(FxrGame game)
    {
        var actions = _schema.Actions.Values.Where(a => a.Layouts.TryGetValue(game, out var l) && !l.Fallback).OrderBy(a => a.Type);
        var slots = actions.GroupBy(a => a.Slot).Select(slot => slot.Select(a => a.Type).ToArray()).ToList();
        // Each node has the next action for each slot. The first emitter and appearance are for those that have none left.
        var nodes = Enumerable.Range(0, slots.Max(slot => slot.Length)).Select(i => slots.Where(slot => i < slot.Length).Select(slot => slot[i]).ToList()).ToList();
        var emitters = _types.Where(t => t.Key.EndsWith("Emitter")).Select(t => t.Value).ToHashSet();
        foreach (var node in nodes.Where(node => !node.Any(emitters.Contains)))
            node.Add(_types["OneTimeEmitter"]);

        var file = FXR.Create(game, 1000 + _effects.Count);
        file.Root.Children = nodes.Select(node => Basic(node.Select(type => new FxrAction { Type = (short)type }).ToArray())).ToList();
        var name = $"bare_{game}";
        _effects.Add(new Effect(name, game, file, $",\"actions\":{List(nodes.Select(List))}"));
        new Run(this, name, 97) { IsShort = true }.Motion(2).Wind(1, 0, 0).Step(3).Snap().Step(10, 0.1f).Snap().Terminate().Step(2).Snap().Done();
    }

    #endregion

    #region Random effects

    private int _nextAppearance;

    /// <summary>A value that something can be seen with, for a field or a property. Null to leave it out.</summary>
    private Func<int, float> RangeOf(string name)
    {
        bool Has(params string[] parts) => parts.Any(p => name.Contains(p, StringComparison.OrdinalIgnoreCase));
        Func<int, float> In(double min, double max) => _ => Float(min, max);
        if (name is "unk_ds3_f1_3" or "unk_ds3_f1_4") return In(0, 3);
        if (name == "unk_ds3_f2_10") return In(-1, 4);
        if (name.StartsWith("unk")) return null;
        if (name is "offsetVariation" || Has("scaleVariation", "OffsetVariation")) return Chance(0.4) ? _ => 1 : In(0.2, 1);
        if (Has("colorMin")) return In(-0.3, 0);
        if (Has("colorMax")) return In(0, 0.3);
        if (Has("color")) return c => c == 3 ? Float(0.3, 1) : Float(-0.1, 1.3);
        if (Has("multiplier")) return In(0.3, 1.6);
        if (Has("distribution")) return In(-1, 1);
        if (Has("threshold") && Has("alpha")) return In(0, 200);
        if (Has("threshold")) return In(0.05, 0.5);
        if (Has("distance")) return Chance(0.5) ? _ => -1 : In(0, 20);
        if (Has("maxTurnAngle", "randomTurnAngle")) return In(0, 90);
        if (Has("angular", "rotation")) return In(-180, 180);
        if (name.StartsWith("angle")) return In(0, 100);
        if (Has("follow")) return In(-0.2, 1.2);
        if (Has("growth", "acceleration")) return In(-1.5, 1.5);
        if (name is "gravity" or "particleGravity") return In(-3, 8);
        if (Has("speed", "offset", "translation")) return In(-2, 2);
        if (Has("particleDuration")) return In(0.3, 1.2);
        if (Has("segmentInterval")) return Chance(0.5) ? _ => 0 : In(0.02, 0.1);
        if (Has("segmentDuration")) return In(0.2, 1);
        if (Has("interval")) return In(0.04, 0.3);
        if (Has("endpoint")) return In(0, 100);
        if (Has("size", "width", "height", "radius", "length", "scale", "apothem", "far")) return In(0.2, 3);
        if (Has("force")) return In(-3, 3);
        return In(-1, 3);
    }

    private double IntOf(string name, FxrPropDef prop)
    {
        if (prop?.Enum != null && _schema.Enums.TryGetValue(prop.Enum, out var members) && Chance(0.9))
            return members.Members[_random.Next(members.Members.Count)].Value;
        return name switch
        {
            "concurrentSegments" => _random.Next(1, 9),
            "columns" => _random.Next(0, 5),
            "totalFrames" => _random.Next(0, 17),
            "emissionParticleCount" => _random.Next(1, 5),
            "emissionParticleCountMin" => _random.Next(-2, 1),
            "emissionParticleCountMax" => _random.Next(0, 3),
            "emissionCountLimit" or "concurrentEmissionsLimit" => _random.Next(1, 7),
            "layers" => _random.Next(1, 5),
            "maxFrameIndex" => _random.Next(0, 12),
            _ when name.EndsWith("Count") => _random.Next(0, 4),
            _ when name.StartsWith("threshold") => _random.Next(1, 4) + 4 * (name[^1] - '0'),
            _ => _random.Next(-1, 6),
        };
    }

    private Curve RandomValue(string name, int components)
    {
        Func<int, float> value = name switch
        {
            "perEmission" => _ => Float(0.6, 2.4),
            "totalEmissions" or "maxConcurrent" => Chance(0.6) ? _ => -1 : _ => _random.Next(1, 12),
            "duration" => Chance(0.3) ? _ => -1 : _ => Float(0.2, 1.4),
            "interval" when Chance(0.1) => _ => _random.Next(-1, 1),
            _ => RangeOf(name),
        };
        if (value == null)
            return null;
        var curve = name is "duration" or "totalEmissions" ? new FxrCurve { Function = Function.Constant, Constant = [value(0)] } : RandomCurve(components, value);
        var modifiers = Chance(0.25) ? new[] { RandomModifier(curve.ValueType) } : [];
        return new Curve(curve, modifiers);
    }

    private FxrAction RandomAction(string name)
    {
        var action = Act(name);
        if (action == null)
            return null;
        var view = new FxrActionView(_schema, action, _game);
        double density = Pick(0.15, 0.4, 0.75);
        foreach (var field in view.Layout.Fields1.Concat(view.Layout.Fields2).DistinctBy(f => f.Name))
        {
            // What is at the end isn't in the file unless it is set
            if (!Chance(density) || field.Name.StartsWith("unk") && field.Name is not ("unk_ds3_f1_3" or "unk_ds3_f1_4" or "unk_ds3_f2_10"))
                continue;
            if (field.Type == FxrFieldType.Bool)
                view.SetValue(field.Name, [_random.Next(2)]);
            else if (field.Type == FxrFieldType.Int)
                view.SetValue(field.Name, [IntOf(field.Name, field.Prop)]);
            else if (field.Name == "delay")
                view.SetValue(field.Name, [Chance(0.6) ? 0 : Float(0, 0.4)]);
            else if (RangeOf(field.Name) is { } range)
                view.SetValue(field.Name, Enumerable.Range(0, field.Words).Select(c => (double)range(c)).ToArray());
        }
        foreach (var property in view.Layout.Properties1.Concat(view.Layout.Properties2))
        {
            bool isNeeded = property is "interval" or "perEmission" || name == "ParticleAttributes";
            if (isNeeded || Chance(density * 0.7))
                if (RandomValue(property, view.Describe(property)?.Components ?? 1) is { } value)
                    SetValue(view, property, value);
        }
        if (name == "SelectRandomNode")
            view.SetSection10("weights", Enumerable.Range(0, _random.Next(1, 5)).Select(_ => _random.Next(0, 5)).ToList());
        return action;
    }

    private FxrAction RandomSlot(string slot, double chance = 1)
    {
        var names = _schema.Actions.Values.Where(a => a.Slot == slot && a.Layouts.TryGetValue(_game, out var l) && !l.Fallback).Select(a => a.Name).ToList();
        return names.Count > 0 && Chance(chance) ? RandomAction(names[_random.Next(names.Count)]) : null;
    }

    private FxrConfig RandomConfig(bool isEmitter)
    {
        var actions = new List<FxrAction>
        {
            RandomSlot("NodeAttributes"), RandomSlot("NodeTransform", 0.6), RandomSlot("NodeMovement", 0.5), RandomSlot("Emitter", 0.97), RandomSlot("EmitterShape", 0.9),
            RandomSlot("DirectionSpread", 0.7), RandomSlot("NodeForceMovement", 0.3), RandomSlot("Termination", 0.6),
        };
        if (isEmitter)
        {
            actions.Add(RandomSlot("NodeSelector"));
            return Config(actions.ToArray());
        }
        actions.AddRange([RandomSlot("ParticleModifier", 0.7), RandomSlot("ParticleAttributes"), RandomSlot("ParticleMovement", 0.7), RandomSlot("ParticleForceMovement", 0.4)]);
        // Each game has every appearance
        var appearances = _schema.Actions.Values.Where(a => a.Slot == "Appearance" && a.Name != "WaterInteraction" && a.Layouts.TryGetValue(_game, out var l) && !l.Fallback).ToList();
        for (int i = Chance(0.25) ? 2 : 1; i > 0; i--)
            actions.Add(RandomAction(appearances[_nextAppearance++ % appearances.Count].Name));
        return Config(actions.ToArray());
    }

    private FxrNode RandomNode(int depth, int states)
    {
        double kind = _random.NextDouble();
        if (kind < 0.08)
            return Proxy(1000 + _random.Next(_effects.Count + 2));
        FxrNode node;
        FxrNode[] Children(int count) => Enumerable.Range(0, count).Select(_ => RandomNode(depth + 1, states)).ToArray();
        if (depth < 2 && kind < 0.35)
            node = Node(2202, [RandomConfig(true)], Children(_random.Next(1, 3)));
        else if (depth < 2 && kind < 0.45)
            node = Levels([RandomAction("LevelsOfDetailThresholds"), RandomSlot("NodeTransform", 0.5)], Children(2));
        else
            node = Node(2200, [RandomConfig(false)], Children(depth < 2 && Chance(0.15) ? 1 : 0));
        if (states > 1 && Chance(0.3))
            With(node, Map(Enumerable.Range(0, states).Select(_ => _random.Next(-1, node.Configs.Count)).ToArray()));
        return node;
    }

    private FXR RandomEffect(int id)
    {
        var file = FXR.Create(_game, id);
        int states = _random.Next(1, 4);
        file.States = Enumerable.Range(0, states).Select(i => new FxrState()).ToList();
        for (int i = 0; i < states && states > 1; i++)
            file.States[i].Conditions.Add(When(Pick<short>(-1, -1, -3), 1, 3, 0.4f, i));
        for (int i = 0; i + 1 < states; i++)
            file.States[i].Conditions[0] = new FxrStateCondition { Operator = 3, TargetState = i + 1, Left = new FxrOperand { Type = -4, HasValue = true, FloatValue = Float(0.2, 0.7) }, Right = new FxrOperand { Type = -1 } };
        file.Root.Children = Enumerable.Range(0, _random.Next(1, 4)).Select(_ => RandomNode(0, states)).ToList();
        return file;
    }

    private void RandomEffects()
    {
        _random = new Random(4);
        for (int i = 0; i < 40; i++)
        {
            _game = Games[i % Games.Length];
            var name = $"random_{i}";
            int appearance = _nextAppearance;
            while (true)
            {
                var file = RandomEffect(1000 + _effects.Count);
                Save(_game, name, file);
                if (IsInteresting(name) && _effects[^1].File.Write().Length < 12000)
                    break;
                _effects.RemoveAt(_effects.Count - 1);
                _nextAppearance = appearance;
            }

            float dt = Pick(Tick, 1 / 60f, 0.03125f, 0.05f);
            int steps = (int)(0.6f / dt);
            var run = new Run(this, name, (uint)_random.Next()) { IsShort = i % 4 != 0 }.Limits(300, 150, 3, 20).External(1, Float(0, 1)).External(2, Float(0, 1)).External(70200, Float(0, 1)).Camera(Float(-9, 9), 1, Float(-9, 9));
            if (Chance(0.5)) run.Motion(_random.Next(1, 3));
            if (Chance(0.3)) run.Wind(Float(-2, 2), 0, Float(-2, 2));
            run.Step(steps, dt).Snap();
            if (Chance(0.4)) run.Hide(_random.Next(1, 9), _random.Next(1, 9)).Camera(0, 0, 0);
            run.Step(steps, dt).Snap().Terminate().Step(3, dt).Snap().Step(20, 0.1f).Done();
        }
    }

    /// <summary>Whether an effect shows something, and isn't too large for the tests.</summary>
    private bool IsInteresting(string name)
    {
        var run = new Run(this, name, 1).Limits(300, 150, 3, 20).Motion(2).External(1, 0.5f);
        int seen = 0;
        for (int i = 0; i < 40; i++)
        {
            run.Step(1);
            var particles = new List<FxParticleOutput>();
            run.Effect.CollectParticles(particles);
            seen += particles.Count + run.Effect.Root.VisibleDescendants().Sum(n => n.GpuSystems.Values.Sum(s => s.Particles.Count));
            if (run.Context.NodeCapHits > 0 || run.Effect.AllNodes().Count() > 60 || run.Context.ParticleCount > 90)
                return false;
        }
        return seen > 60;
    }

    #endregion

    #region Strange values

    /// <summary>Every number of the actions, in the order of the file: the fields, then the properties with their modifiers.</summary>
    private static List<(List<uint> List, int Index)> Words(FXR file)
    {
        var words = new List<(List<uint>, int)>();
        void Add(List<uint> list) => words.AddRange(Enumerable.Range(0, list.Count).Select(i => (list, i)));
        void Property(FxrProperty p)
        {
            Add(p.Fields);
            foreach (var m in p.Modifiers)
            {
                Add(m.Fields);
                m.Properties.ForEach(Property);
            }
        }
        void Actions(List<FxrAction> actions)
        {
            foreach (var a in actions)
            {
                Add(a.Fields1);
                Add(a.Fields2);
                a.Properties1.ForEach(Property);
                a.Properties2.ForEach(Property);
            }
        }
        void Walk(FxrNode node)
        {
            Actions(node.Actions);
            node.Configs.ForEach(c => Actions(c.Actions));
            node.Children.ForEach(Walk);
        }
        Walk(file.Root);
        return words;
    }

    private void Strange()
    {
        _runs.Clear();
        _random = new Random(5);
        var effects = _effects.Where(e => e.Name.StartsWith("random") || e.Name is "forces" or "trails" or "states" or "movement_DS3" or "emitters_ER").ToList();
        int skipped = 0;
        for (int i = 0; i < 160; i++)
        {
            var effect = effects[i % effects.Count];
            var file = FXR.Read(effect.File.Write());
            var words = Words(file);
            var edits = new List<string>();
            for (int n = _random.Next(1, 5); n > 0; n--)
            {
                int at = _random.Next(words.Count);
                var (list, index) = words[at];
                list[index] = _random.Next(6) switch
                {
                    0 => (uint)_random.NextInt64(1L << 32),
                    1 => Pick(0x7FFFFFFFu, 0x80000000u, 0xFFFFFFFFu, 100000u, 70000u, 5u),
                    _ => BitConverter.SingleToUInt32Bits(Special(_random)),
                };
                edits.Add($"[{at},{list[index]}]");
            }
            if (IsLeftOut(FxEffectDef.Build(_schema, effect.Game, file).Root))
            {
                skipped++;
                continue;
            }
            var run = new Run(this, effect.Name, (uint)_random.Next(), $"\"edits\":{List(edits)},", null, file) { IsShort = true };
            try
            {
                run.Limits(150, 80, 3, 8).Motion(i % 3).External(1, 0.5f).Step(12).Snap().Step(12, 0.05f).Terminate().Step(3).Snap();
            }
            catch (Exception e)
            {
                Console.WriteLine($"{run}: {e.Message}");
                skipped++;
                continue;
            }
            // C# counts nodes that are gone, so its limit is another one
            if (run.HasLeaked && run.Context.NodeCapHits > 0)
                skipped++;
            else
                run.Done();
        }
        Console.WriteLine($"{_runs.Count} runs with strange values, {skipped} left out");
        Lines("strange.json", _runs);
    }

    /// <summary>C# takes minutes for the ones that emit too often.</summary>
    private static bool IsLeftOut(FxNodeDef node)
    {
        bool Often(FxConfigDef config)
        {
            for (int i = 0; i < 400 && config.PerEmission != null; i++)
                if (config.PerEmission.Scalar(new FxEvalContext { ActiveTime = i / 200f, Seed = (uint)i * 7919, External = id => id == 1 ? 0.5f : 0 }) > 200)
                    return true;
            return false;
        }
        // FxrActionView.GetValue rounds large integers, as they are floats for a moment
        bool IsRounded(FxConfigDef config) => config.GpuSystems.Any(g => Math.Abs((long)g.GpuParticles.PerEmission) > 1 << 24);
        // Turbulence that changes over a tiny distance makes much of the smallest differences
        bool IsChaotic(FxConfigDef config) => config.Forces.Any(f => f.Kind == FxForceKind.Turbulence && !(f.NoiseScale > 0.1f));
        return node.Configs.Any(c => IsChaotic(c) || Often(c) || IsRounded(c)) || node.Children.Any(IsLeftOut);
    }

    #endregion

    #region What only the older formats have

    private void OlderFormats()
    {
        _runs.Clear();
        FxConfigDef Particles(float interval, float life) => new()
        {
            Emitter = FxEmitterKind.Periodic,
            Interval = FxValue.Constant(interval),
            ParticleDuration = FxValue.Constant(life),
            Appearances = { new FxAppearanceDef { Name = "Sprite", Billboard = new FxBillboardDef { Kind = FxBillboardKind.PointSprite, Size = FxValue.Constant(2) } } },
        };
        FxNodeDef Basic(FxConfigDef config) => new() { Kind = FxNodeKind.Basic, Configs = { config } };
        FxNodeDef Root(params FxNodeDef[] children) => new() { Kind = FxNodeKind.Root, Children = children.ToList() };

        // An effect that is part of another. Its emitter stops, and its state ends it.
        FxEffectDef Part(float emissionTime, float end)
        {
            var config = Particles(0.1f, 0.25f);
            config.EmissionTime = FxValue.Constant(emissionTime);
            config.Duration = FxValue.Constant(2);
            return new FxEffectDef { Id = 7, Root = Root(Basic(config)), StateLogic = e => e.StateTime >= end ? -1 : null };
        }
        FxNodeDef Inline(FxEffectDef part) => new() { Kind = FxNodeKind.Proxy, ProxyDef = part };

        var timed = Basic(Particles(0.2f, 0.3f));
        timed.Configs[0].Duration = FxValue.Constant(0.5f);
        var outer = new FxEffectDef
        {
            Id = 6,
            Root = Root(Inline(Part(0.35f, 0.6f)), Inline(Part(-1, 0.9f)), timed),
            StateLogic = e => e.Root.ChildrenMade && e.Root.Children.All(c => c.Expired || c.Proxy is { Finished: true }) ? -1 : null,
        };
        new Run(this, "parts", 81, "", outer).Step(12).Snap().Step(12).Snap().Step(30).Snap().Done();

        // Stays in state 0 for some time, then goes to 1 by an external value, and ends when all children are gone
        var ending = Particles(0.1f, 0.2f);
        ending.TotalEmissions = FxValue.Constant(5);
        ending.Offset = new Vector3(0, 1, 0);
        var states = new FxEffectDef
        {
            Id = 5,
            Root = Root(new FxNodeDef { Kind = FxNodeKind.Basic, Configs = { Particles(0.3f, 0.2f), ending }, StateMap = new() { 0, 1 } }),
            StateLogic = e => e.State switch
            {
                0 when e.StateTime > 0.25f && e.Time < 100 && e.External(3) >= 2 => 1,
                0 => 0,
                1 when e.Root.ChildrenMade && e.Root.Children.All(c => c.Dead) => -1,
                1 => Vector3.Distance(e.Context.CameraPosition, e.World.Translation) > 50 ? 2 : null,
                2 => -1,
                _ => null,
            },
        };
        new Run(this, "states", 82, "", states).Step(10).External(3, 2).Step(3).Snap().Step(30).Snap().Done();
        new Run(this, "states", 83, "", states).External(3, 5).Step(12).Snap().Camera(60, 0, 0).Step(2).Snap().Step(9).Snap().Done();

        // GPU particles that start with any rotation in a range, as in BB, and a model of an older format
        var gpu = new FxAppearanceDef
        {
            Name = "Gpu",
            GpuParticles = new FxGpuParticleDef
            {
                PerEmission = 2, IntervalMin = 0.1f, IntervalMax = 0.2f, Duration = 0.6f, RotationRanges = true, RotationMinZ = -20, RotationMaxZ = 90, AngularSpeedMinZ = 5, AngularSpeedMaxZ = 50,
                Speed = new Vector3(1, 2, 3), EmitterSize = new Vector3(1, 1, 2), Gravity = FxValue.Constant(2),
            },
        };
        var models = Particles(0.2f, 0.5f);
        models.Appearances.Clear();
        models.Appearances.Add(gpu);
        models.GpuSystems.Add(gpu);
        models.ParticleMove = FxParticleMoveKind.Speed;
        models.ParticleMoveSpeed = FxValue.Constant(2);
        for (int i = 0; i < 6; i++)
            models.Appearances.Add(new FxAppearanceDef { Name = "Model", Model = new FxModelDef { Model = 3, Orientation = i == 3 ? 7 : i, ColouredByEffect = true, AngularSpeed = new FxValue[6], SizeY = FxValue.Constant(2), VariationZ = 0.5f } });
        new Run(this, "models", 84, "", new FxEffectDef { Id = 4, Root = Root(Basic(models)), StateLogic = _ => null }).Motion(2).Step(20).Snap().Done();

        // Values that are missing, in the first six nodes nearly all of them and in the others those that change another
        FxNodeDef Missing(int i)
        {
            FxValue Of(float value) => i < 6 ? null : FxValue.Constant(value);
            FxValue[] spin = [Of(50), null, null, FxValue.Constant(2), Of(-20), null];
            var config = new FxConfigDef
            {
                Emitter = (FxEmitterKind)(i % 3 + 1), Shape = (FxShapeKind)(i % 6), Spread = (FxSpreadKind)(i % 4), NodeMove = (FxNodeMoveKind)(i % 3), NodeSpin = i % 2 == 0 ? spin : null,
                ParticleMove = (FxParticleMoveKind)((i + 1) % 3), NodeForceMove = (FxNodeMoveKind)(i / 2 % 3), ParticleForceMove = (FxParticleMoveKind)(i / 2 % 3), Termination = (FxTerminationKind)(i / 3 % 3),
                ParticleAttachment = i % 2, NodeSpeedZ = Of(1.5f), NodeAccelerationZ = Of(2), ParticleSpeed = Of(1), ParticleMoveSpeed = Of(3), ParticleAcceleration = Of(2), NodeForceValue = Of(1.5f),
                ParticleForceValue = Of(0.7f), ShapeRadius = Of(2), ShapeSizeX = Of(1), ShapeSizeY = Of(3), Offset = new Vector3(i, 0, 0),
            };
            void Add(FxAppearanceDef appearance) => config.Appearances.Add(appearance);
            Add(new() { Name = "Billboard", Billboard = new() { Kind = (FxBillboardKind)(i % 5), AngularSpeed = i % 2 == 0 ? spin : null } });
            if (i % 6 == 0) Add(new() { Name = "Tracer", Tracer = config.Tracer = new() });
            if (i % 6 == 1) Add(new() { Name = "Line", Line = new() { Quad = i > 6 } });
            if (i % 6 == 2) Add(new() { Name = "Model", Model = new() { AngularSpeed = spin, SpeedU = Of(1), SpeedV = Of(2), ColouredByEffect = true } });
            if (i % 6 == 3) Add(new() { Name = "Light", Light = new() { Spot = i > 6 } });
            if (i % 6 == 4) Add(new() { Name = "Flare", LensFlare = new() { Layers = { [1] = new() { Texture = 1 } } } });
            if (i % 6 == 4) Add(new() { Name = "Shaft", LightShaft = new() });
            if (i % 6 == 5)
            {
                Add(new() { Name = "Gpu", GpuParticles = new() { Spark = i > 6, RandomTurns = i > 6 } });
                config.GpuSystems.Add(config.Appearances[^1]);
            }
            if (i < 3)
            {
                Add(new() { Name = "Force", Force = new() { Kind = (FxForceKind)i } });
                config.Forces.Add(config.Appearances[^1].Force);
            }
            return Basic(config);
        }
        var missing = new FxEffectDef { Id = 3, Root = Root(Enumerable.Range(0, 12).Select(Missing).ToArray()), StateLogic = _ => null };
        new Run(this, "missing", 85, "", missing) { IsShort = true }.Motion(1).Wind(1, 2, 3).Step(50).Snap().Terminate().Step(10).Snap().Done();
        Lines("older.json", _runs);
    }

    #endregion

    #region Definitions

    /// <summary>Whether definitions are written in full, or as a hash of each config.</summary>
    private bool _isInFull;

    /// <summary>What isn't seen in a run: all that the renderers read.</summary>
    private string Definition(FxEffectDef effect)
    {
        var nodes = new List<string>();
        void Walk(FxNodeDef node)
        {
            nodes.Add($"\n{{\"node\":[{(int)node.Kind},{node.Children.Count},{node.ProxyEffectId}],\"map\":{(node.StateMap == null ? "null" : List(node.StateMap))},\"configs\":{List(node.Configs.Select(Definition))}}}");
            node.Children.ForEach(Walk);
        }
        Walk(effect.Root);
        return $"\"id\":{effect.Id},\"states\":{effect.States.Count},\"untyped\":{effect.UntypedActions},\"nodes\":{List(nodes)}";
    }

    private string Definition(FxConfigDef c)
    {
        var numbers = new Row().Add(c.Delay, c.Attachment).Add(c.Offset).Add(c.Rotation).Add(c.OffsetVariance).Add(c.RotationVariance)
            .Add((int)c.NodeMove, (int)c.Emitter, (int)c.Shape, c.Direction, c.EmitInside ? 1 : 0, c.CylinderYAxis ? 1 : 0, (int)c.Spread, c.ParticleAttachment, c.UniformScale ? 1 : 0,
                (int)c.ParticleMove, c.ParticleFollowRotation ? 1 : 0, (int)c.NodeForceMove, (int)c.ParticleForceMove, (int)c.Termination);
        // Which values there are
        bool[] values =
        [
            c.Duration != null, c.NodeSpeedZ != null, c.NodeSpeedMultiplierZ != null, c.NodeAccelerationZ != null, c.NodeAccelerationMultiplierZ != null, c.NodeAccelerationY != null,
            c.NodeTranslation != null, c.NodeSpin != null, c.Interval != null, c.PerEmission != null, c.TotalEmissions != null, c.MaxConcurrent != null, c.Threshold != null, c.ShapeRadius != null,
            c.ShapeSizeX != null, c.ShapeSizeY != null, c.ShapeSizeZ != null, c.ShapeHeight != null, c.ShapeDistribution != null, c.SpreadAngle != null, c.SpreadAngleX != null, c.SpreadAngleY != null,
            c.SpreadDistribution != null, c.ParticleDuration != null, c.ParticleSpeed != null, c.ParticleScaleX != null, c.ParticleColor != null, c.ParticleGravity != null, c.ParticleMoveSpeed != null,
            c.ParticleAcceleration != null, c.ParticleFollowFactor != null, c.NodeForceValue != null, c.ParticleForceValue != null, c.FadeDuration != null,
        ];
        if (!_isInFull)
        {
            IEnumerable<uint> Ints(IEnumerable<int> items) => items == null ? [uint.MaxValue] : items.Select(v => (uint)v).Prepend((uint)items.Count());
            var appearances = c.Appearances.SelectMany(a => a.Name.Select(c => (uint)c).Append(a.IsParticle ? 1u : 0).Concat(Definition(a).Select(BitsOf)));
            return Hash([.. numbers.Select(BitsOf), .. values.Select(v => v ? 1u : 0), .. Ints(c.LodThresholds), .. Ints(c.SelectWeights), .. appearances]);
        }
        return $"{{\"numbers\":{List(numbers)},\"values\":\"{string.Concat(values.Select(v => v ? '1' : '0'))}\",\"levels\":{(c.LodThresholds == null ? "null" : List(c.LodThresholds))}," +
            $"\"weights\":{(c.SelectWeights == null ? "null" : List(c.SelectWeights))},\"appearances\":{List(c.Appearances.Select(a => $"[\"{a.Name}\",{(a.IsParticle ? 1 : 0)},{List(Definition(a))}]"))}}}";
    }

    private static Row Definition(FxAppearanceDef a)
    {
        static float B(bool value) => value ? 1 : 0;
        var row = new Row();
        if (a.Billboard is { } b)
            row.Add(1, (int)b.Kind, b.Texture, b.Layer2, b.Layer3, b.BlendMode, b.Orientation, b.Columns, b.TotalFrames, B(b.InterpolateFrames), B(b.DepthBlend), B(b.UniformScale), B(b.ScaleBeforeRotation),
                B(b.PremultiplyAlpha), b.LayerOpacityMode, B(b.Octagonal), b.ScaleVariationX, b.ScaleVariationY, b.MinFadeDistance, b.MinDistance, b.MaxFadeDistance, b.MaxDistance, b.MinDistanceThreshold,
                b.MaxDistanceThreshold, b.DistortionMode, b.DistortionShape, b.Iterations);
        if (a.Tracer is { } t)
            row.Add(2, t.Texture, t.BlendMode, t.Orientation, t.Columns, t.TotalFrames, t.ConcurrentSegments, t.SegmentInterval, t.SegmentDuration, t.FadeOutTime, B(t.AttachedUV), B(t.PremultiplyAlpha));
        if (a.Line is { } l)
            row.Add(3, B(l.Quad), l.BlendMode);
        if (a.Model is { } m)
            row.Add(4, m.Model, m.Orientation, B(m.UniformScale), m.VariationX, m.VariationY, m.VariationZ, B(m.BlendMode != null), m.BlendModeValue, m.Columns, m.TotalFrames, m.Anibnd, m.Animation,
                B(m.LoopAnimation), m.AnimationSpeed, B(m.IsEffectColoured));
        if (a.Light is { } i)
            row.Add(5, B(i.Spot));
        if (a.Force is { } f)
        {
            row.Add(6, (int)f.Kind, (int)f.Shape, f.ForceMultiplier, f.RandomMin, f.RandomMax, f.NoiseScale, f.SoftRadiusEnabled ? f.SoftRadius : -1);
            row.Add(f.Shape switch
            {
                FxForceShape.Sphere => [f.SphereRadius],
                FxForceShape.Box => [f.BoxSize.X, f.BoxSize.Y, f.BoxSize.Z],
                FxForceShape.Cylinder => [f.CylinderHeight, f.CylinderRadius],
                FxForceShape.SquarePrism => [f.PrismHeight, f.PrismApothem],
                _ => [],
            });
        }
        if (a.LensFlare is { } e)
        {
            row.Add(7, e.BlendMode, e.SourceSize);
            foreach (var layer in e.Layers.Where(layer => layer != null))
                row.Add(layer.Texture, layer.Count, B(layer.UniformScale), layer.ScaleVariationX, layer.ScaleVariationY, layer.Reflection, layer.Offset, layer.OffsetVariation, layer.AttenuationRadius)
                    .Add(layer.ColorMultiplier);
        }
        if (a.LightShaft is { } s)
            row.Add(8, s.Texture, s.BlendMode, s.Layers, s.Spread, s.Weight);
        if (a.GpuParticles is { } g)
        {
            row.Add(9, B(g.Spark), g.Shape).Add(g.EmitterSize).Add(g.EmitterRotation).Add(g.Distribution, g.PerEmission, g.PerEmissionMin, g.PerEmissionMax, g.IntervalMin, g.IntervalMax,
                g.LimitEmissions ? g.EmissionLimit : -1, g.Duration).Add(g.Offset).Add(g.Speed);
            row.Add(g.Texture, g.BlendMode, g.Columns, g.TotalFrames, g.MaxFrameIndex, B(g.RandomFrame), B(g.Trace), g.TraceLength, g.MinFadeDistance, g.MinDistance, g.MaxFadeDistance, g.MaxDistance,
                g.MinDistanceThreshold, g.MaxDistanceThreshold, g.FollowFactor?.Scalar(default) ?? -9);
        }
        return row;
    }

    #endregion
}
