using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using StudioCore.Editors.HavokEditor;

namespace Smithbox.Parity.HavokPoseLayersFixtures;

/// <summary>
/// Behavior graphs of every SDK that has classes for them, and the layers that the application plays with their
/// animations. The same graph for each game, a file about depth and cycles, and one whose graph data is spread out.
/// </summary>
public sealed class HavokPoseLayers : IFixtureGenerator
{
    /// <summary>The games before DS2S and AC6 have no behavior classes. DS2S has DS3's, and DB has ER's.</summary>
    private static readonly HavokProfile[] Profiles =
        [HavokProfile.BB, HavokProfile.DS3, HavokProfile.SDT, HavokProfile.ER, HavokProfile.NR, HavokProfile.DB_NT];

    /// <summary>Names that only differ in case, none, one beyond ASCII; every type of value; values that floats round.</summary>
    private static readonly (string Name, int Type, int Value)[] Variables =
    [
        ("Blend", Graph.Real, Bits(0.4f)), ("Int", Graph.Int32, 2), ("Start", Graph.Int8, 1), ("Selector", Graph.Int16, 1),
        ("BLEND", Graph.Real, Bits(0.25f)), (null, Graph.Real, Bits(3)), ("Émile", Graph.Real, Bits(0.125f)),
        ("a_10", Graph.Real, Bits(-0.5f)), ("A_2b", Graph.Bool, 1), ("b", Graph.Real, Bits(0.001f)), ("Vector", Graph.Vector4, 1),
        ("Not a number", Graph.Real, Bits(float.NaN)), ("Largest", Graph.Int32, int.MaxValue), ("Tiny", Graph.Real, 1),
        ("Without value", Graph.Real, 0), ("Without type", Graph.Real, 0)
    ];

    private static readonly Dictionary<string, float>[] Overrides =
    [
        new(StringComparer.OrdinalIgnoreCase),
        new(StringComparer.OrdinalIgnoreCase) { ["blend"] = 0.75f, ["START"] = 2.7f, ["Selector"] = 2.9f, ["éMILE"] = 0.5f, ["Unused"] = 1 },
        new(StringComparer.OrdinalIgnoreCase)
        {
            ["Blend"] = -1, ["Start"] = 7, ["Selector"] = -1, ["Int"] = float.NaN, ["Without value"] = 1e30f, ["Without type"] = 0.5f
        }
    ];

    private static readonly JsonSerializerOptions Json = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping, NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals
    };

    public string Crate => "sb-clip";

    public void Generate(Fixtures fixtures)
    {
        // As the application sets it, for the order of the variables
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        // An earlier build of the application (AppBinaries) comes without them
        HavokProfile.ResourceFolder = Path.GetFullPath(Path.Join(fixtures.Directory, "../../../../../src/Havok/Havok.Core/Res"));

        foreach (var profile in Profiles)
        {
            var g = new Graph(profile);
            g.Add(g.Behavior(g.Machine("Root", 0, Scenarios(g).Select((s, i) => g.State(i, s)).ToArray())));
            g.AddData(Variables, infos: Variables.Length - 1, values: Variables.Length - 2);
            // In the file, but not reached from the graph
            g.Add(g.Clip("a000_009999", "Loose"));
            Save(fixtures, profile.Game.ToLowerInvariant(), g, Overrides);
        }

        var deep = new Graph(HavokProfile.ER);
        deep.Add(deep.Behavior(Deep(deep)));
        Save(fixtures, "deep", deep, [Overrides[0]]);

        // A blender that blends in itself. A packfile, since the library reads pointers back to an object as null in tagfiles
        var cycle = new Graph(HavokProfile.DS3);
        var self = cycle.Blender("Cycle", cycle.Child(cycle.Clip("a000_000001", "Around"), 0.5f));
        ((IList)self.GetType().GetField("m_children").GetValue(self)).Add(cycle.Child(self, 0.75f));
        cycle.Add(cycle.Behavior(cycle.Layers("Root", cycle.Layer(self), cycle.Layer(cycle.Clip("a000_000000", "Main")))));
        Save(fixtures, "cycle", cycle, [Overrides[0]]);

        // The first graph has no root, the first data no values, and the names come last
        var spread = new Graph(HavokProfile.SDT);
        spread.Add(spread.Behavior(null));
        spread.Add(spread.Data([("x", Graph.Int32, 5)], 1, null));
        spread.Add(spread.Data([("x", Graph.Real, 6), ("x", Graph.Real, Bits(0.5f))], 2, 2));
        object Bound(string animation, string name, int variable) =>
            spread.Layer(spread.Clip(animation, name), 1, bindings: [("blendingControlData/weight", variable)]);
        spread.Add(spread.Behavior(spread.Layers("Second", Bound("a000_000001", "Under", 0),
            spread.Layer(spread.Clip("a000_000002", "Main")), Bound("a000_000003", "Over", 1))));
        spread.Add(spread.Behavior(spread.Clip("a000_000004", "Third")));
        spread.Add(spread.Names("First", "Second", "Third"));
        spread.Add(spread.Names("Other"));
        Save(fixtures, "spread", spread, [Overrides[0]]);

        var bindings = new Graph(HavokProfile.SDT);
        AddBound(bindings);
        Save(fixtures, "bindings", bindings, [Overrides[0], new(StringComparer.OrdinalIgnoreCase) { ["ss"] = 10, ["I"] = 11, ["ſſ"] = 8, ["ı"] = 9 }]);
    }

    private static int Bits(float value) => BitConverter.SingleToInt32Bits(value);

    private static IEnumerable<object> Scenarios(Graph g)
    {
        // Layers before and after the path, within each other, that wait for an event, or that weigh nothing
        var inner = g.Layers("Inner", g.Layer(g.Clip("a000_000101", "Under inner"), 0.25f),
            g.Layer(g.Modifier("Modifier", g.Clip("a000_000100", "Main", mode: 0)), mask: [0.5f, 0.5f]),
            g.Layer(g.Clip("a000_000102", "Over inner", mode: 3), 0.5f));
        yield return g.Layers("Outer", null, g.Layer(g.Clip("a000_000103", "Under outer"), 2), g.Layer(inner),
            g.Layer(g.Clip("a000_000104", "Waits"), onByDefault: false, onEvent: 0),
            g.Layer(g.Clip("a000_000111", "Can be turned off"), onEvent: 1),
            g.Layer(g.Clip("a000_000105", "Off for good"), onByDefault: false), g.Layer(g.Clip("a000_000106", "Zero"), 0),
            g.Layer(g.Clip("a000_000107", "Negative"), -1), g.Layer(g.Clip("a000_000108", "Not a number"), float.NaN), g.Layer(null),
            g.Layer(g.Clip("a000_000109", "Bound"), 0.9f, bindings: [("BlendingControlData/Weight", 0)]),
            g.Layer(g.Clip("a000_000110", "Bound to nothing"), 0.9f, bindings: [("blendingControlData/onByDefault", 0)]));

        // Blenders, with layers and blenders in them
        var shared = g.Child(g.Clip("a000_000202", "Shared"), 0.5f);
        yield return g.Blender("Blender", g.Child(g.Clip("a000_000200", "First"), 0.3f), null,
            g.Child(g.Script("Script", g.Clip("a000_000201", "Second")), 0.6f, bindings: [("weight", 0)]), shared,
            g.Child(g.Layers("Nested", g.Layer(g.Clip("a000_000203", null), 0.5f), g.Layer(g.Blender("Deeper",
                g.Child(g.Clip("a000_000204", ""), 0.7f), g.Child(g.Clip("a000_000205", "Leaf", mode: 2), 0.1f)), 0.3f)), 0.9f), shared,
            g.Child(g.Clip("a000_000206", "Negative"), -0.5f), g.Child(g.Clip("a000_000207", "Not a number"), float.NaN),
            g.Child(g.Clip("a000_000208", "Property"), 0.8f, bindings: [("weight", 1, 1), ("weight", 1, 0)]));

        // Bone masks: multiplied, cut to the shorter one, empty and none. Those on the path don't count
        yield return g.Layers("Masks", g.Layer(g.Clip("a000_000300", "Main"), mask: [0, 0, 0]),
            g.Layer(g.Blender("Masked", g.Child(g.Clip("a000_000301", "Shorter"), mask: [0.5f, 0.1f, 3]),
                g.Child(g.Clip("a000_000302", "Longer"), mask: [1, 2, 3, 4, 5, 6, 7]), g.Child(g.Clip("a000_000303", "Empty"), mask: []),
                g.Child(g.Clip("a000_000304", "None"))), mask: [1, 0.3f, 0, 0.25f, 2]),
            g.Layer(g.Blender("Unmasked", g.Child(g.Clip("a000_000305", "Own"), mask: [0.2f, -1]))));

        // Every variable, some that aren't there, and bindings to other members
        var bound = Enumerable.Range(-1, Variables.Length + 2)
            .Select(i => g.Child(g.Clip($"a000_0004{i + 11}", $"Variable {i}"), 0.35f, bindings: [("weight", i)]));
        yield return g.Blender("Variables", [g.Child(g.Clip("a000_000400", "Main")), .. bound,
            g.Child(g.Clip("a000_000401", "Second binding"), 0.35f, bindings: [(null, 2), ("worldFromModelWeight", 2), ("WEIGHT", 1), ("weight", 2)])]);

        // State machines: the start state, bound or not there, among null states, and none
        object Machine(int start, params (string, int)[] bindings) => g.Machine("States", start, bindings, null,
            g.State(1, g.Clip("a000_000501", "One")), g.State(2, g.Clip("a000_000502", "Two")), g.State(3, null),
            g.State(2, g.Clip("a000_000503", "Two again")));
        yield return g.Blender("Machines", g.Child(g.Clip("a000_000500", "Main")), g.Child(Machine(2)), g.Child(Machine(9)), g.Child(Machine(3)),
            g.Child(Machine(3, ("startStateId", 2))), g.Child(Machine(2, ("startStateMode", 2))), g.Child(g.Machine("Empty", 0)),
            g.Child(g.Machine("Nulls", 0, null, null)));

        // Selectors by index
        object Selector(int index, params (string, int)[] bindings) => g.Selector("Selector", index, bindings,
            g.Clip("a000_000601", "Zero"), null, g.Clip("a000_000602", "Two"));
        yield return g.Blender("Selectors", g.Child(g.Clip("a000_000600", "Main")), g.Child(Selector(0)), g.Child(Selector(1)), g.Child(Selector(2)),
            g.Child(Selector(3)), g.Child(Selector(-1)), g.Child(Selector(0, ("selectedGeneratorIndex", 3))),
            g.Child(Selector(0, ("selectedGeneratorIndex", 1))));

        // Selectors by category: the clip's own, the base one, the first, one that isn't a clip, and none
        yield return g.Blender("Categories", g.Child(g.Clip("a000_000700", "Base")), g.Child(g.Clip("a012_000700", "Main")),
            g.Child(g.Clip("_x", "No category")),
            g.Child(g.Clip("Plain", "Plain")),
            g.Child(g.Categories("All", null, g.Clip("b000_000701", "Other"), g.Clip("a000_000701", "Base"),
                g.Clip("A012_000701", "Upper"), g.Clip("a012_000702", "Lower"))),
            g.Child(g.Categories("Base", g.Clip("a001_000703", "Other"), g.Clip("A000_000703", "Base"), g.Clip("a0120_000703", "Longer"))),
            g.Child(g.Categories("First", g.Clip("a001_000704", "Other"), g.Clip("a002_000704", "Second"), g.Clip("a000", "Short"))),
            g.Child(g.Categories("No clip", g.Script("Script", g.Clip("a000_000705", "Within")), g.Clip(null, "No animation"))),
            g.Child(g.Categories("Without category", g.Clip("a001_000706", "Other"), g.Clip("_y", "No category"))),
            g.Child(g.Categories("Null", [null])), g.Child(g.Categories("Empty")));

        // What only passes on to its child, and what doesn't
        yield return g.Layers("Others", new[]
            {
                g.Clip("a000_000800", "Main"), g.Script("Script", g.Modifier("Modifier", g.Clip("a000_000801", "Through"))),
                g.Script("No child", null), g.Modifier("No generator", null),
                g.Make("hkbDockingGenerator", ("m_name", "Docking"), ("m_child", g.Clip("a000_000802", "Docked"))),
                g.Make("hkbPoseMatchingGenerator", ("m_name", "Matching"),
                    ("m_children", new[] { g.Child(g.Clip("a000_000803", "Matched")), g.Child(g.Clip("a000_000804", "Beside")) })),
                g.Make("hkbReferencePoseGenerator", ("m_name", "Reference")),
                g.Make("hkbBehaviorReferenceGenerator", ("m_name", "Behavior"), ("m_behaviorName", "x")),
                g.Make("hkbParametricMotionGenerator", ("m_name", "Parametric"), ("m_generators", new[] { g.Clip("a000_000805", "Motion") }))
            }.Where(g.CanWrite).Select(n => g.Layer(n)).ToArray());

        // One animation in several clips, and texts that are empty or not there
        yield return g.Layers("", g.Layer(g.Clip("", "Empty animation")), g.Layer(g.Clip("a000_000901", "Below")),
            g.Layer(g.Blender(null, g.Child(g.Clip("A000_000900", ""), 0.5f), g.Child(g.Clip("a000_000900", "Second"), 0.25f)), 0.5f),
            g.Layer(g.Clip("a000_000900", "Third")), g.Layer(g.Clip(null, "No animation")));

        // Null entries that aren't on the path itself, which the application trips over
        yield return g.Layers("Nulls", null, g.Layer(g.Clip("a000_001000", "Main")),
            g.Layer(g.Layers("Layers", null, g.Layer(g.Clip("a000_001001", "One")))),
            g.Layer(g.Blender("Children", g.Child(g.Clip("a000_001002", "Two")), null)));
    }

    /// <summary>
    /// Clips just within and just beyond the depth of 96, and the last nodes of too long ways reached again from the top.
    /// </summary>
    private static object Deep(Graph g)
    {
        var last = g.Script("Last", g.Clip("a000_000002", "Too deep for the path"));
        var beyond = g.Clip("a000_000003", "Too deep");
        return g.Layers("Deep", g.Layer(Chain(94, g.Clip("a000_000001", "Just within"))), g.Layer(Chain(94, last)),
            g.Layer(Chain(96, beyond)),
            g.Layer(last), g.Layer(beyond));

        object Chain(int count, object end) => Enumerable.Range(0, count).Aggregate(end, (child, _) => g.Script("s", child));
    }

    /// <summary>Variables that are bound to every kind of member.</summary>
    private static void AddBound(Graph g)
    {
        // Names that sort as equal, or that only some comparisons take for the same
        string[] variables = ["b\u00AD", "\u00ADb", "B", "\u0001b", "ß", "SS", "i", "Weight", "Start", "Selector", "Waits"];
        var names = g.Blender("Names", [g.Child(g.Clip("a000_000000", "Main")),
            .. variables.Take(7).Select((v, i) => g.Child(g.Clip($"a000_00000{i + 1}", v), bindings: [("weight", i)]))]);

        // One set of bindings for nodes that each read another member
        (string, int)[] all = [("weight", 7), ("startStateId", 8), ("selectedGeneratorIndex", 9), ("blendingControlData/weight", 7)];
        var clips = Enumerable.Range(10, 3).Select(i => g.Clip($"a000_0000{i}", $"Clip {i}")).ToArray();
        var selector = g.Selector("Selector", 0, all, clips);
        var child = g.Child(selector);
        var layer = g.Layer(clips[0]);
        var machine = g.Machine("States", 0, clips.Select((c, i) => g.State(i, c)).ToArray());
        g.ShareBindings(selector, child, layer, machine);

        // Ids pass through a float, which takes these two for the same
        var ids = g.Machine("Ids", (1 << 24) + 1, g.State(0, clips[0]), g.State((1 << 24) + 1, clips[1]), g.State(1 << 24, clips[2]));

        // A layer that waits doesn't read its variable
        g.Add(g.Behavior(g.Layers("Root", g.Layer(names), g.Layer(g.Blender("Bound", child)), layer, g.Layer(machine), g.Layer(ids),
            g.Layer(clips[0], onByDefault: false, onEvent: 0, bindings: [("blendingControlData/weight", 10)]))));
        g.AddData(variables.Select((v, i) => (v, Graph.Real, Bits(i < 8 ? 0.5f + i : i - 7))).ToArray(), variables.Length, variables.Length);
    }

    private static void Save(Fixtures fixtures, string name, Graph g, Dictionary<string, float>[] overrides)
    {
        var data = g.Write();
        fixtures.Bytes($"pose_layers/{name}.hkx", data);
        var graph = new HavokBehaviorPoseGraph(HavokFile.Read(data, g.Profile), name);

        // The main clip of each scenario with every override that changes something, and for one game the other clips
        var isMain = (string animation) => animation.EndsWith("00") || animation == "_x";
        var animations = g.Animations.Where(a => isMain(a) || name is "er" or "deep" or "spread" or "cycle");
        var lines = new List<string>();
        foreach (var animation in animations.Append("A000_000100").Append("a000_123456").Append("").Distinct())
        {
            var results = new HashSet<string>();
            foreach (var values in isMain(animation) ? overrides : [Overrides[0]])
            {
                string plan;
                try
                {
                    plan = JsonSerializer.Serialize(Describe(graph.Build(animation, values)), Json);
                }
                catch (NullReferenceException)
                {
                    plan = "\"fails\"";
                }

                if (!results.Add(plan)) continue;
                lines.Add($"{{\"Animation\":{JsonSerializer.Serialize(animation, Json)},\"Overrides\":{JsonSerializer.Serialize(values, Json)}," +
                    $"\"Plays\":{JsonSerializer.Serialize(graph.Plays(animation))},\"Plan\":{plan}}}");
            }
        }

        fixtures.Bytes($"pose_layers/{name}.json",
            Encoding.UTF8.GetBytes($"{{\"Game\":\"{g.Profile.Game}\",\"Cases\":[\n{string.Join(",\n", lines)}\n]}}\n"));
    }

    private static object Describe(HavokBehaviorLayerPlan plan) => plan == null ? null : new
    {
        plan.Path,
        Layers = plan.Layers.Select(l => new
        {
            l.AnimationName, l.Label, l.Weight, l.BlendDivisor, l.BoneWeights, l.Underlay, l.Looping, NotAdditive = l.EffectiveWeight(false)
        }),
        Variables = plan.Variables.Select(v => new object[] { v.Name, v.Value })
    };

    /// <summary>Makes the objects of a file from the classes of a game's SDK.</summary>
    private sealed class Graph(HavokProfile profile)
    {
        public const int Bool = 0, Int8 = 1, Int16 = 2, Int32 = 3, Real = 4, Vector4 = 7;

        private readonly IHavokClassSet _classes = HavokFile.ClassSetFor(profile);
        private readonly Assembly _assembly = Assembly.Load($"Havok.{profile.Sdk.ToString().ToLowerInvariant()}");
        private readonly List<object> _variants = [];

        public HavokProfile Profile => profile;

        public List<string> Animations { get; } = [];

        /// <summary>Adds an object to the file's root.</summary>
        public void Add(object variant) => _variants.Add(variant);

        /// <summary>Tagfiles store the hash of each class, which isn't known for all.</summary>
        public bool CanWrite(object made) =>
            made != null && (profile.DefaultContainer == HavokContainer.Packfile || _classes.Registry.GetType(made.GetType()).Hash != null);

        public byte[] Write()
        {
            var root = Make("hkRootLevelContainer", ("m_namedVariants", _variants
                .Select(v => Make("hkRootLevelContainer+NamedVariant", ("m_name", "v"), ("m_className", v.GetType().Name), ("m_variant", v))).ToArray()));
            return profile.DefaultContainer == HavokContainer.Packfile
                ? new HavokPackfileSerializer(_classes).Write(root)
                : new HavokTagfileSerializer(_classes, HavokFile.DialectFor(profile.Sdk)).Write(root);
        }

        /// <summary>An object with some fields set, or null if the SDK doesn't have the class.</summary>
        public object Make(string name, params (string Name, object Value)[] fields)
        {
            var type = _assembly.GetType($"{_assembly.GetName().Name}.{name}");
            if (type == null) return null;

            var made = Activator.CreateInstance(type);
            foreach (var (fieldName, value) in fields)
            {
                var field = type.GetField(fieldName) ?? throw new MissingFieldException(name, fieldName);
                if (value is IEnumerable values and not string)
                {
                    var list = (IList)Activator.CreateInstance(field.FieldType);
                    foreach (var item in values) list.Add(item);
                    field.SetValue(made, list);
                }
                else
                {
                    field.SetValue(made, value is not int number ? value
                        : field.FieldType.IsEnum ? Enum.ToObject(field.FieldType, number) : Convert.ChangeType(number, field.FieldType));
                }
            }

            return made;
        }

        /// <summary>Gives nodes the set of bindings that another one has.</summary>
        public void ShareBindings(object from, params object[] nodes)
        {
            var set = from.GetType().GetField("m_variableBindingSet").GetValue(from);
            foreach (var node in nodes) node.GetType().GetField("m_variableBindingSet").SetValue(node, set);
        }

        public object Behavior(object root) => Make("hkbBehaviorGraph", ("m_name", "Graph"), ("m_rootGenerator", root));

        public object Clip(string animation, string name, int mode = 1)
        {
            if (animation != null) Animations.Add(animation);
            return Make("hkbClipGenerator", ("m_name", name), ("m_animationName", animation), ("m_mode", mode));
        }

        public object Layers(string name, params object[] layers) => Make("hkbLayerGenerator", ("m_name", name), ("m_layers", layers));

        public object Layer(object generator, float weight = 1, bool onByDefault = true, int onEvent = -1, float[] mask = null, (string, int)[] bindings = null)
        {
            var layer = Make("hkbLayer", ("m_generator", generator), ("m_boneWeights", Mask(mask)), ("m_variableBindingSet", Bindings(bindings)));
            // hk_2014 has these in the layer itself
            var blending = layer.GetType().GetField("m_blendingControlData")?.GetValue(layer) ?? layer;
            blending.GetType().GetField("m_weight").SetValue(blending, weight);
            blending.GetType().GetField("m_onByDefault").SetValue(blending, onByDefault);
            blending.GetType().GetField("m_onEventId").SetValue(blending, onEvent);
            return layer;
        }

        public object Blender(string name, params object[] children) => Make("hkbBlenderGenerator", ("m_name", name), ("m_children", children));

        public object Child(object generator, float weight = 1, float[] mask = null, (string, int)[] bindings = null) =>
            Child(generator, weight, bindings?.Select(b => (b.Item1, b.Item2, 0)).ToArray(), mask);

        public object Child(object generator, float weight, (string, int, int)[] bindings, float[] mask = null) => Make("hkbBlenderGeneratorChild",
            ("m_generator", generator), ("m_weight", weight), ("m_boneWeights", Mask(mask)), ("m_variableBindingSet", Bindings(bindings)));

        public object Machine(string name, int start, params object[] states) => Machine(name, start, [], states);

        public object Machine(string name, int start, (string, int)[] bindings, params object[] states) => Make("hkbStateMachine",
            ("m_name", name), ("m_startStateId", start), ("m_variableBindingSet", Bindings(bindings)), ("m_states", states));

        public object State(int id, object generator) => Make("hkbStateMachine+StateInfo", ("m_name", $"State{id}"), ("m_stateId", id), ("m_generator", generator));

        public object Selector(string name, int index, (string, int)[] bindings, params object[] generators) => Make("hkbManualSelectorGenerator",
            ("m_name", name), ("m_selectedGeneratorIndex", index), ("m_variableBindingSet", Bindings(bindings)), ("m_generators", generators));

        public object Categories(string name, params object[] generators) =>
            Make("CustomManualSelectorGenerator", ("m_name", name), ("m_generators", generators));

        public object Script(string name, object child) => Make("hkbScriptGenerator", ("m_name", name), ("m_child", child));

        public object Modifier(string name, object generator) => Make("hkbModifierGenerator", ("m_name", name), ("m_generator", generator));

        /// <summary>The variables, of which only the first few have a type and a value.</summary>
        public void AddData((string Name, int Type, int Value)[] variables, int infos, int values)
        {
            Add(Data(variables, infos, values));
            Add(Names(variables.Select(v => v.Name).ToArray()));
        }

        public object Data((string Name, int Type, int Value)[] variables, int infos, int? values) => Make("hkbBehaviorGraphData",
            ("m_variableInfos", variables.Take(infos).Select(v => Make("hkbVariableInfo", ("m_type", v.Type))).ToArray()),
            ("m_variableInitialValues", values == null ? null : Make("hkbVariableValueSet",
                ("m_wordVariableValues", variables.Take(values.Value).Select(v => Make("hkbVariableValue", ("m_value", v.Value))).ToArray()))));

        public object Names(params string[] names) => Make("hkbBehaviorGraphStringData", ("m_variableNames", names));

        private object Mask(float[] weights) => weights == null ? null : Make("hkbBoneWeightArray", ("m_boneWeights", weights));

        private object Bindings((string, int)[] bindings) => Bindings(bindings?.Select(b => (b.Item1, b.Item2, 0)).ToArray());

        private object Bindings((string Path, int Index, int Type)[] bindings) => bindings is not { Length: > 0 } ? null
            : Make("hkbVariableBindingSet", ("m_bindings", bindings.Select(b => Make("hkbVariableBindingSet+Binding",
                ("m_memberPath", b.Path), ("m_variableIndex", b.Index), ("m_bindingType", b.Type))).ToArray()));
    }
}
