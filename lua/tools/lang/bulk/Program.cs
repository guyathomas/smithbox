using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Smithbox.ParityApp.LuaLang;
using StudioCore.Editors.LuaEditor;

ScriptLuaLang.Setup("/home/user/wt/lua-lang");
var options = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
using var w = new StreamWriter(args[1], false, new UTF8Encoding(false));
void Put(string name, string src) => w.WriteLine(JsonSerializer.Serialize(new { Name = name, Source = src, Expected = ScriptLuaLang.Describe(src) }, options));
switch (args[0])
{
    case "random":
        for (var seed = int.Parse(args[2]); seed < int.Parse(args[3]); seed++)
            foreach (var (name, src) in LuaSamples.Random(seed, 100, seed % 10 == 0 ? 6000 : 900))
                Put(name, src);
        break;
    case "damaged":
    {
        // Real scripts and the samples, damaged again and again
        var random = new Random(int.Parse(args[2]));
        var count = int.Parse(args[3]);
        var files = args.Skip(4).Select(f => (Path.GetFileName(f), LuaLexer.ShiftJis.GetString(File.ReadAllBytes(f)))).Concat(LuaSamples.Scripts.Select(s => (s.Name, s.Source))).ToArray();
        foreach (var (name, src) in files)
        {
            Put(name, src);
            for (var i = 0; i < count; i++)
                Put($"{name} {i}", LuaSamples.Damage(random, src));
        }
        break;
    }
    case "uses":
        // Calls of the same few IDs, many to a line, in functions inside each other, whose bodies are read breadth first
        for (var seed = int.Parse(args[2]); seed < int.Parse(args[3]); seed++)
        {
            var r = new Random(seed);
            var o = new StringBuilder();
            var perLine = r.Next(1, 30);
            void Body(int depth)
            {
                for (var i = r.Next(depth == 0 ? 400 : 40); i > 0; i--)
                {
                    if (r.Next(perLine) == 0) o.Append('\n');
                    if (depth < 5 && r.Next(12) == 0)
                    {
                        o.Append(r.Next(3) switch { 0 => "function f() ", 1 => "x = function() ", _ => "each(function() " });
                        var close = o.ToString().EndsWith("each(function() ") ? "end) " : "end ";
                        Body(depth + 1);
                        o.Append(close);
                    }
                    else
                        o.Append(r.Next(4) switch { 0 => $"a:HasSpecialEffectId(b, {r.Next(1, 4)}) ", 1 => $"SetCoolTime(a, b, {3000 + r.Next(2)}, {i}) ", 2 => $"if a:HasSpecialEffectId(b, {r.Next(1, 4)}) then end ", _ => $"a:AddSubGoal(G{i}, 1, {3000 + r.Next(2)}) " });
                }
            }
            Body(0);
            Put($"uses {seed}", o.ToString());
        }
        break;
    case "numbers":
    {
        var r = new Random(int.Parse(args[2]));
        string Digits(int n) => string.Concat(Enumerable.Range(0, n).Select(_ => (char)('0' + r.Next(10))));
        for (var k = 0; k < 300; k++)
            Put($"numbers {k}", string.Join('\n', Enumerable.Range(0, 1000).Select(_ => "x = " + (r.Next(4) switch
            {
                0 => BitConverter.Int64BitsToDouble(r.NextInt64() & long.MaxValue) is var d && double.IsFinite(d) ? d.ToString("E" + r.Next(14, 25)) : "1",
                1 => Digits(r.Next(1, 30)) + "." + Digits(r.Next(30)),
                2 => "." + Digits(r.Next(1, 40)) + "e-" + r.Next(330),
                _ => Digits(r.Next(1, 60)) + "e" + r.Next(300),
            })).Prepend("y = 1")));
        break;
    }
    case "structure":
        foreach (var o in ScriptLuaLang.StructureCases(new Random(int.Parse(args[2])), int.Parse(args[3])))
            w.WriteLine(JsonSerializer.Serialize(o, options));
        break;
}
