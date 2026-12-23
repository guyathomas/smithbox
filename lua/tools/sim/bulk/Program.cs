using System.Diagnostics;
using System.Text.Json;
using Smithbox.ParityApp.LuaSim;

ScriptLuaSim.Setup("/home/user/wt/lua-sim");
var what = args[0];
var from = args.Length > 1 && int.TryParse(args[1], out var f) ? f : 0;
var count = args.Length > 2 ? int.Parse(args[2]) : 0;
using var o = new StreamWriter(Console.OpenStandardOutput(), new System.Text.UTF8Encoding(false), 1 << 16);
void Case(string name, string src, string[] libs, uint seed)
{
    // A script that takes too long, or overflows the stack, is named in the log before it does
    var watch = Stopwatch.StartNew();
    File.WriteAllText("/home/user/lua-ref/sim/current.lua", src);
    var expected = ScriptLuaSim.Describe(src, libs, seed);
    o.WriteLine(JsonSerializer.Serialize(new { Name = name, Source = src, Libraries = libs, Seed = seed, Expected = expected }, ScriptLuaSim.Json));
    if (watch.ElapsedMilliseconds > 5000) Console.Error.WriteLine($"{name} took {watch.ElapsedMilliseconds} ms");
}
if (what == "samples")
{
    uint seed = 1;
    foreach (var s in SimScripts.All) Case(s.Name, s.Source, SimScripts.Libraries, seed++);
}
else if (what == "random")
{
    for (var i = from; i < from + count; i++)
    {
        var random = new Random(i);
        var src = SimScripts.Random(random);
        // The library is changed too, now and then
        var libs = random.Next(4) > 0 ? SimScripts.Libraries : SimScripts.Libraries.Select(l => SimScripts.Mutate(random, l)).ToArray();
        Case($"random {i}", src, libs, (uint)i + 7);
    }
}
else if (what == "fights")
{
    for (var i = from; i < from + count; i++)
    {
        var random = new Random(i);
        var samples = SimScripts.All.Where(s => s.Fights).ToList();
        var src = random.Next(3) == 0 ? samples[random.Next(samples.Count)].Source : SimScripts.Random(random);
        object fight = null;
        try { fight = ScriptLuaSim.Fight($"fight {i}", src, SimScripts.Libraries, random, 200); }
        catch (Exception e) { Console.Error.WriteLine($"fight {i}: {(e.InnerException ?? e).GetType().Name} {(args.Length > 3 ? e : "")}"); }
        if (fight != null) o.WriteLine(JsonSerializer.Serialize(fight, ScriptLuaSim.Json));
    }
}
else if (what == "problems")
{
    for (var i = from; i < from + count; i++)
    {
        var random = new Random(i);
        var src = SimScripts.Random(random);
        var parse = StudioCore.Editors.LuaEditor.LuaParser.Parse(src);
        if (parse.Problems.Count > 0) { var p = parse.Problems[0]; o.WriteLine($"{p.Message} :: {src.Split('\n')[Math.Min(p.Line - 1, src.Split('\n').Length - 1)].Trim()}"); }
    }
}
else if (what == "numbers")
{
    var random = new Random(from);
    for (var i = 0; i < count; i++)
    {
        var n = random.Next(4) switch
        {
            0 => BitConverter.Int64BitsToDouble(random.NextInt64(long.MinValue, long.MaxValue)),
            1 => random.Next(-2000000, 2000000) / 10000.0,
            2 => (random.NextDouble() - 0.5) * Math.Pow(10, random.Next(-6, 22)),
            _ => Math.Round(random.NextDouble() * Math.Pow(10, random.Next(1, 15)), 4),
        };
        o.WriteLine($"{BitConverter.DoubleToInt64Bits(n):X16} {StudioCore.Editors.LuaEditor.LuaBattleGoal.Format(n)} {StudioCore.Editors.LuaEditor.LuaSituation.Format(n)}");
    }
}
else if (what == "names")
{
    for (var c = 0; c <= 0xFFFF; c++)
        if (!char.IsSurrogate((char)c))
            o.WriteLine($"{c:X4} {string.Join(' ', new[] { "", "A", "A_", "AB" }.SelectMany(b => new[] { "", "A", "_A", "a_B" }.Select(a => StudioCore.Editors.LuaEditor.LuaSituation.LooksLikeConstant(b + (char)c + a) ? "1" : "0")))}");
}
else if (what == "hard")
{
    string Goal(string body) => "RegisterTableGoal(GOAL_X_Battle, 'x') Goal.Activate = function (self, ai, goal) local w, f = {}, {} " + body + " f[1] = REGIST_FUNC(ai, goal, Act) Common_Battle_Activate(ai, goal, w, f, 5) end function Act(ai, goal) F0(ai, goal) end ";
    string R(string s, int n) => string.Concat(Enumerable.Repeat(s, n));
    var src = args[1] switch
    {
        "nested" => Goal(R("if ai then ", count) + R("end ", count)),
        "sum" => Goal("w[1] = ai:GetDist(TARGET_ENE_0)" + R(" + 1", count)),
        "and" => Goal("if ai:GetDist(TARGET_ENE_0) > 1" + R(" and ai:GetHpRate(TARGET_SELF) > 0.1", count) + " then w[1] = 5 end"),
        "concat" => Goal("w[1] = 1 local z = 1" + R(" .. 1", count)),
        "minus" => Goal("w[1] = " + R("- ", count) + "1"),
        "elseif" => Goal("if ai:GetDist(TARGET_ENE_0) == 1 then w[1] = 1 " + R("elseif ai:GetHpRate(TARGET_SELF) > 0.1 then w[1] = 5 ", count) + "end"),
        "paren" => Goal("w[1] = " + R("(", count) + "1" + R(")", count)),
        "sumelse" => Goal("w[1] = 1 local z = 1" + R(" + 1", count)),
        "chain" => "function H0(ai) return ai:GetMapHitRadius(TARGET_SELF) end " + string.Concat(Enumerable.Range(1, count).Select(i => $"function H{i}(ai) return H{i - 1}(ai) + 0 end ")) + Goal(string.Concat(Enumerable.Range(1, count).Select(i => $"if H{i}(ai) then w[1] = 1 end "))),
        _ => Goal("") + string.Concat(Enumerable.Range(0, 5).Select(i => $"function F{i}(ai, goal) {R($"F{i + 1}(ai, goal) ", count)} end ")),
    };
    if (args.Length > 3) { Case($"{args[1]} {count}", src, [], 3); return; }
    var watch = Stopwatch.StartNew();
    var result = ScriptLuaSim.Describe(src, [], 3);
    o.WriteLine($"{args[1]} {count}: {result.Count} lines, {result[^1][..Math.Min(60, result[^1].Length)]}, {watch.ElapsedMilliseconds} ms");
}
else if (what == "library")
    o.WriteLine(JsonSerializer.Serialize(SimScripts.Libraries, ScriptLuaSim.Json));
