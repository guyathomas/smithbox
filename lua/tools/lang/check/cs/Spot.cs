using System.Text;
using StudioCore.Editors.LuaEditor;

/// Claims of the first report that a run can settle
static class Spot
{
    public static void Pairs()
    {
        _ = LuaLexer.ShiftJis;
        var all = Encoding.GetEncoding(932);
        int lost = 0, same = 0;
        for (var i = 0x8100; i < 0x10000; i++)
        {
            byte[] b = [(byte)(i >> 8), (byte)i];
            if (b[0] is >= 0xA0 and < 0xE0 or > 0xFC) continue;
            var a = all.GetString(b);
            var s = LuaLexer.ShiftJis.GetString(b);
            if (s.Length == 1 && s == a) same++;
            else if (a.Length == 1 && a != "・" && s == "?") lost++;
        }
        Console.WriteLine($"{same} pairs read the same with code page 932 and the editor's encoding, {lost} are '?' only in the editor's");
        Console.WriteLine(LuaLexer.ShiftJis.GetString([0x87, 0x90]) + all.GetString([0x87, 0x90]));
    }

    public static void Hard()
    {
        for (var count = 60; count <= 120; count += 5)
            for (var equal = 1; equal < 12; equal++)
            {
                var keys = HardKeys(count, equal);
                var items = keys.Select((key, i) => (Key: key, Place: i)).ToList();
                items.Sort((a, b) => a.Key.CompareTo(b.Key));
                Console.WriteLine($"{count} {equal};{string.Join(',', keys)};{string.Join(',', items.Select(x => x.Place))}");
            }
    }

    static int[] HardKeys(int count, int equal)
    {
        var keys = Enumerable.Repeat(count, count).ToArray();
        var (next, candidate) = (0, 0);
        Enumerable.Range(0, count).ToList().Sort((a, b) =>
        {
            if (keys[a] == count && keys[b] == count)
                keys[a == candidate ? a : b] = next++;
            if (keys[a] == count)
                candidate = a;
            else if (keys[b] == count)
                candidate = b;
            return keys[a].CompareTo(keys[b]);
        });
        var random = new Random(equal); return keys.Select(k => k < 28 ? k : 28 + random.Next(6)).ToArray();
    }

    public static void Culture()
    {
        int start = 0, name = 0; var ends = new HashSet<char>(); var list = "";
        for (var i = 0; i <= 0xFFFF; i++)
        {
            var c = (char)i;
            if (char.IsSurrogate(c)) continue;
            if (!("Get" + c).StartsWith("Get")) { start++; if (char.IsLetterOrDigit(c)) { name++; list += $"{i:X4} "; } }
            if (char.IsDigit(c) && (c < 0x30 || c > 0x39))
                foreach (var d in "012")
                    if (("f1_arg" + c).EndsWith("_arg" + d)) ends.Add(c);
        }
        Console.WriteLine($"StartsWith: {start} characters, {name} letters or digits: {list}");
        Console.WriteLine($"EndsWith: {ends.Count} digits, in Shift-JIS: {ends.Count(c => LuaLexer.FindUnencodable(c.ToString()) == null)}");
        Console.WriteLine($"StartsWith GOAL_: {Enumerable.Range(0, 0x10000).Count(i => char.IsLetterOrDigit((char)i) && !("GOAL_" + (char)i).StartsWith("GOAL_"))} letters or digits");
    }

    public static void Depth(int way, int n, int kb)
    {
        string s = way switch
        {
            0 => "x = " + new string('(', n) + "1" + new string(')', n),
            1 => string.Concat(Enumerable.Repeat("function f() ", n)) + string.Concat(Enumerable.Repeat("end ", n)),
            2 => "x = " + string.Concat(Enumerable.Repeat("1 .. ", n)) + "1",
            _ => string.Concat(Enumerable.Repeat("if a then ", n)) + string.Concat(Enumerable.Repeat("end ", n)),
        };
        var t = new Thread(() => Console.WriteLine($"{way} {n}: {LuaParser.Parse(s).IsValid}"), kb * 1024);
        t.Start();
        t.Join();
    }
}
