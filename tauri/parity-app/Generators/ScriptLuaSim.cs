using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Andre.Formats;
using Andre.IO.VFS;
using Microsoft.Extensions.Logging;
using Smithbox.Parity;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.FxEditor;
using StudioCore.Editors.LuaEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.LuaSim;

/// <summary>
/// What the Lua Editor's AI simulation makes of battle scripts, as text lines a Rust test makes as well
/// (tests/sim/describe.rs): the goal, the inputs of its situation, and what comes of evaluating, planning and interrupting
/// it for inputs, scenes and characters that a small random number generator picks, the same in both.
/// </summary>
public sealed class ScriptLuaSim : IFixtureGenerator
{
    public string Crate => "ed-lua";

    public void Generate(Fixtures fixtures)
    {
        Setup(Path.Join(fixtures.Directory, "..", "..", "..", "..", ".."));

        var random = new Random(1);
        // (more than one situation of four for what has many answers)
        var samples = SimScripts.All.Concat(SimScripts.All.Where(s => s.Name is "directions" or "uses" or "nothing to do"));
        var cases = samples.Select((s, i) => (s.Name, s.Source, SimScripts.Libraries, Seed: (uint)i + 1))
            .Concat(Enumerable.Range(0, 1000).Select(i => ($"random {i}", SimScripts.Random(random), SimScripts.Libraries, (uint)i + 1000)).Where(c => c.Item2.Length < 1500).Take(30))
            .Concat(SimScripts.Later.Select((s, i) => (s.Name, s.Source, SimScripts.Libraries, (uint)i + 5000)));
        fixtures.Bytes("sim/library.json", Lines(SimScripts.Libraries));
        fixtures.Bytes("sim/goals.json", Lines(cases.Select(c => (object)new { Name = c.Item1, Source = c.Item2, Seed = c.Item4, Expected = Describe(c.Item2, c.Item3, c.Item4) })));
        fixtures.Bytes("sim/fights.json", Lines(Fights(32)));
        fixtures.Bytes("sim/numbers.json", Lines([Numbers()]));
        Npcs(fixtures);
    }

    /// <summary>The localized texts and the settings, without starting the application</summary>
    public static void Setup(string repository)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Startup.Current = new Startup { Program_Language = "English", SetProgramLanguage = true };
        var texts = (Dictionary<string, string>)typeof(LOC).GetField("Localization", BindingFlags.NonPublic | BindingFlags.Static).GetValue(null);
        using var file = JsonDocument.Parse(File.ReadAllText(Path.Join(repository, "src/Smithbox.Data/Assets/Localization/English/Lua-Editor.json")));
        foreach (var entry in file.RootElement.GetProperty("Entries").EnumerateArray())
            texts[entry.GetProperty("Key").GetString()] = entry.GetProperty("Text").GetString();
    }

    public static byte[] Lines(IEnumerable<object> values) =>
        Encoding.UTF8.GetBytes("[\n" + string.Join(",\n", values.Select(v => JsonSerializer.Serialize(v, Json))) + "\n]\n");

    public static readonly JsonSerializerOptions Json = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    // --- goals and situations ---

    /// <summary>Random numbers for the values both programs try</summary>
    public sealed class Dice(uint seed)
    {
        private uint State = seed == 0 ? 1 : seed;

        public int Roll(int sides)
        {
            State ^= State << 13;
            State ^= State >> 17;
            State ^= State << 5;
            return (int)(State % (uint)sides);
        }

        public double Of(double[] values) => values[Roll(values.Length)];
    }

    private static readonly double[] Values = { 0, 1, 2.5, 5, 10, 30, 50, 70, 100, 90, -1, 180, 0.3, 270, 45 };
    private static readonly double[] Distances = { 0, 0.5, 1, 2, 3, 5, 8, 12, 20, 4.4 };
    private static readonly double[] Angles = { 0, 10, 44, 45, 46, -90, 135, 180, -179.5, 90, -30, 1000 };

    private sealed record ScriptedScene(double Distance, double TargetAngleFromSelf, double SelfAngleFromTarget) : ILuaScene;

    private sealed class ScriptedNpc(int k) : ILuaNpc
    {
        public double? MapHitRadius => k % 4 == 0 ? null : k * 0.25;
        public bool HasSpEffect(int id) => (id % 7 + 7) % 7 == k % 7;
        public double? ThinkParam(string field) => field.Length % 3 == 0 ? null : (field.Length + k) * 0.5;
        public bool TargetHasSpEffect(int id) => (id % 5 + 5) % 5 == k % 5;
        public bool? TargetGuarding => k % 3 == 0 ? null : k % 3 == 1;
        public double? TeamRole => k % 5 == 0 ? null : k % 5 - 2;
    }

    public static (Dictionary<string, double> Constants, Dictionary<string, LuaFunctionExpr> Functions) Library(IEnumerable<string> scripts)
    {
        // As LuaDefinitionIndex reads aicommon
        var constants = new Dictionary<string, double>();
        var functions = new Dictionary<string, LuaFunctionExpr>();
        foreach (var script in scripts)
        {
            var parse = LuaParser.Parse(script);
            parse.Tree?.AddGlobalFunctions(functions);
            foreach (var s in parse.Tree?.Stats ?? [])
            {
                if (s is LuaAssignStat { Targets.Count: 1, Values.Count: 1 } a && a.Targets[0] is LuaNameExpr n && a.Values[0].AsNumber() is { } v)
                    constants[n.Name] = v;
            }
        }
        return (constants, functions);
    }

    /// <summary>Everything the ported classes say about a script; the last line is "throws" where the C# does</summary>
    public static List<string> Describe(string src, IReadOnlyList<string> libraries, uint seed)
    {
        var lines = new List<string>();
        try
        {
            var dice = new Dice(seed);
            var (constants, functions) = Library(libraries);
            var parse = LuaParser.Parse(src);
            var first = LuaBattleGoal.Read(src, parse, out var why);
            if (first == null)
            {
                lines.Add($"none {why}");
                return lines;
            }
            if (LuaBattleGoal.Read(src, parse, out why, "no such table") == null)
                lines.Add($"other table: {why}");
            for (var i = 0; i < first.Tables.Count && i < 3; i++)
            {
                var goal = LuaBattleGoal.Read(src, parse, out why, first.Tables[i]);
                if (goal == null)
                {
                    lines.Add($"table {first.Tables[i]}: {why}");
                    continue;
                }
                Goal(lines, goal, src, parse, dice);
                Situation(lines, goal, src, parse, dice, constants, functions, i == 0 ? 4 : 1);
            }
        }
        catch (Exception)
        {
            lines.Add("throws");
        }
        return lines;
    }

    private static string N(double? v) => v?.ToString("R", CultureInfo.InvariantCulture) ?? "-";
    private static string B(bool? b) => b == null ? "-" : b.Value ? "y" : "n";
    private static string L(LuaLiteral? l) => l is { } v ? $"{v.First}:{v.Last}:{N(v.Value)}:{v.Line}" : "-";
    private static string Node(LuaNode n) => n == null ? "-" : $"{n.First}:{n.Last}";
    private static string List(IEnumerable<string> values) => string.Join(' ', values);

    private static void Goal(List<string> lines, LuaBattleGoal goal, string src, LuaParseResult parse, Dice dice)
    {
        lines.Add($"goal {goal.GoalName ?? "-"} {goal.Table} {goal.Kind} {goal.WeightTable ?? "-"} {goal.FunctionTable ?? "-"} " +
                  $"activate {goal.ActivateLine} {Node(goal.Activate)} interrupt {goal.InterruptLine} {Node(goal.Interrupt)} " +
                  $"after {goal.AfterFunction ?? "-"} {goal.AfterFunctionLine} {Node(goal.AfterFunctionNode)} tables {string.Join(',', goal.Tables)}");
        lines.Add("functions " + List(goal.Functions.OrderBy(f => f.Key, StringComparer.Ordinal).Select(f => $"{f.Key}:{f.Value.First}")));
        lines.Add("observed " + List(goal.ObservedSpEffects.Select(o => $"{o.Target}:{o.Id}:{o.Line}")) +
                  " interrupts " + List(goal.InterruptTypes.Select(t => $"{t.Type}:{t.Line}")) +
                  " of " + List(goal.InterruptSpEffects.Select(t => $"{t.Id}:{t.Line}")) +
                  " uses " + List(goal.SpEffects.Select(s => $"{s.Id}:{s.Method}:{s.Line}")));
        if (goal.Kind == LuaGoalKind.Odds)
            lines.Add($"odds {Node(goal.OddsChain)} {List(goal.OddsTerms.OrderBy(t => t.Key, StringComparer.Ordinal).Select(t => $"{t.Key}:{t.Value}"))}");
        foreach (var act in goal.Acts.Values)
        {
            lines.Add($"act {act.Id} {act.Function ?? "-"} {act.RegisterLine} {act.FunctionLine} {Node(act.FunctionNode)} {act.OddsClause?.ToString() ?? "-"} {Node(act.OddsTerm)}" +
                      $" cooldowns {List(act.Cooldowns.Select(c => $"{L(c.Anim)},{L(c.Seconds)},{c.Line}"))}" +
                      $" plays {List(act.AnimationCandidates().Select(c => $"{c.Id}={c.Source}"))}");
            foreach (var sub in act.SubGoals)
                lines.Add($"  sub {sub.Goal} {sub.Line} {string.Join("; ", sub.Arguments.Select(a => $"{a.Text}={L(a.Literal)}"))}");
        }
        foreach (var row in goal.Rows)
            lines.Add($"row {row.Line} {string.Join(" / ", row.Path)}: {List(row.Weights.Select(w => $"{w.Key}={L(w.Value)}"))}");
        if (goal.Rows.Count > 0)
        {
            var literal = goal.Rows[dice.Roll(goal.Rows.Count)].Weights.First().Value;
            var changed = LuaBattleGoal.ReplaceLiteral(src, parse.Tokens, literal, dice.Of(Values));
            var at = parse.Tokens[literal.First].Start;
            lines.Add($"replaced {changed.Length} {changed[at..Math.Min(at + 8, changed.Length)].Replace('\n', ' ').Replace('\r', ' ')}");
        }
    }

    private static string Input(LuaSituationInput i) =>
        $"{i.Kind} {N(i.Number)} {B(i.Boolean)} {(i.Kind == LuaInputKind.Choice ? i.Choice : "")}";

    private static void Inputs(List<string> lines, LuaSituation situation)
    {
        lines.Add($"inputs {situation.Inputs.Count} set by script {situation.IndexedSetByScript}");
        foreach (var i in situation.Inputs)
        {
            lines.Add($"in {i.Line} {Input(i)} [{string.Join(',', i.Choices)}] {B(i.IsLive)}{B(i.SceneQuery != null)}{B(i.NpcQuery != null)}" +
                      $" {i.CooldownAct?.ToString() ?? "-"} {i.CooldownAnimation?.ToString() ?? "-"} {N(i.CooldownSeconds)} {i.IndexedKey ?? "-"} | {i.Key} | {i.Label} | {i.Detail}");
        }
    }

    private static string Notes(IEnumerable<(int Line, string Message)> notes) => string.Join("; ", notes.Select(n => $"{n.Line} {n.Message}"));

    private static string Step(LuaActStep s) =>
        $"{s.Kind} {s.Goal} {s.Line} {N(s.Life)} {s.Animation} {N(s.Distance)} {B(s.Walk)}{B(s.Right)} {N(s.Angle)}";

    private static string Steps(IEnumerable<LuaActStep> steps) => string.Join("; ", steps.Select(Step));

    private static string Answer(object value) => value switch
    {
        null => "-",
        bool b => B(b),
        double d => N(d),
        _ => throw new InvalidDataException(value.GetType().Name),
    };

    /// <summary>Sets the inputs to random values</summary>
    private static void Set(LuaSituation situation, Dice dice)
    {
        foreach (var input in situation.Inputs)
        {
            input.Number = dice.Of(Values);
            input.Boolean = dice.Roll(2) == 0;
            if (input.Kind == LuaInputKind.Choice)
            {
                var choice = dice.Roll(input.Choices.Count + 1);
                input.Choice = choice == input.Choices.Count ? LuaSituation.OtherChoice : input.Choices[choice];
            }
        }
    }

    private static string Result(LuaSituationResult r) =>
        $"{List(r.Weights.Select(w => $"{w.Key}={N(w.Value)}"))} literals {List(r.AssignedLiterals.Order().Select(l => l.ToString()))} last {r.LastWeightLine} notes {Notes(r.Notes)}";

    private static void Situation(List<string> lines, LuaBattleGoal goal, string src, LuaParseResult parse, Dice dice,
        Dictionary<string, double> constants, Dictionary<string, LuaFunctionExpr> functions, int rounds)
    {
        var situation = new LuaSituation(goal, src, parse.Tokens, constants, functions);
        Inputs(lines, situation);
        for (var round = 0; round < rounds; round++)
        {
            if (round > 0)
                Set(situation, dice);
            situation.Scene = dice.Roll(3) == 0 ? null : new ScriptedScene(dice.Of(Distances), dice.Of(Angles), dice.Of(Angles));
            var npc = dice.Roll(3) == 0 ? null : new ScriptedNpc(dice.Roll(60));
            situation.Npc = npc == null ? null : () => npc;
            situation.Live = dice.Roll(2) == 0;

            var result = situation.Evaluate();
            lines.Add($"weights {Result(result)}");
            lines.Add($"percent {List(LuaSituation.Percentages(result).Select(p => $"{p.Key}={N(p.Value)}"))}");
            var told = situation.Inputs.Where(i => i.FromNpc).Select(i => $"{i.Key}: {Input(i)}").ToList();
            if (told.Count > 0)
                lines.Add("npc " + string.Join("; ", told));
            var answers = situation.Inputs.Where(i => i.SceneQuery != null || i.NpcQuery != null).Select(i =>
                (i.SceneQuery != null ? Answer(situation.SceneValue(i.SceneQuery)) : "") + "/" + (i.NpcQuery != null ? Answer(situation.NpcValue(i.NpcQuery)) : "")).ToList();
            if (answers.Count > 0)
                lines.Add("answers " + List(answers));

            var distance = dice.Of(Distances);
            foreach (var act in goal.Acts.Values)
                lines.Add($"plan {act.Id} at {N(distance)}: {Steps(situation.PlanAct(act, distance))}");
            if (goal.AfterFunctionNode != null)
                lines.Add($"after {Steps(situation.PlanFunction(goal.AfterFunctionNode, distance))}");

            var type = dice.Roll(goal.InterruptTypes.Count + 1);
            var spEffect = dice.Roll(goal.InterruptSpEffects.Count + 1);
            var interrupt = situation.RunInterrupt(type == goal.InterruptTypes.Count ? "Damaged" : goal.InterruptTypes[type].Type,
                spEffect == goal.InterruptSpEffects.Count ? null : goal.InterruptSpEffects[spEffect].Id, distance);
            if (goal.Interrupt != null)
                lines.Add("interrupt " + Interrupt(interrupt));
            // The second time the values the first left are there
            lines.Add($"again {Result(situation.Evaluate())}");
        }
    }

    private static string Interrupt(LuaInterruptResult r) =>
        $"{r.Type} {r.SpEffect?.ToString() ?? "-"} {B(r.Handled)}{B(r.ClearsSubGoals)}{B(r.Replans)} steps {Steps(r.Steps)} calls {List(r.Calls.Select(c => $"{c.Line}:{c.Call}"))} notes {Notes(r.Notes)}";

    // --- numbers and names ---

    private static object Numbers()
    {
        var random = new Random(3);
        double[] numbers =
        [
            0, -0.0, 1, -1, 0.5, 0.0005, 0.0015, 0.0004999999999999999, -0.0001, -0.0005, 1.0005, 2.0005, 0.9995, 9.9995, 99.9995, 999.9994999, 1e14, 1e15, 1e16,
            1.5e15, 123456789012345678, 1e20, 1e22, 1e300, -1e300, 1e-300, 5e-324, double.NaN, double.PositiveInfinity, double.NegativeInfinity, 0.1 + 0.2, 1.0 / 3, 2.0 / 3, 1e23,
            4.35, 1.005, 8.345, 1.0004999999999999, 12345.6785, 0.00049999999999999999,
            .. Enumerable.Range(0, 200).Select(_ => Math.Round(random.NextDouble() * 100, 4)),
            .. Enumerable.Range(0, 100).Select(_ => (random.NextDouble() - 0.5) * Math.Pow(10, random.Next(-6, 22))),
        ];
        string[] names =
        [
            "TARGET_ENE_0", "A", "AB", "A_", "_AB", "a_B", "ROLE_TYPE_Torimaki", "R_Type", "RO_type", "R0_type", "0A", "f2_local0", "BackSlash_Int", "INTERUPT_FindAttack",
            "GOAL_COMMON_ApproachTarget", "ABc", "ABC", "A1", "A1b_c", "A1_b", "攻撃", "攻撃_a", "ＡＢ_c", "ÀÉ", "Éa", "ÉÈ_a", "", "A\uD835\uDC00", "ʰʱ",
        ];
        return new
        {
            Numbers = numbers.Select(n => new[] { BitConverter.DoubleToInt64Bits(n).ToString("X16"), LuaBattleGoal.Format(n), LuaSituation.Format(n) }),
            Names = names.Select(n => new object[] { n, LuaSituation.LooksLikeConstant(n) }),
        };
    }

    // --- the simulation and the interrupts ---

    private static T Uninitialized<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));

    private const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    private static void SetField(object target, string name, object value)
    {
        var type = target.GetType();
        var field = type.GetField(name, Any) ?? type.GetField($"<{name}>k__BackingField", Any) ?? throw new MissingFieldException(type.Name, name);
        field.SetValue(target, value);
    }

    private static object GetField(object target, string name) =>
        (target.GetType().GetField(name, Any) ?? throw new MissingFieldException(target.GetType().Name, name)).GetValue(target);

    private sealed class ScriptedRandom : Random
    {
        public double Next1;
        public int Count;

        public override double NextDouble()
        {
            Count++;
            return Next1;
        }
    }

    /// <summary>
    /// A viewer without a window, a project or a character that has loaded: a character that is still loading takes the clips
    /// it is asked for, and this says when each has ended.
    /// </summary>
    private static LuaViewer Viewer()
    {
        CFG.Current = new CFG();
        CFG.Current.LuaEditor.LuaEditor_TimeAct_Effects = false;
        var viewer = Uninitialized<LuaViewer>();
        // Its effects are never ready, once they are asked for
        var handler = Uninitialized<ProjectEditorHandler>();
        handler.FxData = Uninitialized<FxData>();
        handler.FxData.Bank = Uninitialized<FxBank>();
        handler.FxData.Schema = Uninitialized<FxrSchema>();
        var project = Uninitialized<ProjectEntry>();
        SetField(project, "Handler", handler);
        var universe = Uninitialized<LuaUniverse>();
        universe.Project = project;
        SetField(viewer, "Universe", universe);
        var panel = new AnimationPreviewPanel(null);
        SetField(viewer, "Panel", panel);
        SetField(viewer, "Player", new LuaActPlayer(viewer));
        var timeAct = Uninitialized<LuaTimeAct>();
        SetField(timeAct, "Viewer", viewer);
        SetField(viewer, "TimeAct", timeAct);
        SetField(viewer, "FirstPerson", Uninitialized<LuaFirstPerson>());
        SetField(viewer, "Simulation", new LuaSimulation(viewer));
        SetField(viewer, "Interrupts", new LuaInterrupts(viewer));

        var self = Uninitialized<LuaCharacter>();
        var key = new object();
        var files = EmptyVirtualFileSystem.Instance;
        SetField(self, "Viewer", viewer);
        SetField(self, "Key", key);
        SetField(self, "_placement", System.Numerics.Matrix4x4.Identity);
        SetField(self, "Target", new AnimationTarget(key, "c1000", AnimatedModelKind.Character, files, "", () => [], () => true));
        // Its animations load for ever
        var models = (System.Collections.IDictionary)GetField(panel, "_models");
        var never = Activator.CreateInstance(typeof(TaskCompletionSource<>).MakeGenericType(models.GetType().GetGenericArguments()[1].GetGenericArguments()[0]));
        models.Add($"|c1000||{files.GetHashCode()}", never.GetType().GetProperty("Task").GetValue(never));

        var locomotion = Uninitialized<LuaLocomotion>();
        SetField(locomotion, "Candidates", Enumerable.Range(0, 10).Select(i => new long[] { i == 0 ? 0 : 1999 + i }).ToArray());
        SetField(locomotion, "Resolved", new long?[10]);
        SetField(locomotion, "Package", (Func<AnimationPackage>)(() => null));
        SetField(self, "Locomotion", locomotion);
        SetField(viewer, "Self", self);
        return viewer;
    }

    /// <summary>
    /// Fights: frame by frame what happens (the random number, the scene, clips that end, SpEffects, interrupts fired by
    /// hand) and what the simulation, the interrupts and the player are then
    /// </summary>
    public static IEnumerable<object> Fights(int frames)
    {
        var uses = SimScripts.All.Where(s => s.Fights).ToList();
        return uses.SelectMany((script, i) => Enumerable.Range(0, 2).Select(run =>
        {
            try
            {
                return Fight(script.Name, script.Source, SimScripts.Libraries, new Random(i * 10 + run), frames);
            }
            catch (ArgumentOutOfRangeException)
            {
                // The C# reads the text of a condition in aicommon from the goal's script, which can be shorter
                Console.WriteLine($"{script.Name}, fight {run}: ends with an exception");
                return null;
            }
        })).Where(fight => fight != null);
    }

    public static object Fight(string name, string src, IReadOnlyList<string> libraries, Random random, int frames)
    {
        var (constants, functions) = Library(libraries);
        var parse = LuaParser.Parse(src);
        var goal = LuaBattleGoal.Read(src, parse);
        if (goal == null)
            return null;
        var viewer = Viewer();
        var rolls = new ScriptedRandom();
        SetField(viewer.Simulation, "Rng", rolls);
        var situation = new LuaSituation(goal, src, parse.Tokens, constants, functions);
        var npc = random.Next(60);
        situation.Npc = () => new ScriptedNpc(npc);
        situation.Scene = viewer;
        viewer.Interrupts.Bind(goal, situation);

        // What the player says, in order, after the simulation has heard it
        var heard = new List<string>();
        viewer.Player.ClipStarted += id => heard.Add($"clip {id}");
        viewer.Player.Finished += () => heard.Add("finished");
        ILuaScene scene = viewer;
        var next = typeof(LuaActPlayer).GetMethod("Next", Any);
        var lines = new List<string>();
        var firings = viewer.Interrupts.History;
        var version = 0;

        string State(LuaActPlayer player)
        {
            var steps = (List<LuaActStep>)GetField(player, "Steps");
            var clip = ((long, bool)?)GetField(viewer.Self, "PendingClip");
            var current = viewer.Simulation.Current;
            var firing = viewer.Interrupts.Version == version || firings.Count == 0 ? "-"
                : $"{firings.Count} {firings[^1].Via} at {N(firings[^1].SceneTime)} {Interrupt(firings[^1].Result)}";
            version = viewer.Interrupts.Version;
            return $"{B(viewer.Simulation.Running)}{B(player.HoldWhenDone)} {(current is { } c ? $"{c.Act}:{N(c.Percent)}" : "-")} {viewer.Simulation.History.Count}" +
                   $" rolls {rolls.Count} status {viewer.Status ?? "-"} clip {(clip is { } p ? $"{p.Item1}{(p.Item2 ? " loop" : "")}" : "-")}" +
                   $" plays {(steps == null ? "-" : Steps(steps))} fired {viewer.Interrupts.Version} {firing}";
        }

        void Frame(string what, double[] numbers, Action action)
        {
            heard.Clear();
            SetField(viewer.Self, "PendingClip", null);
            // (an act can turn the character)
            var stands = new[] { scene.Distance, scene.TargetAngleFromSelf, scene.SelfAngleFromTarget };
            action();
            lines.Add(string.Join('\t', what, List(numbers.Select(n => N(n))), List(stands.Select(n => N(n))), string.Join(',', heard), State(viewer.Player)));
        }

        var types = goal.InterruptTypes.Select(t => t.Type).Append("Damaged").ToList();
        foreach (var input in situation.Inputs)
            input.Number = Values[random.Next(Values.Length)];
        var set = situation.Inputs.Select(i => i.Number).ToArray();
        Frame("start", [], () => viewer.Simulation.Start(goal, situation));
        for (var i = 0; i < frames; i++)
        {
            viewer.TargetDistance = (float)Distances[random.Next(Distances.Length)];
            viewer.TargetBearing = random.Next(-180, 180);
            var time = (float)random.Next(1000) / 8;
            SetField(viewer.TimeAct, "SceneTime", time);
            switch (random.Next(8))
            {
                case 0 when GetField(viewer.Player, "Steps") != null:
                case 1 when GetField(viewer.Player, "Steps") != null:
                case 2 when GetField(viewer.Player, "Steps") != null:
                    // The clip has ended
                    Frame("next", [], () => next.Invoke(viewer.Player, null));
                    break;
                case 3 when random.Next(2) == 0:
                    var type = types[random.Next(types.Count)];
                    var id = goal.InterruptSpEffects.Count > 0 ? goal.InterruptSpEffects[random.Next(goal.InterruptSpEffects.Count)].Id : 5;
                    Frame("fire " + type, [id, time], () => viewer.Interrupts.Fire(type, id));
                    break;
                case 4 when goal.ObservedSpEffects.Count > 0:
                    var observed = goal.ObservedSpEffects[random.Next(goal.ObservedSpEffects.Count)];
                    var onTarget = random.Next(3) == 0;
                    Frame(onTarget ? "target effect" : "effect", [observed.Id, time], () =>
                    {
                        object owner = onTarget ? viewer.FirstPerson : viewer.TimeAct;
                        ((Action<int>)GetField(owner, onTarget ? "TargetSpEffectActivated" : "SpEffectActivated"))(observed.Id);
                        viewer.Interrupts.Update();
                    });
                    break;
                case 5 when random.Next(12) == 0:
                    Frame("stop", [], () => viewer.Simulation.Stop());
                    break;
                case 6 when !viewer.Simulation.Running:
                    Frame("start", [], () => viewer.Simulation.Start(goal, situation));
                    break;
                case 7 when random.Next(20) == 0:
                    Frame("clear", [], () => viewer.Interrupts.Clear());
                    break;
                case 0 when random.Next(4) == 0:
                    CFG.Current.LuaEditor.LuaEditor_TimeAct_Effects = true;
                    Frame("loading", [0.1f], () => viewer.Simulation.Update(0.1f));
                    CFG.Current.LuaEditor.LuaEditor_TimeAct_Effects = false;
                    break;
                default:
                    var dt = new[] { 0.016f, 0.1f, 0.5f, 1f }[random.Next(4)];
                    rolls.Next1 = random.NextDouble();
                    Frame("update", [dt, rolls.Next1], () => viewer.Simulation.Update(dt));
                    break;
            }
        }
        // Without a character it stops when the next act is due
        Frame("start", [], () => viewer.Simulation.Start(goal, situation));
        var self = viewer.Self;
        SetField(viewer, "Self", null);
        viewer.Simulation.Update(1);
        SetField(viewer, "Self", self);
        var stopped = !viewer.Simulation.Running;
        return new { Name = name, Source = src, Npc = npc, Set = set, Frames = lines, Stopped = stopped };
    }

    // --- NpcParam rows ---

    /// <summary>A game's file with the params in it, and how it is packed</summary>
    private sealed record Game(ProjectType Type, string Path, string Version, DCXType Compression);

    private static readonly Game[] Games =
    [
        new(ProjectType.DES, "param/gameparam/gameparamna.parambnd.dcx", "07D7R6", DCXType.DCX_EDGE),
        new(ProjectType.DS1R, "param/GameParam/GameParam.parambnd.dcx", "07D7R6", DCXType.DCX_DFLT_10000_24_9),
        new(ProjectType.BB, "param/gameparam/gameparam.parambnd.dcx", "13010000", DCXType.DCX_DFLT_10000_44_9),
        new(ProjectType.DS3, "Data0.bdt", "07D7R6", DCXType.DCX_DFLT_10000_44_9),
        new(ProjectType.SDT, "param/gameparam/gameparam.parambnd.dcx", "13010000", DCXType.DCX_DFLT_10000_44_9),
        new(ProjectType.ER, "regulation.bin", "11601000", DCXType.DCX_ZSTD),
        new(ProjectType.AC6, "regulation.bin", "16000100", DCXType.DCX_DFLT_11000_44_9_15),
    ];

    private static readonly string[] Characters = ["c4300", "c4301", "c1000", "c2130", "c5000", "c9999", "c0000"];
    private static readonly int[] NpcRows = [43000000, 43000010, 43000010, 4301000, 430100, 100000, 10000000, 21300, 50000099, 43019, -43000000, 99990000, 0, 999999999, 4300];
    private static readonly int[] ThinkRows = [43000010, 43000000, 43000000, 21300, 7, 100000, 50000099, 0, 0];
    private static readonly int?[] Goals = [null, 430000, 213000, 5, 0, -1];

    /// <summary>
    /// A project with an NpcParam, an NpcThinkParam and a SpEffectParam, for every game whose fields differ, and what
    /// LuaNpc says of its rows. A game folder with the one file is enough for the param bank to load.
    /// </summary>
    private static void Npcs(Fixtures fixtures)
    {
        // The paramdefs are read from the working directory, the rest from beside the program
        var data = Path.GetFullPath(Path.Join(fixtures.Directory, "../../../../../src/Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        var folder = Environment.CurrentDirectory;
        Environment.CurrentDirectory = data;
        foreach (var game in Games)
        {
            var temp = Directory.CreateTempSubdirectory("lua-sim").FullName;
            try
            {
                var file = Regulation(game);
                Directory.CreateDirectory(Path.Join(temp, "project"));
                var path = Path.Join(temp, "game", game.Path);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, file);
                fixtures.Bytes($"sim/npc_{game.Type.ToString().ToLowerInvariant()}.json", Lines([new
                {
                    Game = game.Type.ToString(), game.Path, Characters, Goals, File = Convert.ToBase64String(file), Expected = Npcs(Open(game.Type, temp))
                }]));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
        Environment.CurrentDirectory = folder;
    }

    private static List<string> Npcs(ProjectEntry project)
    {
        var lines = new List<string>();
        var param = LuaNpc.GetParam(project);
        var think = LuaNpc.GetThinkParam(project);
        var index = (Param.Row row) => Math.Max(param.Rows.ToList().IndexOf(row), think.Rows.ToList().IndexOf(row));
        foreach (var goal in Goals)
        {
            if (goal is { } id)
                lines.Add($"users {id}: {string.Join(", ", project.Handler.LuaData.UsersOf(id).Select(u => $"{u.Id} {u.Name}"))}");
            foreach (var chr in new[] { null, "c4300", "c4301", "c2130", "c8888" })
                lines.Add($"rows {goal?.ToString() ?? "-"} {chr ?? "-"}: {string.Join(' ', LuaNpc.RowsForGoal(project, goal, chr, Characters).Select(index))}");
        }
        foreach (var row in param.Rows)
        {
            foreach (var goal in Goals[..3])
            {
                var npc = LuaNpc.From(project, row, Characters, goal);
                lines.Add($"npc {index(row)} {row.ID} {goal?.ToString() ?? "-"}: {(npc == null ? "none" : $"{npc.Character} thinks {index(npc.ThinkRow)}")}");
                if (npc == null || goal != null)
                    continue;
                lines.Add($"  '{npc.Label}' offsets {string.Join(", ", npc.AnimationOffsets.Select(o => $"{o.Offset} ({o.Source})"))} variation {npc.BehaviorVariation?.ToString() ?? "-"}" +
                          $" residents {string.Join(", ", npc.ResidentSpEffects.Select(s => $"{s.Id} {s.Slot}"))}");
                lines.Add($"  radius {N(npc.MapHitRadius)} turn {(npc.TurnVelocity is { } turn ? N(turn) : "-")} masks {(npc.Masks == null ? "-" : string.Concat(npc.Masks))}" +
                          $" source {(npc.Source is { } s ? $"{s.Model} {s.Animations} {s.Textures}" : "-")}");
                lines.Add($"  has {List(new[] { 0, 10, 20, 30 }.Select(i => B(npc.HasResidentSpEffect(i))))} candidates {List(npc.Candidates(3000).Select(c => $"{c}"))}");
            }
        }
        // Fields of every type, one the games write in another case, and none
        foreach (var row in think.Rows)
            lines.Add($"think {index(row)}: {List(new[] { "logicId", "battleGoalID", "BattleGoalID", "maxBackhomeDist", "eye_dist", "ear_dist", "enableNaviFlg_Edge", "TeamAttackEffectivity", "goalAction_ToCaution", "pad0", "pad2", "nothing" }.Select(f => N(LuaNpc.ReadField(row, f))))}");
        return lines;
    }

    private static byte[] Regulation(Game game)
    {
        var random = new Random(game.Type.ToString().Sum(c => c));
        int[] effects = [10, 20, 30, 40];
        var files = new[] { ("NpcParam", NpcRows), ("NpcThinkParam", ThinkRows), ("SpEffectParam", effects) }.Select((param, index) =>
            new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{param.Item1}.param", Rows(game, param.Item1, param.Item2, random).Write())).ToList();
        if (game.Type is ProjectType.DES or ProjectType.DS1R)
            return new BND3 { Files = files, Version = game.Version }.Write(game.Compression);
        var binder = new BND4 { Files = files, Version = game.Version, Compression = game.Compression };
        var iv = new byte[16];
        return game.Type switch
        {
            ProjectType.DS3 => SFUtil.EncryptDS3Regulation(binder, iv),
            ProjectType.ER => SFUtil.EncryptERRegulation(binder, iv),
            ProjectType.AC6 => SFUtil.EncryptAC6Regulation(binder, iv),
            _ => binder.Write(game.Compression),
        };
    }

    private static Param Rows(Game game, string name, int[] ids, Random random)
    {
        var folder = Path.Join("Assets", "PARAM", game.Type.ToString(), "Defs");
        var file = new[] { name, name.Replace("SpEffectParam", "SpEffect") }.Select(n => Path.Join(folder, $"{n}.xml")).First(File.Exists);
        var isOld = game.Type is ProjectType.DES or ProjectType.DS1R;
        var param = new Param(PARAMDEF.XmlDeserialize(file, true), game.Type == ProjectType.DES, ulong.TryParse(game.Version, out var version) ? version : 0)
        {
            Format2D = isOld ? Param.FormatFlags1.None : Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
            Format2E = isOld ? Param.FormatFlags2.None : Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = isOld ? (byte)0 : (byte)203,
        };
        foreach (var id in ids)
        {
            var row = new Param.Row(id, random.Next(3) switch { 0 => null, 1 => "", _ => $"{name} {param.Rows.Count}" }, param);
            foreach (var cell in row.Cells)
            {
                if (Value(cell.Def.InternalName, random) is not { } value || cell.Value is not IConvertible old)
                    continue;
                cell.SetValue(Convert.ChangeType(value, old.GetType(), CultureInfo.InvariantCulture));
            }
            param.AddRow(row);
        }
        return param;
    }

    /// <summary>What a field is set to, or null to leave it</summary>
    private static object Value(string field, Random random)
    {
        int Of(params int[] values) => values[random.Next(values.Length)];
        field = field.ToLowerInvariant();
        if (field.StartsWith("speffectid"))
            return Of(-1, 0, 0, 10, 20, 30, 40, 50);
        if (field.StartsWith("modeldispmask"))
            return Of(0, 1);
        return field switch
        {
            "animidoffset" or "animidoffset2" => Of(-1, 0, 100, 1000000, 2000000),
            "behaviorvariationid" => Of(0, 43000, 430100),
            "hitradius" => Of(0, 1, 3) * 0.55,
            "turnvellocity" => Of(-90, 0, 90, 360),
            "normalchangemodelid" or "normalchangeanimchrid" or "normalchangetexchrid" => Of(-1, 0, 0, 4301, 2130, 8888, 4300),
            "logicid" or "battlegoalid" => Of(-1, 0, 5, 430000, 213000),
            "maxbackhomedist" or "eye_dist" or "ear_dist" or "teamattackeffectivity" or "goalaction_tocaution" => Of(0, 3, 25),
            _ => null,
        };
    }

    private static ProjectEntry Open(ProjectType game, string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Handler = new ProjectEditorHandler(entry);
        var data = entry.Handler.ParamData = new ParamData(entry);
        data.SetupParamDefs().Wait();
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.VanillaBank = new("Vanilla", entry, entry.VFS.VanillaFS);
        data.PrimaryBank.Load().Wait();
        entry.Handler.LuaData = new LuaData(entry);
        return entry;
    }
}

/// <summary>Scripts made up for this in the style of the games' AI scripts, and random ones</summary>
public static class SimScripts
{
    /// <summary>What the battle scripts use of aicommon</summary>
    public static readonly string[] Libraries =
    [
        """
        TARGET_SELF = 0
        TARGET_ENE_0 = 1
        POINT_EVENT = 100
        ROLE_TYPE_None = -1
        ROLE_TYPE_Attack = 0
        ROLE_TYPE_Torimaki = 1
        ROLE_TYPE_Kankyaku = 2
        AI_DIR_TYPE_F = 1
        AI_DIR_TYPE_B = 2
        GOAL_COMMON_Wait = 2000
        GOAL_COMMON_ApproachTarget = 2004
        NPC_ATK_R1 = 3000
        NPC_ATK_R1 = 3001
        SP_EFFECT_Guard = 14
        Weight_Small = 12.5
        local NotSeen = 5

        -- Is there room to go dist meters at an angle?
        function SpaceCheck(ai, goal, angle, dist)
            local wanted = dist + ai:GetMapHitRadius(TARGET_SELF)
            local open = ai:GetExistMeshOnLineDistSpecifyAngleEx(TARGET_SELF, angle, wanted, AI_DIR_TYPE_F, 1, 0)
            return open > dist - 0.5
        end

        -- 1 for each side with room
        function SidesWithRoom(ai, goal, dist)
            local sides = 0
            if SpaceCheck(ai, goal, -90, dist) then
                sides = sides + 1
            end
            if SpaceCheck(ai, goal, 90, dist) == true then
                sides = sides + 1
            end
            return sides
        end

        function IsNear(ai, near)
            return ai:GetDist(TARGET_ENE_0) <= near
        end

        function NearOrBehind(ai, near)
            return IsNear(ai, near) or ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_B, 120)
        end

        -- One that asks itself, one with a loop, one that can't be decided and one that says nothing
        function Recursive(ai, n)
            if ai:IsTargetGuard(TARGET_ENE_0) then return n end
            return Recursive(ai, n)
        end

        function Looping(ai)
            for i = 1, 3 do
                if ai:IsTargetGuard(TARGET_ENE_0) then return true end
            end
            return false
        end

        function LoopOnly(ai)
            while true do
            end
        end

        function Guess(ai)
            if ai:HasSpecialEffectId(TARGET_SELF, 77) then return 5 end
            return 1
        end

        function Nothing(ai)
            local seen = ai:GetDist(TARGET_ENE_0)
        end

        function Deep1(ai) return ai:IsTargetGuard(TARGET_ENE_0) end
        function Deep2(ai) return Deep1(ai) end
        function Deep3(ai) return Deep2(ai) end
        function Deep4(ai) return Deep3(ai) end
        function Deep5(ai) return Deep4(ai) end
        function Deep6(ai) return Deep5(ai) end
        """,
        """
        function EZOP_CActLot(tbl, act, weight, otherwise, c1, c2, c3)
            if (c1 == nil or c1 == true) and (c2 == nil or c2 == true) and (c3 == nil or c3 == true) then
                tbl[act] = weight
            else
                tbl[act] = otherwise
            end
        end

        function EZOP_SetAct_Approach(ai, life, target, near)
            local record = {EZOP_OPERATION.MOVE_APPROACH, life, {target, _FAST = true}, {
                {"near", EZOP_OpEndChk_CloserThan, {target, near}},
                {"late", EZOP_OpEndChk_FartherThan, {target, near * 10}}}}
            return record
        end

        function EZOP_SetAct_Leave(ai, life, target, far)
            return {EZOP_OPERATION.MOVE_LEAVE, life, {}, {{"far", EZOP_OpEndChk_FartherThan, {target, far}}}}
        end

        function EZOP_SetAct_Attack(ai, life, button)
            local record = {}
            return {EZOP_OPERATION.ATTACK, life, {button}, {}}
        end

        function EZOP_SetAct_Move(ai, kind, life)
            if kind == 1 then
                return {EZOP_OPERATION.MOVE_SIDEWAY, life}
            elseif kind == 2 then
                return {EZOP_OPERATION.TURN_TO, life}
            elseif kind == 3 then
                return {EZOP_OPERATION.WAIT, life}
            elseif kind == 4 then
                return {NPC_ATK_R1, life}
            end
            return {kind, life}
        end

        function EZOP_SetAct_Bad(ai)
            return 5
        end

        function SpaceCheck(ai, goal)
            return false
        end

        -- What a script asks here is looked up by where it is, in the wrong script
        function EZOP_SetAct_Timed(ai, life)
            return {EZOP_OPERATION.MOVE_LEAVE, SetCoolTime(ai, nil, 3000, 5, life, 1)}
        end

        function Reach(ai, near)
            if ai:GetDist(TARGET_ENE_0) < near then return true end
            return false
        end

        function Nested(ai)
            return Reach(ai, ai:GetMapHitRadius(TARGET_SELF) + ai:GetExcelParam(AI_EXCEL_THINK_PARAM_TYPE__reach) + Phase)
        end
        """,
    ];

    public sealed record Sample(string Name, string Source, bool Fights = false);

    public static readonly List<Sample> All =
    [
        new("table", """
            RegisterTableGoal(GOAL_Hound990100_Battle, "Hound990100_Battle")
            REGISTER_GOAL_NO_SUB_GOAL(GOAL_Hound990100_Battle, true)
            Goal.Initialize = function (f1_arg0, f1_arg1, f1_arg2, f1_arg3)
                f1_arg1:AddObserveSpecialEffectAttribute(TARGET_SELF, 5030)
                f1_arg1:AddObserveSpecialEffectAttribute(TARGET_ENE_0, 100210)
            end
            Goal.Activate = function (f2_arg0, f2_arg1, f2_arg2)
                Init_Pseudo_Global(f2_arg1, f2_arg2)
                f2_arg1:SetStringIndexedNumber("Dist_Step_Small", 2)
                f2_arg1:SetStringIndexedNumber("Dist_Step_Large", 4.5)
                f2_arg1:AddObserveSpecialEffectAttribute(TARGET_SELF, 5031)
                local f2_local0 = {}
                local f2_local1 = {}
                local f2_local2 = {}
                Common_Clear_Param(f2_local0, f2_local1, f2_local2)
                local f2_local3 = f2_arg1:GetDist(TARGET_ENE_0)
                local f2_local4 = f2_arg1:GetHpRate(TARGET_SELF)
                local f2_local5 = f2_arg1:GetRandam_Int(1, 100)
                local f2_local6 = f2_arg1:GetEventRequest()
                local f2_local7 = f2_arg1:GetEventRequest()
                if f2_arg1:IsInsideTargetCustom(TARGET_SELF, TARGET_ENE_0, AI_DIR_TYPE_B, 180, 180, 999) then
                    f2_local0[1] = 0
                    f2_local0[20] = 100
                elseif f2_local3 >= 8 then
                    f2_local0[1] = 30
                    f2_local0[2] = 0
                    f2_local0[3] = 70
                    f2_local0[4] = 5.5
                elseif f2_local3 >= 3 and f2_local4 <= 0.5 then
                    f2_local0[1] = 20
                    f2_local0[2] = 40
                    if not f2_arg1:HasSpecialEffectId(TARGET_SELF, 5030) then
                        f2_local0[3] = -10
                    else
                        f2_local0[3] = f2_local5
                    end
                else
                    f2_local0[1] = 50
                    f2_local0[4] = 25
                end
                if f2_local6 == 10 then
                    f2_local0[2] = 100
                end
                if SpaceCheck(f2_arg1, f2_arg2, 180, f2_arg1:GetStringIndexedNumber("Dist_Step_Small")) == false then
                    f2_local0[4] = 0
                end
                if Weight_Small > f2_local0[4] then
                    f2_local0[4] = f2_local0[4] + 1
                end
                f2_local0[1] = SetCoolTime(f2_arg1, f2_arg2, 3000, 8, f2_local0[1], 1)
                f2_local0[2] = SetCoolTime(f2_arg1, f2_arg2, 3001, 15, f2_local0[2], 0)
                f2_local0[3] = SetCoolTime(f2_arg1, f2_arg2, 3002, 10, f2_local0[3], 1)
                f2_local1[1] = REGIST_FUNC(f2_arg1, f2_arg2, Hound990100_Act01)
                f2_local1[2] = REGIST_FUNC(f2_arg1, f2_arg2, Hound990100_Act02)
                f2_local1[3] = REGIST_FUNC(f2_arg1, f2_arg2, Hound990100_Act03)
                f2_local1[4] = REGIST_FUNC(f2_arg1, f2_arg2, Hound990100_Act04)
                f2_local1[20] = REGIST_FUNC(f2_arg1, f2_arg2, Hound990100_Act20)
                f2_local1[21] = REGIST_FUNC(f2_arg1, f2_arg2, Elsewhere_Act21)
                local f2_local8 = REGIST_FUNC(f2_arg1, f2_arg2, Hound990100_ActAfter_AdjustSpace)
                Common_Battle_Activate(f2_arg1, f2_arg2, f2_local0, f2_local1, f2_local8, f2_local2)
            end

            function Hound990100_Act01(f3_arg0, f3_arg1, f3_arg2)
                local f3_local0 = 4.2 - f3_arg0:GetMapHitRadius(TARGET_SELF)
                local f3_local1 = f3_local0 + 1
                local f3_local2 = f3_arg0:GetRandam_Int(1, 100)
                local f3_local3 = 3000
                local f3_local4 = 3010
                Approach_Act_Flex(f3_arg0, f3_arg1, f3_local0, f3_local1, 999, 100, 0, 5, 6)
                if f3_local2 <= 40 then
                    f3_arg1:AddSubGoal(GOAL_COMMON_AttackTunableSpin, 10, f3_local3, TARGET_ENE_0, 5, 0, 0, 0, 0)
                else
                    f3_arg1:AddSubGoal(GOAL_COMMON_ComboAttackTunableSpin, 10, f3_local3, TARGET_ENE_0, 5, 0, 0)
                    f3_arg1:AddSubGoal(GOAL_COMMON_ComboFinal, 10, f3_local4, TARGET_ENE_0, 999, 0, 0)
                end
                GetWellSpace_Odds = 100
                return GetWellSpace_Odds
            end

            function Hound990100_Act02(f4_arg0, f4_arg1, f4_arg2)
                if f4_arg0:GetDist(TARGET_ENE_0) >= 5 then
                    f4_arg1:AddSubGoal(GOAL_COMMON_ApproachTarget, 5, TARGET_ENE_0, 3, TARGET_SELF, false, -1)
                elseif f4_arg0:GetNumber(3) == 1 then
                    f4_arg1:AddSubGoal(GOAL_COMMON_Turn, 2, TARGET_ENE_0, 20, -1, GOAL_RESULT_Success, true)
                else
                    f4_arg1:AddSubGoal(GOAL_COMMON_SidewayMove, f4_arg0:GetRandam_Float(1.5, 3), TARGET_ENE_0, f4_arg0:GetRandam_Int(0, 1), 60, true, true, -1)
                end
                f4_arg1:AddSubGoal(GOAL_COMMON_Wait, f4_arg0:GetRandam_Float(0.3, 0.8), TARGET_ENE_0)
            end

            function Hound990100_Act03(f5_arg0, f5_arg1, f5_arg2)
                f5_arg1:AddSubGoal(GOAL_COMMON_LeaveTarget, 4, TARGET_ENE_0, 7, TARGET_ENE_0, true, -1)
                f5_arg1:AddSubGoal(GOAL_COMMON_SpinStep, 5, 702, TARGET_ENE_0, 0, AI_DIR_TYPE_B, 0)
                while f5_arg0:GetDist(TARGET_ENE_0) > 3 do
                    f5_arg1:AddSubGoal(GOAL_COMMON_Wait, 1)
                end
            end

            function Hound990100_Act04(f6_arg0, f6_arg1, f6_arg2)
                Hound990100_Helper(f6_arg0, f6_arg1)
                Hound990100_Act04(f6_arg0, f6_arg1, f6_arg2)
                f6_arg1:AddSubGoal(GOAL_COMMON_ToTargetWarp, 5, TARGET_ENE_0, AI_DIR_TYPE_F, 5)
            end

            function Hound990100_Helper(f7_arg0, f7_arg1)
                f7_arg1:AddSubGoal(GOAL_COMMON_StepSafety, 3, -1, 2, 5, 5, TARGET_ENE_0, 4)
                f7_arg1:AddSubGoal(GOAL_COMMON_NonspinningAttack, 10, 3005, TARGET_ENE_0)
            end

            function Hound990100_Act20(f8_arg0, f8_arg1, f8_arg2)
                local target = TARGET_ENE_0
                f8_arg1:AddSubGoal(GOAL_COMMON_Turn, 3, TARGET_ENE_0)
                f8_arg1:AddSubGoal(GOAL_COMMON_ToTargetWarp, 5, target)
                f8_arg1:AddSubGoal("Odd" .. 5, 5, 3000.5, 1)
                f8_arg1:AddSubGoal(GOAL_COMMON_FlexibleSideway, 5, TARGET_ENE_0, 1)
            end

            function Hound990100_ActAfter_AdjustSpace(f9_arg0, f9_arg1, f9_arg2)
                if f9_arg0:GetDist(TARGET_ENE_0) <= f9_arg0:GetStringIndexedNumber("Dist_Step_Large") then
                    f9_arg1:AddSubGoal(GOAL_COMMON_StepSafety, 2, -1, 0, -1, -1, TARGET_ENE_0, 4)
                end
            end

            Goal.Update = function (f10_arg0, f10_arg1, f10_arg2)
                return Update_Default_NoSubGoal(f10_arg0, f10_arg1, f10_arg2)
            end
            Goal.Interrupt = function (f11_arg0, f11_arg1, f11_arg2)
                if f11_arg1:IsInterupt(INTERUPT_ActivateSpecialEffect) then
                    if f11_arg1:GetSpecialEffectActivateInterruptId(5030) then
                        f11_arg2:ClearSubGoal()
                        f11_arg2:AddSubGoal(GOAL_COMMON_ComboFinal, 10, 3020, TARGET_ENE_0, 999, 0, 0)
                        return true
                    elseif f11_arg1:GetSpecialEffectActivateInterruptId(100210) then
                        f11_arg1:Replaning()
                        return true
                    end
                end
                if f11_arg1:IsInterupt(INTERUPT_Damaged) and f11_arg1:GetDist(TARGET_ENE_0) < 4 then
                    f11_arg2:AddSubGoal(GOAL_COMMON_Wait, 1)
                    f11_arg2:ClearSubGoal()
                    Hound990100_Act03(f11_arg1, f11_arg2, nil)
                    return true
                end
                if f11_arg1:IsInterupt(INTERUPT_ParryTiming) then
                    return f11_arg1:GetNumber(1) == 0
                end
                return false
            end
            """, true),
        new("methods and kengeki", """
            RegisterTableGoal(GOAL_Helper900_AfterAttackAct, "Helper900_AfterAttackAct")
            Goal.Activate = function (self, ai, goal)
                goal:AddSubGoal(GOAL_COMMON_Wait, 1, TARGET_ENE_0)
            end
            RegisterTableGoal(GOAL_Monk900_Battle, "Monk900_Battle")
            Goal.Activate = function (self, ai, goal)
                Init_Pseudo_Global(ai, goal)
                local probabilities = {}
                local acts = {}
                local params = {}
                Common_Clear_Param(probabilities, acts, params)
                local targetDist = ai:GetDist(TARGET_ENE_0)
                local role = ai:GetTeamOrder(ORDER_TYPE_Role)
                local ninsatu = ai:GetNinsatsuNum()
                if self:Kengeki_Activate(ai, goal) then
                    return
                end
                if role == ROLE_TYPE_Kankyaku then
                    probabilities[30] = 100
                elseif ROLE_TYPE_Torimaki == role then
                    probabilities[31] = 60
                    probabilities[1] = 40
                elseif ninsatu <= 1 or ai:IsTargetGuard(TARGET_ENE_0) then
                    probabilities[1] = 10
                    probabilities[2] = 200
                elseif targetDist <= 3.5 - ai:GetMapHitRadius(TARGET_SELF) then
                    probabilities[2] = 100
                else
                    probabilities[1] = 100
                    probabilities[2] = 100
                end
                if SidesWithRoom(ai, goal, 2) == 3 then
                    probabilities[31] = 0
                end
                if ai:GetExcelParam(AI_EXCEL_THINK_PARAM_TYPE__thinkAttr_doAdmirer) == 1 and ai:HasSpecialEffectId(TARGET_ENE_0, SP_EFFECT_Guard) then
                    probabilities[1] = 0
                end
                acts[1] = REGIST_FUNC(ai, goal, self.Act01)
                acts[2] = REGIST_FUNC(ai, goal, Goal.Act02)
                acts[30] = REGIST_FUNC(ai, goal, self.Act30)
                acts[31] = REGIST_FUNC(ai, goal, self.Act31)
                local after = REGIST_FUNC(ai, goal, self.ActAfter_AdjustSpace)
                Common_Battle_Activate(ai, goal, probabilities, acts, after, params)
            end
            Goal.Kengeki_Activate = function (self, ai, goal)
                local tbl = {}
                local funcs = {}
                local params = {}
                local id = ReturnKengekiSpecialEffect(ai)
                if id == 0 then
                    return false
                elseif id == 200200 then
                    tbl[1] = 100
                    tbl[2] = 50
                elseif id == 200201 then
                    tbl[2] = 100
                end
                tbl[1] = SetCoolTime(ai, goal, 3050, 6, tbl[1], 1)
                funcs[1] = REGIST_FUNC(ai, goal, self.Kengeki01)
                funcs[2] = REGIST_FUNC(ai, goal, self.Kengeki02)
                local after = REGIST_FUNC(ai, goal, self.ActAfter_AdjustSpace)
                return Common_Kengeki_Activate(ai, goal, tbl, funcs, after, params)
            end
            Goal.Act01 = function (ai, goal, params)
                local range = 3 - ai:GetMapHitRadius(TARGET_SELF)
                Approach_Act_Flex(ai, goal, range, range + 2, range + 3, 100, 0, 2.5, 3)
                goal:AddSubGoal(GOAL_COMMON_ComboAttackTunableSpin, 10, 3000, TARGET_ENE_0, 9999, 0, 0, 0, 0)
                goal:AddSubGoal(GOAL_COMMON_ComboFinal, 10, 3001, TARGET_ENE_0, 9999, 0, 0, 0, 0)
            end
            Goal.Act02 = function (ai, goal, params)
                goal:AddSubGoal(GOAL_COMMON_AttackTunableSpin, 10, ai:HasSpecialEffectId(TARGET_SELF, 7) and 3004 or 3005, TARGET_ENE_0)
            end
            Goal.Act30 = function (ai, goal, params)
                goal:AddSubGoal(GOAL_COMMON_SidewayMove, 3, TARGET_ENE_0, SidesWithRoom(ai, goal, 1), ai:GetRandam_Int(30, 45), true, true, -1)
            end
            Goal.Act31 = function (ai, goal, params)
                if SpaceCheck(ai, goal, 180, 2) then
                    goal:AddSubGoal(GOAL_COMMON_LeaveTarget, 3, TARGET_ENE_0, 6, TARGET_ENE_0, ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_F, 90), -1)
                end
            end
            Goal.Kengeki01 = function (ai, goal, params)
                goal:ClearSubGoal()
                goal:AddSubGoal(GOAL_COMMON_ComboRepeat, 5, 3050, TARGET_ENE_0, 9999, 0)
            end
            Goal.Kengeki02 = function (ai, goal, params)
                goal:AddSubGoal(GOAL_COMMON_ComboFinal, 5, 3060, TARGET_ENE_0, 9999, 0)
            end
            Goal.ActAfter_AdjustSpace = function (ai, goal, params)
                goal:AddSubGoal(GOAL_Helper900_AfterAttackAct, 10)
            end
            Goal.Parry = function (ai, goal, chance)
                if ai:GetDist(TARGET_ENE_0) < 3 then
                    goal:AddSubGoal(GOAL_COMMON_EndureAttack, 0.3, 3100, TARGET_ENE_0, 9999, 0)
                    return true
                end
                return false
            end
            Goal.Interrupt = function (self, ai, goal)
                local effect = ai:GetSpecialEffectActivateInterruptType(0)
                if ai:IsLadderAct(TARGET_SELF) then
                    return false
                end
                if ai:IsInterupt(INTERUPT_ParryTiming) then
                    self.Parry(ai, goal, 50)
                    return true
                end
                if ai:IsInterupt(INTERUPT_ShootImpact) and Goal.Parry(ai, goal, 5) then
                    return true
                end
                if ai:IsInterupt(INTERUPT_ActivateSpecialEffect) then
                    if ai:GetSpecialEffectActivateInterruptId(107710) or ai:GetSpecialEffectActivateInterruptId(-5) then
                        goal:ClearSubGoal()
                        ai:Replaning()
                        return true
                    end
                end
            end
            """, true),
        new("globals", """
            local f0_local0 = 0.4
            local f0_local1 = 2.6 - f0_local0
            local f0_local2, f0_local3 = 5
            local f0_local4 = {_GOOD = 1, _BAD = 2, [5] = 7, 8, 9, [TARGET_SELF] = 3}
            function OnIf_104000(arg0, arg1, arg2) end
            function Priest_Fist104000Battle_Activate(arg0, arg1)
                local weights = {}
                local acts = {}
                local dist = arg0:GetDist(TARGET_ENE_0)
                local rate = arg0:GetHpRate(TARGET_SELF)
                f0_local2 = f0_local2 + 1
                if dist >= f0_local1 and f0_local4._GOOD == 1 then
                    weights[1] = 60
                    weights[2] = f0_local2
                elseif f0_local4[5] == 7 and f0_local4[1] < f0_local4[2] and f0_local3 == nil then
                    weights[1] = 20
                    weights[2] = 80
                end
                if not PhaseTwo then
                    weights[3] = 0
                elseif PhaseTwo == true then
                    weights[3] = f0_local4[TARGET_SELF] * 10
                end
                if arg0:GetRandam_Int(0, 100) > BackSlash_Int then
                    weights[1] = 1
                end
                acts[1] = REGIST_FUNC(arg0, arg1, Priest_Fist104000_Act01)
                acts[2] = REGIST_FUNC(arg0, arg1, Priest_Fist104000_Act02)
                acts[3] = REGIST_FUNC(arg0, arg1, Priest_Fist104000_Act02)
                local after = REGIST_FUNC(arg0, arg1, Priest_Fist104000_After)
                Common_Battle_Activate(arg0, arg1, weights, acts, after)
            end
            function Priest_Fist104000_Act01(ai, goal, params)
                goal:AddSubGoal(GOAL_COMMON_ApproachSettingDirection, 5, TARGET_ENE_0, f0_local1, TARGET_SELF, true, -1)
                goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000 + f0_local2, TARGET_ENE_0, DIST_Middle)
            end
            function Priest_Fist104000_Act02(ai, goal, params)
                goal:AddSubGoal(GOAL_COMMON_SpecialTurn, 10, TARGET_ENE_0, 0, 0)
                goal:AddSubGoal(GOAL_COMMON_Turn_Fast, 10, TARGET_ENE_0, 15, 0)
                goal:AddSubGoal(GOAL_COMMON_GuardBreakAttack, 10, 3003, TARGET_ENE_0, DIST_Middle, 0)
            end
            function Priest_Fist104000_After(ai, goal) end
            function Priest_Fist104000Battle_Interupt(ai, goal)
                if ai:IsInterupt(INTERUPT_FindAttack) and dist == nil then
                    Priest_Fist104000_Act02(ai, goal)
                    Priest_Fist104000_Act01(ai, goal)
                    return 1
                end
                return
            end
            function Priest_Fist104000Battle_Update(ai, goal) return GOAL_RESULT_Continue end
            """, true),
        new("odds", """
            RegisterTableGoal(GOAL_Knight1100_Battle, "Knight1100_Battle")
            Goal.Activate = function (self, ai, goal)
                local dist = ai:GetDist(TARGET_ENE_0)
                local roll = ai:GetRandam_Int(1, 100)
                local w1 = 30
                local w2 = 0
                local w3 = 20
                if dist >= 6 then
                    w1 = 70
                    w2 = 30
                    w3 = 0
                elseif ai:IsInsideTargetEx(TARGET_ENE_0, TARGET_SELF, AI_DIR_TYPE_B, 90, 5) then
                    w2 = 100 - w1
                end
                if roll <= w1 then
                    goal:AddSubGoal(GOAL_COMMON_ApproachTarget, 5, TARGET_ENE_0, 2, TARGET_SELF, false, -1)
                    goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000, TARGET_ENE_0, 3)
                elseif roll <= w1 + w2 then
                    Knight1100_Combo(ai, goal)
                elseif roll <= w1 + w2 + w3 then
                    goal:AddSubGoal(GOAL_COMMON_Wait, 2, TARGET_ENE_0)
                elseif roll <= w1 + w2 + w3 + 15 then
                    goal:AddSubGoal(GOAL_COMMON_LeaveTarget, 2)
                else
                    goal:AddSubGoal(GOAL_COMMON_Turn, 2)
                end
                w1 = 1000
                goal:AddSubGoal(GOAL_COMMON_Wait, 9)
            end
            function Knight1100_Combo(ai, goal)
                goal:AddSubGoal(GOAL_COMMON_ComboAttack, 10, 3010, TARGET_ENE_0, 3)
                goal:AddSubGoal(GOAL_COMMON_ComboFinal, 10, 3011, TARGET_ENE_0, 3)
            end
            Goal.Interupt = function (self, ai, goal) return false end
            """, true),
        new("direct", """
            RegisterTableGoal(GOAL_Statue_BATTLE_20, "Statue")
            Goal.Activate = function (self, ai, goal)
                local dist = ai:GetDist(TARGET_ENE_0)
                if NearOrBehind(ai, 4) then
                    goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000, TARGET_ENE_0, 3)
                elseif ai:IsStartAttack() then
                    goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3001, TARGET_ENE_0, 3)
                elseif dist < 20 then
                    Statue_Sub(ai, goal)
                end
                repeat
                    dist = dist + 1
                until dist > 5
                do
                    goal:AddSubGoal(GOAL_COMMON_Wait, 3)
                end
            end
            function Statue_Sub(ai, goal)
                goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3002, TARGET_ENE_0, 3)
                Statue_Sub2(ai, goal)
            end
            function Statue_Sub2(ai, goal)
                Statue_Sub(ai, goal)
                goal:AddSubGoal(GOAL_COMMON_SomethingElse, 1)
            end
            """, true),
        new("tactics", """
            local f0_local0 = 1100
            local f0_local1 = {_NEAR = 1, _FAR = 2}
            local function Tactics(ai, goal)
                return 1
            end
            local f0_local2 = function (ai, goal)
                local tbl = {}
                local near = ai:GetOriginDist(TARGET_ENE_0)
                local isBehind = ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_B, 120)
                if near <= 150 then
                    tbl[1] = 100
                    tbl[2] = 20
                elseif near <= 400 then
                    tbl[1] = 40
                    tbl[3] = 60
                else
                    tbl[4] = 10
                end
                EZOP_CActLot(tbl, 2, 80, 5, near <= 300, not isBehind)
                EZOP_CActLot(tbl, 3, 35, 0, ai:HasSpecialEffectId(TARGET_ENE_0, 12))
                EZOP_CActLot(tbl, 5, 15, 1)
                EZOP_SetCoolTime(ai, tbl, 1, 6, 0)
                EZOP_SetCoolTime(ai, tbl, 3, 12.5, 2)
                EZOP_SetCoolTime(ai, other, 4, 12.5, 2)
                return EZOP_MakeActLotTable(tbl)
            end
            TacCtrlFuncArr[f0_local0] = f0_local2
            OpSetArr[f0_local0] = {
                [1] = function (ai, goal)
                    local arr = {}
                    arr:Add(EZOP_SetAct_Approach(ai, 4, TARGET_ENE_0, 120))
                    arr:Add(EZOP_SetAct_Attack(ai, 3, NPC_ATK_R1))
                    return arr
                end,
                [2] = function (ai, goal)
                    local arr = {}
                    if ai:GetOriginDist(TARGET_ENE_0) > 3 then
                        arr:Add(EZOP_SetAct_Leave(ai, 5, TARGET_ENE_0, 250))
                    end
                    arr:Add(EZOP_SetAct_Move(ai, 1, 2.5))
                    arr:Add(EZOP_SetAct_Move(ai, 2, 1))
                    arr:Add(EZOP_SetAct_Move(ai, 3, 1))
                    arr:Add(EZOP_SetAct_Move(ai, 4, 1))
                    arr:Add(EZOP_SetAct_Move(ai, EZOP_OPERATION.MOVE_APPROACH, 5))
                    arr:Add(EZOP_SetAct_Move(ai, EZOP_OPERATION.MOVE_LEAVE, 5))
                    arr:Add(EZOP_SetAct_Move(ai, 5, "x"))
                    arr:Add(EZOP_SetAct_Move(ai, SOMETHING_Else, 5))
                    arr:Add(EZOP_SetAct_Move(ai, ai:GetNumber(1), 5))
                    arr:Add(EZOP_SetAct_Bad(ai))
                    arr:Add(EZOP_Unknown(ai, 1))
                    return arr
                end,
                [3] = Tactics,
                [4] = function (ai, goal) end,
                [4.5] = function (ai, goal) end,
                function (ai, goal) end,
            }
            function InterrunptCallBack_1100(ai, goal)
                if ai:IsInterupt(INTERUPT_BoostStart) then
                    goal:ClearSubGoal()
                    return true
                end
            end
            function SetUp_1100(ai, goal)
                EZOP_SetUpInterruptFunc(ai, InterrunptCallBack_1100)
                ai:AddObserveSpecialEffectAttribute(TARGET_SELF, 40)
            end
            """, true),
        new("table in one go", """
            RegisterTableGoal(GOAL_Friend_Battle, "Friend_Battle")
            Goal.Activate = function (self, ai, goal)
                local weights = {}
                local acts = {[1] = REGIST_FUNC(ai, goal, Friend_Act01), [2] = REGIST_FUNC(ai, goal, Friend_Act02), [3] = 5, REGIST_FUNC(ai, goal, X)}
                local d = ai:GetDist(TARGET_ENE_0)
                if ai:GetTeamOrder(ORDER_TYPE_Role) == ROLE_TYPE_Attack and d < 6 then
                    weights[1] = 100
                else
                    if d == ai:GetNumber(2) then weights[1] = 5 end
                    weights[2] = 1
                end
                weights[1], weights[2] = weights[2], 7
                for i = 1, 3 do weights[1] = 50 end
                Common_Battle_Activate(ai, goal, weights, acts, nil, {})
            end
            function Friend_Act01(ai, goal) goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000) end
            local function Friend_Act02(ai, goal) goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000) end
            """, true),
        new("helpers", """
            RegisterTableGoal(GOAL_Odd_Battle, "Odd_Battle")
            function Own(ai, x) return ai:GetDist(TARGET_ENE_0) + x end
            function OwnWeights(tbl, act) tbl[act] = 33 tbl[act + 1] = "x" tbl[nil] = 5 other[act] = 1 end
            function Odd_Pick(ai, goal)
                local weights = {}
                local acts = {}
                weights[1] = Own(ai, 5)
                weights[2] = Guess(ai) * 10
                acts[1] = REGIST_FUNC(ai, goal, Odd_Act01)
                Common_Battle_Activate(ai, goal, weights, acts, after)
            end
            Goal.Activate = function (self, ai, goal)
                local weights = {}
                local acts = {}
                local near = NearOrBehind(ai, 5)
                local room = SpaceCheck(ai, goal, 90, UnknownDist)
                if ai:IsStartAttack() then
                    Odd_Pick(ai, goal)
                    return
                end
                if near and room then weights[1] = 100 end
                if SpaceCheck(ai, goal, 45, ai:GetDist(TARGET_ENE_0)) then weights[2] = 50 end
                if Recursive(ai, 1) or Looping(ai) or LoopOnly(ai) then weights[3] = 5 end
                if Nothing(ai) == false then weights[3] = 6 end
                if Deep3(ai) then weights[3] = 7 end
                if Deep6(ai) == true then weights[3] = 8 end
                if Deep2(ai) then weights[4] = 9 end
                if ai:IsExistMeshOnLine(TARGET_SELF, AI_DIR_TYPE_B, 3) then weights[4] = Own(ai, 0.5) end
                if ai:GetExistMeshOnLineDist(TARGET_SELF, AI_DIR_TYPE_B, near) == 3 then weights[4] = 1 end
                if ai:GetToTargetAngle(TARGET_ENE_0) >= 90 and ai:GetToTargetAngle(TARGET_ENE_0) <= 270 then weights[4] = 2 end
                if ai:GetRelativeAngleFromTarget(TARGET_ENE_0) > 180 or ai:GetDistYSigned(TARGET_ENE_0) == 0 then weights[5] = 2 end
                if ai:IsInsideTargetCustom(TARGET_ENE_0, TARGET_SELF, AI_DIR_TYPE_ToF, 180, 180, 999) then weights[5] = 3 end
                if ai:IsInsideTargetCustom(TARGET_SELF, TARGET_SELF, AI_DIR_TYPE_F, 180, 180, 999) then weights[5] = 4 end
                OwnWeights(weights, 6)
                acts[1] = REGIST_FUNC(ai, goal, Odd_Act01)
                acts[7] = REGIST_FUNC(ai, goal, Odd_Act01)
                acts[8] = REGIST_FUNC(ai, goal, ai.Act)
                acts[9.7] = REGIST_FUNC(ai, goal, Odd_Act01)
                acts[-1] = REGIST_FUNC(ai, goal, Odd_Act01)
                acts[1e10] = REGIST_FUNC(ai, goal, Odd_Act01)
                Common_Battle_Activate(ai, goal, weights, acts, after)
            end
            function Odd_Act01(ai, goal, p)
                goal:AddSubGoal(GOAL_COMMON_Attack, 10, Own(ai, 3000), 1)
                if Guess(ai) == 5 then goal:AddSubGoal(5, 6) end
                if LoopOnly(ai) then goal:AddSubGoal(5, 7) end
                goal:AddSubGoal(GOAL_COMMON_StepSafety, 5, ai:GetNumber(1), -1, -1, -1)
                goal:AddSubGoal(GOAL_COMMON_Attack, 10, 99) goal:AddSubGoal(GOAL_COMMON_Attack, 10, 1000000) goal:AddSubGoal(GOAL_COMMON_Attack, 10, 999999)
                Approach_Act_Flex(ai, goal, 1000, 1, 1, 1, 1)
                Approach_Act_Flex(ai, goal, 0, 2, 9999, ai:GetRandam_Int(49, 52), 1)
                goal:AddSubGoal(GOAL_COMMON_SidewayMove, 5, 1, 0.9, nil)
            end
            """, true),
        new("values", """
            RegisterTableGoal(GOAL_Values_Battle, "Values_Battle")
            Goal.Activate = function (self, ai, goal)
                local w, acts, n, t = {}, {}, nil, {1, 2, {x = 5, [3] = {9}}, [2.5] = "s", [ai] = 1, y = nil}
                w[1] = 5 / 0
                w[2] = 0 / 0
                w[3] = -5 / 0
                w[4] = 2 ^ 0.5 - -3 * 2
                w[5] = t[3].x + t[3][3][1]
                w[6] = t[2.5]
                w[7] = t.nothing
                w[8] = (n or 5) + (true and 6) + (false or 7)
                w[9] = not n and 9
                w[10] = -t
                w[11] = 1e300 * 1e10
                w[12] = AI_DIR_TYPE_F + 1
                w[13] = UNKNOWN_Constant
                w[14] = "a" .. "b"
                w[15] = 0.1 + 0.2
                w[16] = (self.x or 16)
                w[17] = w[15] * 10
                w[2147483648] = 18
                w[-0.5] = 19
                if "a" == "a" then w[15] = 1 end
                if t == t then w[15] = 2 end
                if {} == {} then w[15] = 3 end
                if UNKNOWN_Constant == UNKNOWN_Constant then w[18] = 4 end
                if UNKNOWN_Constant == ROLE_TYPE_Attack then w[18] = 5 end
                if UNKNOWN_Constant.X == UNKNOWN_Constant.X then w[19] = 5 end
                if nil == false then w[19] = 6 end
                if true ~= 1 then w[20] = 6 end
                if t < 5 then w[20] = 7 end
                if ai:GetNumber(0) == true then w[21] = 1 elseif ai:GetNumber(0) == 5 then w[21] = 2 elseif ai:GetNumber(0) == ROLE_TYPE_Attack then w[21] = 3 end
                local a = ai:GetRandam_Int(10, 13)
                if a == 1 then a = ai:GetRandam_Int(1, 4) elseif a then a = ai:GetRandam_Float(2, 5) end
                if a then w[22] = a end
                if ai:GetPartsDmg(TARGET_SELF) then w[22] = 1 end
                if w[1] > w[4] and w[2] ~= w[2] then w[22] = 2 end
                acts[1] = REGIST_FUNC(ai, goal, X)
                Common_Battle_Activate(ai, goal, w, acts, 5)
            end
            """, true),
        new("directions", $$"""
            RegisterTableGoal(GOAL_Directions_Battle, "x")
            Goal.Activate = function (self, ai, goal)
                local w, f = {}, {}
            {{string.Join('\n', new[] { "F", "B", "L", "R", "FL", "FR", "BL", "BR", "CENTER", "ToR" }.Select((way, i) => $"""
                if ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_{way}, 90) then w[{i}] = 1 end
                if ai:IsInsideTargetCustom(TARGET_SELF, TARGET_ENE_0, AI_DIR_TYPE_{way}, 200, 90, 5) then w[{i}] = 2 end
                if ai:IsInsideTargetEx(TARGET_ENE_0, TARGET_SELF, AI_DIR_TYPE_{way}, 91, 8) then w[{i}] = 3 end
            """))}}
                if ai:IsInsideTargetCustom(TARGET_SELF, TARGET_ENE_0, AI_DIR_TYPE_CENTER, 360, 90, 12) then w[11] = 2 end
                if ai:IsInsideTargetEx(TARGET_SELF, TARGET_ENE_0, AI_DIR_TYPE_CENTER, 360, 3) then w[11] = 2 end
                if ai:GetTeamOrder(ORDER_TYPE_Call) == 1 or ai:GetTeamOrder(ORDER_TYPE_Role) == 1 then w[11] = 3 end
                f[1] = REGIST_FUNC(ai, goal, Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            """),
        new("uses", """
            local chunk_roll = ai:GetRandam_Int(1, 5)
            function Same(ai, w) return ai:GetDist(TARGET_ENE_0) < w end
            RegisterTableGoal(GOAL_Uses, "x")
            RegisterTableGoal(GOAL_Uses_Battle, "x")
            Goal.Initialize = function (self, ai, goal)
                ai:AddObserveSpecialEffectAttribute(TARGET_SELF, 9)
                ai:AddObserveSpecialEffectAttribute(TARGET_SELF, 9)
            end
            Goal.Activate = function (self, ai, goal)
                local w, f = {}, {}
                ai:DeleteObserveSpecialEffectAttribute(TARGET_SELF, 9)
                ai:SetStringIndexedNumber("Side", TARGET_ENE_0)
                ai:SetStringIndexedNumber("Far", UNKNOWN_Constant)
                if ai:GetStringIndexedNumber("Side") == 1 then w[1] = 2 end
                if ai:GetStringIndexedNumber("Far") == UNKNOWN_Constant then w[1] = 3 end
                if ai:GetStringIndexedNumber("Late") == 2.5 then w[1] = 4 end
                ai:SetStringIndexedNumber("Late", 2.5)
                local roll = ai:GetRandam_Int(1, 100)
                local roll2 = ai:GetRandam_Int(1, 99)
                if roll then w[1] = 5 end
                local wait = SetCoolTime(ai, goal, 3000, 5, ai:GetHpRate(TARGET_SELF), 1)
                w[3] = wait
                w[4] = SetCoolTime(ai, goal, 3001, 8, roll2, 0)
                w[4] = SetCoolTime(ai, goal, 3001, 9)
                w[5] = ({[2.5] = 7})[ai:GetNumber(4)]
                w[6] = ai:GetNumber(5) or ai:GetNumber(6) and 4
                w[7] = -ai:GetNumber(7)
                if ai:GetNumber(8) == roll2 + 1 then w[8] = 1 end
                if ai:GetNumber(9) == (ai:GetNumber(10) and 5) then w[8] = 2 end
                for i = 1, 2 do
                    if ai:GetNumber(11) > 5 then w[8] = 4 end
                end
                if not ai:GetPartsDmg(1) then w[9] = ai:GetTimer(1) * 2 end
                EZOP_CActLot(w, 10, ai:GetNumber(12), 3, ai:GetNumber(13))
                EZOP_CActLot(w, 11, 7, 7, ai:GetNumber(14) == true)
                if not "a" then w[12] = 1 end
                if Same(ai, 5) then w[12] = 2 end
                if chunk_roll == nil then w[13] = 1 end
                f[1] = REGIST_FUNC(ai, goal, Uses_Act)
                Common_Battle_Activate(ai, goal)
                Common_Battle_Activate(ai, goal, f, w, 5, 6, 7)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            function Uses_Act(ai, goal)
                local twice, changed, once = 3000, 3001, 3002
                local twice = 3003
                local changed = 3004
                local twice = 3005
                changed = 3006
                goal:AddSubGoal(GOAL_COMMON_Attack, 1, twice)
                goal:AddSubGoal(GOAL_COMMON_Attack, 1, changed)
                goal:AddSubGoal(GOAL_COMMON_Attack, 1, once)
                goal:AddSubGoal(GOAL_COMMON_Attack, 1, NPC_ATK_R1)
                goal:AddSubGoal(GOAL_COMMON_Attack, 1, w)
                goal:AddSubGoal(GOAL_COMMON_Attack)
                goal:AddSubGoal(GOAL_COMMON_Turn_Slow)
                goal:AddSubGoal(GOAL_COMMON_Wait, ai:GetRandam_Float(0, 5))
                if ai:GetDistXZ(TARGET_ENE_0) > 3 then goal:AddSubGoal(GOAL_COMMON_Wait, 2, 1) end
                if ai:GetStringIndexedNumber("Late") == 2.5 then goal:AddSubGoal(GOAL_COMMON_Wait, 3, 1) end
            end
            Goal.Interrupt = function (self, ai, goal)
                if ai:GetSpecialEffectActivateInterruptId(6) or ai:HasSpecialEffectId(TARGET_SELF, 21) then
                    Goal.Parry(self, ai, goal)
                end
                if ai:GetSpecialEffectActivateInterruptId(6) then return true end
                return ai:IsInterupt(INTERUPT_Damaged) and ai:IsInterupt(INTERUPT_Damaged)
            end
            Goal.Parry = function (self, ai, goal)
                goal:AddSubGoal(GOAL_COMMON_StepSafety, 5, 1, 1, 2, 2)
            end
            """),
        new("spelled out", """
            function Odd_Battle_Activate(ai, goal)
                Odd_Battle_Activate(ai, goal)
                Goal.Pick(ai, goal)
                local w, f = {}, {}
                w[1] = 5
                f[1] = REGIST_FUNC(ai, goal, Odd_Act)
                Common_Battle_Activate_PCbot(ai, goal, w, f, 5, 6)
            end
            function Odd_Battle_Interrupt(ai, goal)
                return ai:IsInterupt(INTERUPT_Damaged)
            end
            """),
        new("a table in a method", """
            RegisterTableGoal(GOAL_Pick_Battle, "x")
            Goal.Activate = function (self, ai, goal)
                self.Pick(self, ai, goal)
                Goal.Pick2(self, ai, goal)
                self:Pick3(ai, goal)
            end
            Goal.Pick = function (self, ai, goal)
                w[1] = 5
                f[1] = REGIST_FUNC(ai, goal, self.Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            Goal.Pick2 = function (self, ai, goal)
                if w then w[2] = Phase end
                f[2] = REGIST_FUNC(ai, goal, Goal.Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            Goal.Pick3 = Goal.Pick
            Goal.Act = function (self, ai, goal) end
            """),
        new("odds below", """
            RegisterTableGoal(GOAL_Below_battle, "x")
            Goal.Activate = function (self, ai, goal)
                local roll, w1, w2 = ai:GetRandam_Int(1, 100), 5, 6
                w1 = 25
                w2 = -5
                if roll < w1 then
                    w1 = 30
                end
                if roll < w1 then
                    w1 = 30
                elseif other < w1 + w2 then
                    w2 = 30
                end
                if roll < w1 then
                    goal:AddSubGoal(GOAL_COMMON_Wait, 1)
                elseif roll <= w1 + 20 then
                    goal:AddSubGoal(GOAL_COMMON_Wait, 2)
                elseif roll < (w1) + 20 + w2 then
                    goal:AddSubGoal(GOAL_COMMON_Wait, 3)
                elseif roll < w1 + 20 + w2 + w1 then
                    goal:AddSubGoal(GOAL_COMMON_Wait, 4)
                elseif roll < w1 + 20 + w2 + w1 + ai:GetNumber(1) then
                    goal:AddSubGoal(GOAL_COMMON_Wait, 5)
                end
            end
            """),
        new("another one's work", """
            RegisterTableGoal(GOAL_Direct_Battle, "x")
            Goal.Activate = function (self, ai, goal) Direct_Work(ai, goal) end
            function Direct_Work(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end
            """),
        new("helpers in helpers", """
            RegisterTableGoal(GOAL_Down_Battle, "x")
            function Down1(ai) return ai:IsTargetGuard(TARGET_ENE_0) end
            function Down2(ai) return Down1(ai) end
            function Down3(ai) return Down2(ai) end
            function Down4(ai) return Down3(ai) end
            function Down5(ai) return Down4(ai) end
            function Down6(ai) return Down5(ai) end
            function Up1(ai) return ai:IsTargetGuard(TARGET_ENE_0) end
            function Up2(ai) return Up1(ai) end
            function Up3(ai) return Up2(ai) end
            function Up4(ai) return Up3(ai) end
            function Up5(ai) return Up4(ai) end
            Goal.Activate = function (self, ai, goal)
                local w, f = {}, {}
                if Down3(ai) then w[1] = 1 end
                if Down4(ai) then w[2] = 1 end
                if Down5(ai) then w[3] = 1 end
                if Down6(ai) then w[4] = 1 end
                if Up5(ai) then w[5] = 1 end
                if Up4(ai) then w[6] = 1 end
                f[1] = REGIST_FUNC(ai, goal, Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            """),
        new("nothing to do", """
            RegisterTableGoal(GOAL_Idle_Battle, "x")
            Goal.Activate = function (self, ai, goal)
                local w, f = {}, {}
                w[1] = 0
                w[2] = SetCoolTime(ai, goal, 3000, 1, 50, 0)
                f[2] = REGIST_FUNC(ai, goal, Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            function Act(ai, goal)
                if ai:GetDist(TARGET_ENE_0) > 3 then goal:AddSubGoal(GOAL_COMMON_Attack, 1, 3000) end
            end
            """, true),
        new("short", """
            RegisterTableGoal(GOAL_Short_Battle, "x")
            Goal.Activate = function (self, ai, goal)
                if Nested(ai) then w[1] = 5 else w[1] = 6 end
                if Phase > 5 then w[2] = 5 end
                f[1] = REGIST_FUNC(ai, goal, Short_Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            function Short_Act(ai, goal)
                if Nested(ai) then goal:AddSubGoal(GOAL_COMMON_Wait, 1) end
                goal:AddSubGoal(GOAL_COMMON_Wait, 2)
            end
            """, true),
        new("short operations", """
            RegisterTableGoal(GOAL_Short_Battle, "x")
            Goal.Activate = function (self, ai, goal)
                w[1] = 5
                f[1] = REGIST_FUNC(ai, goal, Short_Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            function Short_Act(ai, goal) arr:Add(EZOP_SetAct_Timed(ai, 5)) end
            """),
        new("not a goal", "function X_Update(ai) end"),
        new("a goal without acts", """
            RegisterTableGoal(GOAL_Some_Battle, "x")
            Goal.Activate = function (self, ai, goal)
                Common_Battle_Activate(ai, goal, w, acts, 5)
            end
            """),
        new("a helper goal", """
            RegisterTableGoal(GOAL_Some_Act, "x")
            Goal.Activate = function (self, ai, goal) goal:AddSubGoal(5, 5) end
            """),
        new("invalid", "Goal.Activate = function ("),
        new("tactics without a table", "TacCtrlFuncArr[1] = function (ai, goal) return 5 end"),
        new("tactics without acts", "TacCtrlFuncArr[1] = function (ai, goal) return EZOP_MakeActLotTable(x) end"),
    ];

    /// <summary>
    /// What a second reader found that no test noticed. They come after the random ones, which are made from the list
    /// above, so those stay as they are.
    /// </summary>
    public static readonly List<Sample> Later =
    [
        new("defined twice", """
            RegisterTableGoal(GOAL_Twice_Battle, "x")
            Goal.Act1 = function (self, ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end
            Goal.Act1 = function (self, ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 2) end
            Goal.Act2 = function (self, ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 3) end
            function Goal.Act2(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 4) end
            function Act3(ai, goal) goal:AddSubGoal(GOAL_COMMON_TurnAround, 5) end
            function Act3(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 6) end
            Goal.Activate = function (self, ai, goal)
                local w, f = {}, {}
                w[1] = 5
                f[1] = REGIST_FUNC(ai, goal, self.Act1)
                f[2] = REGIST_FUNC(ai, goal, self.Act2)
                f[3] = REGIST_FUNC(ai, goal, Act3)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            """),
        new("two interrupts", """
            function Old_Battle_Activate(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end
            function Old_Battle_Interrupt(ai, goal) return false end
            function Old_Battle_Interupt(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 2) return true end
            """),
        new("a local and a function", """
            local Tactics = function (ai, goal)
                local tbl = {}
                tbl[1] = 5
                return EZOP_MakeActLotTable(tbl)
            end
            function Tactics(ai, goal)
                local tbl = {}
                tbl[2] = 5
                return EZOP_MakeActLotTable(tbl)
            end
            TacCtrlFuncArr[1] = Tactics
            OpSetArr[1] = {[1] = function (ai, goal) arr:Add(Other_Wait(ai)) arr:Add(Other_Turn(ai)) end}
            function Other_Wait(ai) return {OTHER.WAIT, 5} end
            function Other_Turn(ai) return {EZOP_OPERATION.OTHER.WAIT, 5} end
            """),
        new("what stays", """
            RegisterTableGoal(GOAL_Stays_Battle, "x")
            local kept = 5
            local kept
            function Guesses(tbl, act, weight)
                if weight > 5 then
                    if Unknown_Thing.x > 1 then tbl[act] = 1 end
                end
                tbl[act] = 7
            end
            function Two(ai) return ai:GetDist(TARGET_ENE_0), 99 end
            Goal.Activate = function (self, ai, goal)
                local w, f = {}, {}
                local none = nil
                ai:SetStringIndexedNumber("always", 5)
                ai:SetStringIndexedNumber("always", ai:GetNumber(1))
                ai:SetStringIndexedNumber("left", 3)
                if ai:GetDist(TARGET_ENE_0) > 3 then ai:SetStringIndexedNumber("branch", 5) end
                if ai:GetStringIndexedNumber("always") == 5 then w[1] = 1 end
                if ai:GetStringIndexedNumber("branch") == 5 then w[2] = 2 end
                if (none and 1) == nil then w[3] = 3 end
                if kept == 5 then w[4] = 4 end
                Guesses(w, 5, 9)
                Guesses(w, ai:GetNumber(3), 1)
                w[6] = Two(ai)
                f[1] = REGIST_FUNC(ai, goal, Act)
                Common_Battle_Activate(ai, goal, w, f, 5)
            end
            function Act(ai, goal)
                goal:AddSubGoal(GOAL_COMMON_Wait, ai:GetStringIndexedNumber("left"))
                ai:SetStringIndexedNumber("left", ai:GetNumber(2))
                goal:AddSubGoal(GOAL_COMMON_Wait, ai:GetStringIndexedNumber("left"))
            end
            """),
    ];

    // --- random scripts ---

    /// <summary>A random goal, or a changed sample</summary>
    public static string Random(Random random) => random.Next(3) == 0
        ? Mutate(random, random.Next(2) == 0 ? new Writer(random).Goal() : All[random.Next(All.Count)].Source)
        : new Writer(random).Goal();

    /// <summary>
    /// A few tokens of a script changed for others of their kind from the script (mostly: such a script is valid), or left
    /// out or doubled
    /// </summary>
    public static string Mutate(Random random, string src)
    {
        var tokens = LuaLexer.Tokenize(src, null);
        var changes = new SortedDictionary<int, string>();
        var count = 1 + random.Next(6);
        for (var i = 0; i < count; i++)
        {
            var at = random.Next(tokens.Count);
            var token = tokens[at];
            if (token.Length == 0)
                continue;
            var kind = random.Next(60);
            if (kind == 0)
                changes[at] = "";
            else if (kind == 1)
                changes[at] = token.Text + " " + token.Text;
            else
            {
                var others = tokens.Where(t => t.Kind == token.Kind && t.Length > 0 && (token.Kind != LuaTokenKind.Symbol && token.Kind != LuaTokenKind.Keyword || IsLike(t.Text, token.Text))).ToList();
                changes[at] = others[random.Next(others.Count)].Text;
            }
        }
        var text = new StringBuilder(src);
        foreach (var (at, changed) in changes.Reverse())
            text.Remove(tokens[at].Start, tokens[at].Length).Insert(tokens[at].Start, changed);
        return text.ToString();
    }

    private static bool IsLike(string a, string b)
    {
        static int Class(string s) => s switch
        {
            "+" or "-" or "*" or "/" or "^" or "==" or "~=" or "<" or "<=" or ">" or ">=" or "and" or "or" or ".." => 1,
            "true" or "false" or "nil" => 2,
            "." or ":" => 3,
            _ => 4,
        };
        return Class(a) == Class(b) && (Class(a) < 4 || a == b);
    }

    private sealed class Writer(Random random)
    {
        private readonly StringBuilder Out = new();
        private readonly List<string> Locals = [];
        private int Indent;
        private int Functions;
        private string Weights = "weights";
        private string Acts = "acts";
        private int Budget = 80;

        /// <summary>A script shorter than aicommon</summary>
        private readonly bool IsShort = random.Next(6) == 0;

        private string One(params string[] of) => of[random.Next(of.Length)];
        private bool Chance(int percent) => random.Next(100) < percent;
        private void Line(string text) => Out.Append(' ', Indent * 4).Append(text).Append(Chance(5) ? " " : "").Append('\n');

        private string Number() => One("0", "1", "2", "3", "5", "10", "30", "50", "70", "100", "0.5", "2.5", "4.4", "-1", "90", "180", "270", "45", "1e3", "3000", "0.3");
        private string Weight() => One("0", "5", "10", "20", "35", "50", "100", "12.5", "-3");
        private string Id() => One("5030", "7", "14", "77", "12", "100210", "3", "-4", "SP_EFFECT_Guard", "SP_EFFECT_Unknown");
        private string Direction() => One("AI_DIR_TYPE_F", "AI_DIR_TYPE_B", "AI_DIR_TYPE_L", "AI_DIR_TYPE_R", "AI_DIR_TYPE_FL", "AI_DIR_TYPE_FR", "AI_DIR_TYPE_BL", "AI_DIR_TYPE_BR", "AI_DIR_TYPE_CENTER", "AI_DIR_TYPE_ToF");
        private string Target() => One("TARGET_ENE_0", "TARGET_ENE_0", "TARGET_ENE_0", "TARGET_SELF", "TARGET_FRI_0");
        private string Local() => Locals.Count == 0 || Chance(8) ? One("Phase", "dist", "Global_Int", "acts", "weights") : Locals[random.Next(Locals.Count)];

        /// <summary>A call that asks the game something, or a helper</summary>
        private string Call(int depth) => random.Next(26) switch
        {
            0 or 1 or 2 => $"ai:GetDist({Target()})",
            3 => $"ai:{One("GetDistXZ", "GetOriginDist", "GetDistY", "GetToTargetAngle", "GetRelativeAngleFromTarget")}({Target()})",
            4 => $"ai:IsInsideTarget({Target()}, {Direction()}, {Expression(depth + 2)})",
            5 => $"ai:IsInsideTargetCustom({Target()}, {Target()}, {Direction()}, {Number()}, {Number()}, {Number()})",
            6 => $"ai:IsInsideTargetEx({Target()}, {Target()}, {Direction()}, {Number()}, {Expression(depth + 2)})",
            7 => $"ai:GetHpRate({Target()})",
            8 or 9 => $"ai:{One("GetRandam_Int", "GetRandam_Float")}({Number()}, {Number()})",
            10 => $"ai:HasSpecialEffectId({Target()}, {Id()})",
            11 => $"ai:GetMapHitRadius({Target()})",
            12 => $"ai:IsTargetGuard({Target()})",
            13 => "ai:GetTeamOrder(ORDER_TYPE_Role)",
            14 => $"ai:GetExcelParam(AI_EXCEL_THINK_PARAM_TYPE__{One("maxBackhomeDist", "a", "eye_dist", "TeamAttack")})",
            15 => $"ai:GetNumber({random.Next(4)})",
            16 => $"ai:GetStringIndexedNumber({One("\"Dist_Step_Small\"", "\"Odd\"", "KEY_Name")})",
            17 => $"SpaceCheck(ai, goal, {Expression(depth + 1)}, {Expression(depth + 1)})",
            18 => $"SidesWithRoom(ai, goal, {Expression(depth + 1)})",
            19 => One("NearOrBehind", "IsNear") + $"(ai, {Expression(depth + 1)})",
            20 => One("Recursive(ai, 1)", "Looping(ai)", "LoopOnly(ai)", "Guess(ai)", "Nothing(ai)", "Deep2(ai)", "Deep4(ai)", "Deep6(ai)", "Own1(ai, 3)", "Own2(ai)", "Nested(ai)", "Nested(ai)"),
            21 => $"ai:{One("IsExistMeshOnLine", "GetExistMeshOnLineDist", "GetExistMeshOnLineDistEx", "GetExistMeshOnLineDistSpecifyAngle")}(TARGET_SELF, {Direction()}, {Expression(depth + 1)})",
            22 => $"SetCoolTime(ai, goal, {One("3000", "3001", "3005", "anim")}, {Number()}, {Expression(depth + 1)}, 1)",
            23 => $"ai:IsInterupt({One("INTERUPT_Damaged", "INTERUPT_FindAttack", "INTERUPT_ActivateSpecialEffect")})",
            24 => $"ai:GetSpecialEffectActivateInterruptId({Id()})",
            _ => $"{One("ai:IsStartAttack", "ReturnSomething", "ai:GetTimer", "self:Check", "Goal.Check")}({(Chance(50) ? Number() : "")})",
        };

        private string Expression(int depth = 0)
        {
            if (depth > 3)
                return Chance(50) ? Number() : Local();
            return random.Next(22) switch
            {
                0 or 1 or 2 or 3 => Number(),
                4 or 5 or 6 or 7 => Local(),
                8 or 9 or 10 => Call(depth + 1),
                11 => One("ROLE_TYPE_Attack", "ROLE_TYPE_Torimaki", "ROLE_TYPE_Kankyaku", "UNKNOWN_Thing", "TARGET_ENE_0", "Weight_Small"),
                12 => One("true", "false", "nil", "true"),
                13 => $"{Expression(depth + 1)} {One("+", "-", "*", "/", "+", "-", "^")} {Expression(depth + 1)}",
                14 => $"({Condition(depth + 1)})",
                15 => $"- {Expression(depth + 1)}",
                16 => $"{Weights}[{random.Next(1, 7)}]",
                17 => One("tab.x", "tab[1]", "tab[2].y", "chunkTable._A", "chunkTable[2]", "CONST_Table.X", "tab[ROLE_TYPE_Attack]", "chunkTable._B[1]"),
                18 => $"({Expression(depth + 1)})",
                19 => One("\"text\"", "chunkLocal", "chunkSum", "chunkNil", "{1, x = 2}"),
                _ => Call(depth + 1),
            };
        }

        private string Condition(int depth = 0)
        {
            if (depth > 3)
                return Expression(depth);
            return random.Next(12) switch
            {
                0 or 1 or 2 or 3 => $"{Expression(depth + 1)} {One("<", "<=", ">", ">=")} {Expression(depth + 1)}",
                4 or 5 or 6 => $"{Expression(depth + 1)} {One("==", "~=", "==")} {One(Number(), "true", "false", "nil", "ROLE_TYPE_Torimaki", "ROLE_TYPE_Attack", "UNKNOWN_Thing", Expression(depth + 1))}",
                7 => $"{Condition(depth + 1)} and {Condition(depth + 1)}",
                8 => $"{Condition(depth + 1)} or {Condition(depth + 1)}",
                9 => $"not {Expression(depth + 2)}",
                _ => Expression(depth),
            };
        }

        private void Block(Action statement, int depth, int most = 3)
        {
            Indent++;
            for (var i = random.Next(most + 1); i >= 0; i--)
                statement();
            Indent--;
        }

        private void If(Action statement, int depth)
        {
            Line($"if {Condition()} then");
            Block(statement, depth);
            for (var i = random.Next(3); i > 0; i--)
            {
                Line($"elseif {Condition()} then");
                Block(statement, depth);
            }
            if (Chance(50))
            {
                Line("else");
                Block(statement, depth);
            }
            Line("end");
        }

        /// <summary>A statement anywhere: a local, a variable set, a condition, a loop</summary>
        private bool Common(Action statement, int depth)
        {
            if (Budget-- <= 0)
                return false;
            switch (random.Next(10))
            {
                case 0 or 1 or 2:
                    // (declared more than once now and then)
                    var name = Chance(20) ? Local() : $"v{Locals.Count}";
                    Line(Chance(5) ? $"local {name}, tab = {Expression()}, {{{Expression(2)}, {{y = {Expression(2)}}}, x = {Expression(2)}}}"
                        : Chance(5) ? $"local {name}" : $"local {name} = {(Chance(60) ? Call(1) : Expression())}");
                    Locals.Add(name);
                    return true;
                case 3:
                    Line($"{(Chance(10) ? "chunkLocal" : Local())} = {(Chance(40) ? Call(1) : Expression())}");
                    return true;
                case 4 or 5 or 6 when depth < 3:
                    If(statement, depth);
                    return true;
                case 7 when Chance(20):
                    Line(One("while true do", "for i = 1, 5 do", "for k, v in pairs(t) do", "do"));
                    Block(statement, depth, 1);
                    Line("end");
                    return true;
                case 8 when Chance(30):
                    Line($"ai:SetStringIndexedNumber({One("\"Dist_Step_Small\"", "\"Odd\"", "KEY_Name")}, {Expression()})");
                    return true;
                case 9 when Chance(10) && depth > 0:
                    Line(Chance(50) ? "do return end" : $"do return {Expression()} end");
                    return true;
            }
            return false;
        }

        private void Activate(int depth)
        {
            void Inner() => Activate(depth + 1);
            if (Common(Inner, depth))
                return;
            var act = random.Next(1, 7);
            switch (random.Next(8))
            {
                case 0:
                    Line($"{Weights}[{act}] = SetCoolTime(ai, goal, {One("3000", "3001", "3002", "anim")}, {Number()}, {Weights}[{act}], 1)");
                    break;
                case 1:
                    Line($"{Weights}[{act}] = {Expression()}");
                    break;
                case 2 when Weights == "tbl" || Chance(20):
                    Line($"EZOP_CActLot({Weights}, {act}, {Weight()}, {Weight()}{string.Concat(Enumerable.Range(0, random.Next(4)).Select(_ => ", " + Condition(1)))})");
                    break;
                case 3 when Weights == "tbl" || Chance(20):
                    Line($"EZOP_SetCoolTime(ai, {Weights}, {act}, {Number()}, {Weight()})");
                    break;
                default:
                    Line($"{Weights}[{act}] = {Weight()}");
                    break;
            }
        }

        private string Goals() => "GOAL_COMMON_" + One("Attack", "ComboFinal", "AttackTunableSpin", "Wait", "Turn", "Turn_X", "SpecialTurn", "ApproachTarget", "ApproachTarget", "ApproachSettingDirection",
            "LeaveTarget", "SidewayMove", "FlexibleSideway", "StepSafety", "SpinStep", "Other", "TurnAround");

        private void Act(int depth)
        {
            void Inner() => Act(depth + 1);
            if (Common(Inner, depth))
                return;
            switch (random.Next(9))
            {
                case 0:
                    Line($"Approach_Act_Flex(ai, goal, {Expression()}, {Expression()}, {Expression()}, {Number()}, 0{One("", ", 3", ", 2, 6")})");
                    break;
                case 1:
                    Line($"{One("Act_1", "Act_2", "Act_3", "Goal.Method", "self.Method", "Missing")}(ai, goal)");
                    break;
                case 2:
                    Line($"goal:AddSubGoal({Goals()}, {Expression()}, {One("-1", "1", "0")}, {Number()}, {Expression()}, {Expression()})");
                    break;
                case 3 when Chance(40) || Weights == "tbl":
                    Line($"arr:Add({One("EZOP_SetAct_Approach", "EZOP_SetAct_Leave", "EZOP_SetAct_Attack", "EZOP_SetAct_Move", "EZOP_SetAct_Move", "EZOP_SetAct_Bad", "EZOP_SetAct_Timed")}(ai, {Expression()}, {Expression()}, {Expression()}))");
                    break;
                case 4:
                    Line($"goal:AddSubGoal({One(Goals(), "5", "GOAL_Own_Act", "\"x\"")}, {Number()}, {Expression()}, TARGET_ENE_0)");
                    break;
                default:
                    Line($"goal:AddSubGoal({Goals()}, {Number()}, {One("3000", "3001", "3010", "TARGET_ENE_0", "TARGET_ENE_0", "3020.5")}, {One("TARGET_ENE_0", "2", "5", "0.5")}, {Number()}, {One("true", "false", Expression())})");
                    break;
            }
        }

        private void Interrupt(int depth)
        {
            void Inner() => Interrupt(depth + 1);
            switch (random.Next(9))
            {
                case 0 or 1 or 2 when depth < 3:
                    Line($"if ai:IsInterupt(INTERUPT_{One("Damaged", "FindAttack", "ActivateSpecialEffect", "ParryTiming")}) {One("", $"and {Condition(1)} ", $"or {Condition(1)} ")}then");
                    Block(Inner, depth);
                    Line("end");
                    break;
                case 3:
                    Line("goal:ClearSubGoal()");
                    break;
                case 4:
                    Line("ai:Replaning()");
                    break;
                case 5:
                    Line($"do return {One("true", "true", "false", Condition())} end");
                    break;
                case 6 when depth < 3:
                    Line($"if ai:GetSpecialEffectActivateInterruptId({Id()}) then");
                    Block(Inner, depth);
                    Line("end");
                    break;
                default:
                    Act(depth);
                    break;
            }
        }

        private void Function(string header, Action body, int most)
        {
            Locals.Clear();
            Budget = 30;
            Line(header);
            Block(body, 0, most);
            Line("end");
            Functions++;
        }

        private void Battle(string header, string picker, bool isMethod)
        {
            Locals.Clear();
            Budget = IsShort ? 3 : 60;
            Line(header);
            Indent++;
            Line($"local {Weights} = {{}}");
            Line($"local {Acts} = {{}}");
            if (Chance(50))
                Line("local dist = ai:GetDist(TARGET_ENE_0)");
            Locals.Add("dist");
            if (Chance(30))
                Line($"ai:SetStringIndexedNumber(\"Dist_Step_Small\", {One("2", "3.5", "WEIGHT_X", "ai:GetNumber(1)")})");
            Indent--;
            Block(() => Activate(0), 0, IsShort ? 2 : 8);
            Indent++;
            for (var i = random.Next(1, 5); i > 0; i--)
                Line($"{Acts}[{random.Next(1, 7)}] = REGIST_FUNC(ai, goal, {(isMethod ? One("self.Method", "Act_1", "Goal.Other") : One("Act_1", "Act_2", "Act_3", "Missing"))})");
            Line("local after = REGIST_FUNC(ai, goal, Act_After)");
            Line($"{picker}(ai, goal, {Weights}, {Acts}, after{One("", ", {}")})");
            Indent--;
            Line("end");
        }

        public string Goal()
        {
            Line("local chunkLocal = " + Expression(2));
            Line($"local chunkSum, chunkNil = {Number()} - chunkLocal");
            Line($"local chunkTable = {{_A = {Expression(2)}, {Number()}, {{}}, _B = {{{Number()}}}}}");
            if (Chance(40))
                Function("function Own1(ai, x)", () => Line(One("do return ai:GetDist(TARGET_ENE_0) + x end", "if x then return x end", "local y = x", "if ai:IsInsideTarget(TARGET_ENE_0, x, 90) then return 5 end", "do return Deep3(ai) end")), 2);
            if (Chance(40))
                Function("function Own2(ai)", () => Line(One("do return 3 end", "if SpaceCheck(ai, goal, 90, 1) then return 2 end", "local y = SetCoolTime(ai, goal, 3000, 5, 1, 1)", "do return Own1(ai, dist) end", "do return Act_1(ai) end")), 1);
            foreach (var name in new[] { "Act_1", "Act_2", "Act_3", "Act_After" })
            {
                if (Chance(IsShort ? 10 : 85))
                    Function($"function {name}(ai, goal, params)", () => Act(0), 4);
            }
            var style = random.Next(10);
            switch (style)
            {
                case 0 or 1 or 2 or 3 or 4:
                    Line($"RegisterTableGoal(GOAL_{One("Test1_Battle", "Test1", "Test1_BATTLE_X")}, \"x\")");
                    Function("Goal.Method = function (ai, goal, params)", () => Act(0), 3);
                    if (Chance(30))
                        Battle("Goal.Kengeki_Activate = function (self, ai, goal)", "Common_Kengeki_Activate", true);
                    Battle("Goal.Activate = function (self, ai, goal)", One("Common_Battle_Activate", "Common_Battle_Activate", "Common_Battle_Activate_PCbot"), true);
                    break;
                case 5:
                    Battle("function Test1_Activate(ai, goal)", "Common_Battle_Activate", false);
                    break;
                case 6:
                    Odds();
                    break;
                case 7:
                    Line("RegisterTableGoal(GOAL_Test1_Battle, \"x\")");
                    Function("Goal.Activate = function (self, ai, goal)", () => Act(0), 6);
                    break;
                default:
                    Tactics();
                    break;
            }
            if (Chance(80))
            {
                Locals.Clear();
                var body = Out.Length;
                Function(style == 5 ? "function Test1_Interupt(ai, goal)" : style >= 8 ? "function Callback(ai, goal)" : "Goal.Interrupt = function (self, ai, goal)", () => Interrupt(0), 5);
            }
            if (style >= 8)
                Line("function Setup(ai) EZOP_SetUpInterruptFunc(ai, Callback) end");
            if (Chance(40))
                Line($"function Observe(ai) ai:AddObserveSpecialEffectAttribute({Target()}, {Id()}) end");
            return Out.ToString();
        }

        private void Odds()
        {
            Line("RegisterTableGoal(GOAL_Test1_Battle, \"x\")");
            Line("Goal.Activate = function (self, ai, goal)");
            Indent++;
            Line("local roll = ai:GetRandam_Int(1, 100)");
            Line("local w1, w2 = 5, 10");
            Line($"local w3 = {Weight()}");
            foreach (var w in new[] { "roll", "w1", "w2", "w3" })
                Locals.Add(w);
            Indent--;
            Block(() =>
            {
                if (Chance(50))
                    Line($"{One("w1", "w2", "w3")} = {(Chance(70) ? Weight() : Expression())}");
                else
                    Act(1);
            }, 0, 4);
            Indent++;
            var sum = "";
            for (var i = 0; i < 2 + random.Next(4); i++)
            {
                sum += (i == 0 ? "" : " + ") + (i < 3 ? $"w{i + 1}" : Weight());
                Line($"{(i == 0 ? "if" : "elseif")} roll {(Chance(80) ? "<=" : "<")} {sum} then");
                Block(() => Act(1), 1, 2);
            }
            if (Chance(50))
            {
                Line("else");
                Block(() => Act(1), 1, 2);
            }
            Line("end");
            Indent--;
            Line("end");
        }

        private void Tactics()
        {
            Weights = "tbl";
            Locals.Clear();
            Budget = 50;
            Line("local tactics = function (ai, goal)");
            Indent++;
            Line("local tbl = {}");
            Indent--;
            Block(() => Activate(0), 0, 8);
            Indent++;
            Line("return EZOP_MakeActLotTable(tbl)");
            Indent--;
            Line("end");
            Line("TacCtrlFuncArr[5] = tactics");
            Line("OpSetArr[5] = {");
            Indent++;
            for (var i = 1; i < 5; i++)
            {
                Function($"[{i}] = function (ai, goal)", () => Act(0), 3);
                Line(",");
            }
            Indent--;
            Line("}");
        }
    }
}
