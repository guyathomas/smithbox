using System.Diagnostics; using System.Globalization; using System.Text; using System.Text.Json;
using Smithbox.ParityApp.LuaSim; using StudioCore.Editors.LuaEditor;
ScriptLuaSim.Setup("/home/user/wt/lua-sim");
int from = int.Parse(args[1]), count = int.Parse(args[2]);
using var o = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false), 1 << 16);
if (args[0] == "params") { Params.Run(o, from, count); return; }
if (args[0] == "show") { o.WriteLine(new Writer2(new Random(from)).Script()); return; }
if (args[0] == "libs") { var bad = 0; for (var i = from; i < from + count; i++) { var ra = new Random(i); foreach (var l in Writer2.Library(ra)) { var p = LuaParser.Parse(l); if (p.Problems.Count > 0) { bad++; if (bad < 5) o.WriteLine(p.Problems[0].Message + p.Problems[0].Line + l); } } } o.WriteLine(bad); return; }
if (args[0] == "why") { var why = new Dictionary<string, int>(); for (var i = from; i < from + count; i++) { var s = new Writer2(new Random(i)).Script(); var p = LuaParser.Parse(s); var g = LuaBattleGoal.Read(s, p, out var w); var k = g != null ? "goal " + g.Kind : w + " " + (p.Problems.Count > 0 ? p.Problems[0].Message : ""); why[k] = why.GetValueOrDefault(k) + 1; } foreach (var (k, v) in why.OrderByDescending(x => x.Value).Take(25)) o.WriteLine($"{v} {k}"); return; }
if (args[0] == "fights")
{
    for (var i = from; i < from + count; i++)
    {
        var random = new Random(i); object fight = null;
        try { fight = ScriptLuaSim.Fight($"second {i}", new Writer2(random).Script().Replace("\t", " "), SimScripts.Libraries, random, 150); } catch (Exception) { }
        if (fight != null) o.WriteLine(JsonSerializer.Serialize(fight, ScriptLuaSim.Json));
    }
    return;
}
for (var i = from; i < from + count; i++)
{
    var random = new Random(i);
    var src = new Writer2(random).Script(); var libs = Writer2.Library(random);
    if (random.Next(12) == 0) src = SimScripts.Mutate(random, src);
    File.WriteAllText("/home/user/lua-ref/sim/second/current.lua", src);
    var watch = Stopwatch.StartNew();
    var lines = new List<string>();
    try { new Teller(lines, (ulong)i).Tell(src, libs); } catch (Exception e) when (e is ArgumentOutOfRangeException or IndexOutOfRangeException or ArgumentException) { lines.Add("!throws " + e.GetType().Name); }
    if (watch.ElapsedMilliseconds > 3000) Console.Error.WriteLine($"{i} took {watch.ElapsedMilliseconds} ms");
    o.WriteLine(JsonSerializer.Serialize(new { Id = i, Source = src, Libs = libs, Out = string.Join('\u0001', lines) }, ScriptLuaSim.Json));
}
sealed class Teller(List<string> o, ulong state)
{
    int Roll(int n) { state = unchecked(state * 6364136223846793005UL + 1442695040888963407UL); return (int)((state >> 33) % (ulong)n); }
    static readonly double[] Pool = { 0, 1, 2, 3, 5, 14, 30, 45, 90, 100, 180, 270, 359.5, -1, -45, -180, 540, 720.25, 3000, 0.1, 1e-9, 1e300, double.NaN, double.PositiveInfinity, double.NegativeInfinity, -0.0, 7.5, 3 };
    double Any() => Pool[Roll(Pool.Length)];
    static string N(double? d) => d is not { } v ? "-" : double.IsNaN(v) ? "nan" : BitConverter.DoubleToInt64Bits(v).ToString("x");
    static string B(bool b) => b ? "1" : "0";
    static string S(LuaNode n) => n == null ? "-" : $"{n.First}.{n.Last}";
    static string Lit(LuaLiteral? l) => l is { } v ? $"{v.First}.{v.Last}.{v.Line}.{N(v.Value)}.{v.Text}" : "-";
    static string J<T>(IEnumerable<T> s, Func<T, string> f) => string.Join(",", s.Select(f));
    sealed class Scene(double d, double a, double b) : ILuaScene { public double Distance => d; public double TargetAngleFromSelf => a; public double SelfAngleFromTarget => b; }
    sealed class Npc(int k, double v) : ILuaNpc
    {
        public double? MapHitRadius => (k & 1) != 0 ? v : null;
        public bool HasSpEffect(int id) => ((id ^ k) & 3) == 0;
        public double? ThinkParam(string field) => field.Length == 0 ? null : (k & 2) != 0 ? field.Length + v : null;
        public bool TargetHasSpEffect(int id) => ((id ^ k) & 5) == 0;
        public bool? TargetGuarding => (k & 4) != 0 ? (k & 8) != 0 : null;
        public double? TeamRole => (k & 16) != 0 ? (k & 3) - 1 : null;
    }
    static string Input(LuaSituationInput i) => $"{(int)i.Kind} {N(i.Number)} {B(i.Boolean)} {(i.Kind == LuaInputKind.Choice ? i.Choice : "")} {B(i.FromNpc)}";
    static string Notes(IEnumerable<(int Line, string Message)> n) => J(n, x => $"{x.Line}:{x.Message}");
    static string Res(LuaSituationResult r) => $"{J(r.Weights, w => $"{w.Key}={N(w.Value)}")} pc {J(LuaSituation.Percentages(r), w => N(w.Value))} lit {J(r.AssignedLiterals.Order(), x => $"{x}")} last {r.LastWeightLine} {Notes(r.Notes)}";
    static string Steps(IEnumerable<LuaActStep> s) => J(s, x => $"{(int)x.Kind} {x.Goal} {x.Line} {N(x.Life)} {x.Animation} {N(x.Distance)} {B(x.Walk)}{B(x.Right)} {N(x.Angle)}");
    static string Ans(object v) => v switch { null => "-", bool b => B(b), _ => N(Convert.ToDouble(v)) };
    public void Tell(string src, string[] libs)
    {
        var (constants, functions) = ScriptLuaSim.Library(libs);
        var parse = LuaParser.Parse(src);
        var goal = LuaBattleGoal.Read(src, parse, out var why);
        if (goal == null) { o.Add("no " + why); return; }
        if (goal.Tables.Count > 1 && Roll(2) == 0) goal = LuaBattleGoal.Read(src, parse, out why, goal.Tables[Roll(goal.Tables.Count)]);
        if (goal == null) { o.Add("not " + why); return; }
        o.Add($"{goal.GoalName ?? "-"} {goal.Table} {(int)goal.Kind} {goal.WeightTable ?? "-"} {goal.FunctionTable ?? "-"} {S(goal.Activate)} {goal.ActivateLine} {S(goal.Interrupt)} {goal.InterruptLine} {goal.AfterFunction ?? "-"} {S(goal.AfterFunctionNode)} {goal.AfterFunctionLine} {J(goal.Tables, t => t)}");
        var names = goal.Functions.Keys.Order(StringComparer.Ordinal).ToList();
        o.Add($"fn {J(names, n => n + S(goal.Functions[n]))} obs {J(goal.ObservedSpEffects, x => $"{x.Target}.{x.Id}.{x.Line}")} int {J(goal.InterruptTypes, x => $"{x.Type}.{x.Line}")} {J(goal.InterruptSpEffects, x => $"{x.Id}.{x.Line}")} use {J(goal.SpEffects, x => $"{x.Id}.{x.Method}.{x.Line}")} odds {S(goal.OddsChain)} {J(goal.OddsTerms.OrderBy(t => t.Key, StringComparer.Ordinal), t => $"{t.Key}={t.Value}")}");
        foreach (var a in goal.Acts.Values)
            o.Add($"act {a.Id} {a.Function ?? "-"} {a.RegisterLine} {a.FunctionLine} {S(a.FunctionNode)} {a.OddsClause?.ToString() ?? "-"} {S(a.OddsTerm)} cd {J(a.Cooldowns, c => $"{Lit(c.Anim)} {Lit(c.Seconds)} {c.Line}")} an {J(a.AnimationCandidates(), c => $"{c.Id}:{c.Source}")} sub {J(a.SubGoals, g => $"{g.Goal} {g.Line} {J(g.Arguments, x => x.Text + "=" + Lit(x.Literal))}")}");
        foreach (var row in goal.Rows) o.Add($"row {row.Line} {J(row.Path, p => p)} {J(row.Weights, w => $"{w.Key}={Lit(w.Value)}")}");
        if (goal.Rows.Count > 0) { var w = goal.Rows[Roll(goal.Rows.Count)].Weights.Values.ToList(); o.Add("new " + LuaBattleGoal.ReplaceLiteral(src, parse.Tokens, w[Roll(w.Count)], Any()).GetHashCodeStable()); }
        var sit = new LuaSituation(goal, src, parse.Tokens, constants, functions);
        void Inputs() { o.Add($"inputs {sit.IndexedSetByScript} " + J(sit.Inputs, i => $"{Input(i)} {i.Key}|{i.Label}|{i.Detail}|{i.Line}|{J(i.Choices, c => c)}|{S(i.SceneQuery)} {S(i.NpcQuery)} {i.CooldownAct?.ToString() ?? "-"} {i.CooldownAnimation?.ToString() ?? "-"} {N(i.CooldownSeconds)} {i.IndexedKey ?? "-"} {B(i.IsLive)}")); }
        Inputs();
        ILuaNpc npc = null; sit.Npc = () => npc;
        for (var step = 0; step < 24; step++)
        {
            var input = sit.Inputs.Count > 0 ? sit.Inputs[Roll(sit.Inputs.Count)] : null;
            switch (Roll(14))
            {
                case 0 or 1: if (input != null) { input.Number = Any(); input.Boolean = Roll(2) == 0; } break;
                case 2: if (input is { Kind: LuaInputKind.Choice }) { var c = Roll(input.Choices.Count + 1); input.Choice = c == input.Choices.Count ? "" : input.Choices[c]; } break;
                case 3 or 4: sit.Scene = Roll(4) == 0 ? null : new Scene(Any(), Any(), Any()); break;
                case 5: npc = Roll(3) == 0 ? null : new Npc(Roll(32), Any()); break;
                case 6: sit.Live = !sit.Live; break;
                case 7 or 8: o.Add("eval " + Res(sit.Evaluate())); if (Roll(3) == 0) o.Add("told " + J(sit.Inputs, Input)); break;
                case 9: { var d = Any(); foreach (var a in goal.Acts.Values) o.Add($"plan {a.Id} {N(d)} {Steps(sit.PlanAct(a, d))}"); o.Add("after " + Steps(sit.PlanFunction(goal.AfterFunctionNode, d))); } break;
                case 10: if (names.Count > 0) { var n = names[Roll(names.Count)]; var d = Any(); o.Add($"run {n} {Steps(sit.PlanFunction(goal.Functions[n], d))}"); } break;
                case 11 or 12: { var t = new[] { "Damaged", "Shoot", "ActivateSpecialEffect", "" }[Roll(4)]; int? id = Roll(3) switch { 0 => null, 1 => 5, _ => 14 }; var r = sit.RunInterrupt(t, id, Any());
                    o.Add($"int {r.Type} {r.SpEffect?.ToString() ?? "-"} {B(r.Handled)}{B(r.ClearsSubGoals)}{B(r.Replans)} {Steps(r.Steps)} calls {J(r.Calls, c => $"{c.Line}:{c.Call}")} {Notes(r.Notes)}"); } break;
                case 13: if (input?.SceneQuery != null) o.Add($"scene {input.Key} {Ans(sit.SceneValue(input.SceneQuery))}"); if (input?.NpcQuery != null) o.Add($"npc {input.Key} {Ans(sit.NpcValue(input.NpcQuery))}"); break;
            }
        }
        Inputs(); o.Add("end " + Res(sit.Evaluate()));
    }
}
static class Ext { public static string GetHashCodeStable(this string s) { ulong h = 14695981039346656037; foreach (var c in s) h = unchecked((h ^ c) * 1099511628211); return $"{s.Length} {h:x}"; } }
