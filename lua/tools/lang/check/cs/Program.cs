using System.Diagnostics;
using System.Text;
using StudioCore.Editors.LuaEditor;

Facts.Setup();
if (args[0] == "show")
{
    Console.OutputEncoding = Encoding.UTF8;
    var line = File.ReadAllText(args[2]);
    Console.Write(Facts.Of(args[1][0], line).ToString());
    return;
}

if (args[0] == "hard") { Spot.Hard(); return; }
if (args[0] == "culture") { Spot.Culture(); return; }
if (args[0] == "pairs") { Spot.Pairs(); return; }
if (args[0] == "depth") { Spot.Depth(int.Parse(args[1]), int.Parse(args[2]), int.Parse(args[3])); return; }
int seed = int.Parse(args[2]), count = int.Parse(args[3]);
using var file = new BinaryWriter(new BufferedStream(File.Create(args[1]), 1 << 20));
int written = 0, valid = 0, throws = 0;
void Put(char mode, string src)
{
    // Half a character can't be in a file or a Rust string
    src = Encoding.UTF8.GetString(Encoding.UTF8.GetBytes(src));
    var facts = Facts.Of(mode, src);
    var bytes = Encoding.UTF8.GetBytes(src);
    file.Write((byte)mode);
    file.Write(bytes.Length);
    file.Write(bytes);
    file.Write(Facts.Hash(facts));
    written++;
    if (mode is 'f' or 'l')
    {
        if (facts.Length == 6) throws++;
        else if (LuaParser.Parse(src).IsValid) valid++;
    }
}

void Run()
{
    var time = Stopwatch.StartNew();
    var gen = new Gen(seed);
    var r = new Random(seed);
    switch (args[0])
    {
        case "short":
        {
            // Every sequence of up to `count` tokens
            var n = Gen.Tokens.Length;
            for (var length = 0; length <= count; length++)
            {
                var total = (long)Math.Pow(n, length);
                for (var i = 0L; i < total; i++)
                {
                    var s = new StringBuilder();
                    for (long k = 0, x = i; k < length; k++, x /= n)
                        s.Append(Gen.Tokens[x % n]).Append(k % 3 == 1 ? '\n' : ' ');
                    Put('l', s.ToString());
                }
            }
            break;
        }
        case "framed":
        {
            // Every sequence of 3 tokens (2 for the long frames) in places of all kinds
            string[] frames = ["x = @", "x = {@}", "f(@)", "function f(@) end", "for @ do end", "if a then @ end", "a.b@", "local @", "x = function() @ end", "repeat @ until a", "Goal.X = function(self) @ end y = 1", "x = (a @ b)", "local a function a() end @", "a, @ = 1, 2"];
            var n = Gen.Tokens.Length;
            foreach (var frame in frames)
                for (var i = 0; i < n * n * n; i++)
                    Put('l', frame.Replace("@", Gen.Tokens[i % n] + " " + Gen.Tokens[i / n % n] + "\n" + Gen.Tokens[i / n / n]));
            break;
        }
        case "chars":
            // Every character of the basic plane where it could be read in more than one way
            for (var i = 0; i <= 0xFFFF; i++)
            {
                var c = (char)i;
                if (char.IsSurrogate(c)) continue;
                Put('f', $"{c} = 1");
                Put('l', $"a{c}b = 1 {c}");
                Put('l', $"a = 1{c}");
                Put('l', $"a = .{c}");
                Put('l', $"local f1_local{c} = a:Get{c}x(TARGET_SELF)");
                Put('l', $"local f1_local0 = Get{c}(TARGET_ENE_0) local f1_local1 = {c}(1) local f1_local2 = a_{c}{c}B(1)");
                Put('l', $"local f1_local0 = x{c}(1) local f1_local1 = A{c}b(1) local f1_local2 = A{c}(1)");
                Put('l', $"Goal.X = function(f1_arg{c}, f{c}_arg1, f1_arg0) end");
                Put('f', $"a = \"{c}\" -- {c}\nREGISTER_GOAL(A, '{c}{c}')");
                if (i > 4) Put('s', $"6130{c}430000{c}\u00016130:7,430000:1,0:1\u00010\u0001GOAL_6130{c}430000{c}\u0002GOAL_{c}\u0001a\u0001\u0004");
            }
            break;
        case "scripts":
            for (var i = 0; i < count; i++)
                Put('f', gen.Script(r.Next(200)));
            break;
        case "mutated":
        {
            var last = "a = 1";
            for (var i = 0; i < count; i++)
            {
                var s = r.Next(4) switch { 0 => gen.Names(r.Next(5)), 1 => gen.References(400), _ => gen.Script(r.Next(100)) };
                Put('f', gen.Mutate(s, last));
                last = s;
            }
            break;
        }
        case "files":
        {
            var files = args.Skip(4).Select(f => LuaLexer.ShiftJis.GetString(File.ReadAllBytes(f))).ToArray();
            foreach (var f in files) Put('f', f);
            for (var i = 0; i < count; i++)
            {
                // A piece of a file, so that each has more than one chance to be read to its end
                var s = files[r.Next(files.Length)];
                var from = r.Next(s.Length);
                s = s.Substring(from, Math.Min(s.Length - from, r.Next(3000)));
                Put('f', gen.Mutate(s, files[r.Next(files.Length)] is var o ? o[..Math.Min(o.Length, 100)] : ""));
            }
            break;
        }
        case "names":
            for (var i = 0; i < count; i++) Put('f', gen.Names(r.Next(1, 12)));
            break;
        case "references":
            for (var i = 0; i < count; i++) Put('f', gen.References(r.Next(200, 5000)));
            break;
        case "nested":
            for (var i = 0; i < count; i++)
            {
                var s = gen.Nested(r.Next(1, i % 10 == 0 ? 200 : 70));
                Put(i % 10 == 0 ? 'l' : 'f', r.Next(3) == 0 ? gen.Mutate(s, s) : s);
            }
            break;
        case "numbers":
            for (var i = 0; i < count; i++) foreach (var line in gen.Numbers().Split('\n')) Put('l', line);
            break;
        case "cases":
            for (var i = 0; i < count; i++) Put('s', gen.Case());
            break;
        case "bytes":
            for (var i = 0; i < count; i++) Put('b', gen.RandomBytes());
            break;
    }
    Console.WriteLine($"{args[0]} {seed}: {written} written, {valid} valid, {throws} throw, {time.Elapsed.TotalSeconds:F0} s");
}

Exception failure = null;
var thread = new Thread(() => { try { Run(); } catch (Exception e) { failure = e; } }, 1 << 30);
thread.Start();
thread.Join();
if (failure != null) { Console.WriteLine(failure); Environment.Exit(1); }
