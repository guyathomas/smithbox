using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.LuaEditor;
using StudioCore.Interface;

namespace Smithbox.ParityApp.LuaLang;

/// <summary>
/// What the Lua Editor's lexer, parser, renaming and script tools say about scripts, as text lines a Rust test makes as
/// well (tests/lua_lang/describe.rs), and .NET's character tables they depend on.
/// </summary>
public sealed class ScriptLuaLang : IFixtureGenerator
{
    public string Crate => "sb-lua";

    public void Generate(Fixtures fixtures)
    {
        Setup(Path.Join(fixtures.Directory, "..", "..", "..", "..", ".."));

        var scripts = LuaSamples.Scripts.Concat(LuaSamples.Broken.Select((s, i) => ($"broken {i}", s)))
            .Concat(LuaSamples.Random(1, 60, 400)).ToList();
        fixtures.Bytes("lua_lang/scripts.json", Lines(scripts.Select(s => (object)new { Name = s.Item1, Source = s.Item2, Expected = Describe(s.Item2) })));
        fixtures.Bytes("lua_lang/structure.json", Lines(StructureCases(new Random(2), 100)));
        fixtures.Bytes("lua_lang/text.json", Lines([TextFacts()]));

        // The tables of src/lua_lang/chars.rs: runs of characters of one class, and the uppercase of those that have one
        var classes = new List<byte>();
        var uppercase = new List<byte>();
        var previous = -1;
        for (var i = 0; i <= char.MaxValue; i++)
        {
            var c = (char)i;
            var kind = char.IsWhiteSpace(c) ? 5 : char.IsDigit(c) ? 4 : char.IsLower(c) ? 3 : char.IsUpper(c) ? 2 : char.IsLetter(c) ? 1 : 0;
            if (kind != previous)
                classes.AddRange([(byte)i, (byte)(i >> 8), (byte)kind, 0]);
            previous = kind;
            var upper = char.ToUpperInvariant(c);
            if (upper != c)
                uppercase.AddRange([(byte)i, (byte)(i >> 8), (byte)upper, (byte)(upper >> 8)]);
        }
        fixtures.Bytes("../../src/lua_lang/char_classes.bin", classes.ToArray());
        fixtures.Bytes("../../src/lua_lang/uppercase.bin", uppercase.ToArray());
    }

    /// <summary>The localized texts, without starting the application</summary>
    public static void Setup(string repository)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        SetLanguage("English");
        var texts = (Dictionary<string, string>)typeof(LOC).GetField("Localization", BindingFlags.NonPublic | BindingFlags.Static).GetValue(null);
        using var file = JsonDocument.Parse(File.ReadAllText(Path.Join(repository, "src/Smithbox.Data/Assets/Localization/English/Lua-Editor.json")));
        foreach (var entry in file.RootElement.GetProperty("Entries").EnumerateArray())
            texts[entry.GetProperty("Key").GetString()] = entry.GetProperty("Text").GetString();
    }

    private static void SetLanguage(string name) => Startup.Current = new Startup { Program_Language = name, SetProgramLanguage = true };

    public static byte[] Lines(IEnumerable<object> values)
    {
        var options = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
        return Encoding.UTF8.GetBytes("[\n" + string.Join(",\n", values.Select(v => JsonSerializer.Serialize(v, options))) + "\n]\n");
    }

    /// <summary>Everything the ported classes say about a script; "throws" where the C# does</summary>
    public static List<string> Describe(string src)
    {
        var lines = new List<string>();
        try
        {
            var problems = new List<LuaProblem>();
            var tokens = LuaLexer.Tokenize(src, problems, true);
            lines.Add("tokens " + string.Join(' ', tokens.Select(t => $"{Letter(t)}{t.Start}:{t.Length}:{t.Line}:{t.Column}")));
            if (tokens.Any(t => t.Text != src.Substring(t.Start, t.Length)))
                throw new InvalidDataException("A token's text isn't its place's");
            if (!tokens.Where(t => t.Kind != LuaTokenKind.Comment).SequenceEqual(LuaLexer.Tokenize(src, null)))
                throw new InvalidDataException("Comments change the other tokens");
            Problems("lexer", src, problems, lines, () =>
            {
                var again = new List<LuaProblem>();
                LuaLexer.Tokenize(src, again);
                return again;
            });
        }
        catch (ArgumentOutOfRangeException)
        {
            // A string that ends the text with a backslash
            return ["throws"];
        }

        var parse = LuaParser.Parse(src);
        var t = parse.Tokens;
        Problems("parser", src, parse.Problems, lines, () => LuaParser.Parse(src).Problems);
        lines.Add("globals " + string.Join(' ', parse.Globals));
        lines.Add("definitions " + string.Join(' ', parse.Definitions.Select(d => $"{d.Name ?? "?"}:{d.Line}:{d.Column}:{(d.IsFunction ? "f" : "v")}{(d.IsTopLevel ? "t" : "n")}")));
        lines.Add("statements " + string.Join(' ', parse.TopLevelStatements.Select(s => Range(s.First, s.Last))));
        lines.Add("locals " + string.Join(' ', parse.TopLevelLocals.Order(StringComparer.Ordinal)));
        if (parse.Tree != null)
        {
            var tree = new StringBuilder("tree ");
            Block(tree, parse.Tree);
            lines.Add(tree.ToString());

            var hash = new Fnv();
            var calls = parse.Tree.AllStatements().Select(s =>
            {
                hash.Add(s.SourceOf(src, t));
                return s.First + string.Concat(s.Calls().Select(c =>
                {
                    hash.Add(c.SourceOf(src, t));
                    return "," + Range(c.First, c.Last);
                }));
            });
            lines.Add("calls " + string.Join(' ', calls));
            lines.Add($"sources {hash}");
            var functions = new Dictionary<string, LuaFunctionExpr>();
            parse.Tree.AddGlobalFunctions(functions);
            lines.Add("functions " + string.Join(' ', functions.Select(f => $"{f.Key}:{f.Value.First}")));
        }

        lines.Add("registrations " + string.Join(' ', LuaScriptStructure.Registrations(parse).Select(r => $"{r.Constant}:{r.NameToken}")));
        lines.Add("constants " + string.Join(' ', LuaScriptStructure.ListConstants(parse).Select(c => $"{c.Name}:{Bits(c.Value)}:{c.FirstLine}:{c.LastLine}")));
        try
        {
            lines.Add("defined " + string.Join(' ', LuaScriptStructure.DefinedFunctions(parse).Order(StringComparer.Ordinal)));
        }
        catch (NullReferenceException)
        {
            // A function given to something without a plain name
            lines.Add("defined throws");
        }
        var references = LuaReferences.Read(parse);
        lines.Add("spEffects " + References(references.SpEffects));
        lines.Add("animations " + References(references.Animations));

        Text(lines, "names", src, LuaNames.Apply(src));
        var renames = t.Where(x => x.Kind == LuaTokenKind.Name && x.Length % 3 == 0).Select(x => x.Text).Distinct().ToDictionary(x => x, x => x + "_R");
        Text(lines, "renamed", src, LuaScriptStructure.RenameScript(src, parse, s => s.Length % 2 == 0 ? $"<{s}>" : s, renames));
        var edited = new Fnv();
        edited.Add(LuaScriptStructure.InsertLines(src, [(2, "A"), (0, "B"), (2, "C\r"), (1000000, "D"), (3, "E")]));
        edited.Add(LuaScriptStructure.RemoveLines(src, [(2, 3), (5, 5), (1, 1), (3, 4)]));
        lines.Add($"edited {edited}");

        var bad = LuaLexer.FindUnencodable(src);
        lines.Add(bad is { } b ? $"unencodable {b.Line}:{b.Column}:{Whole(src, b.Line, b.Column)}" : "unencodable");
        try
        {
            var escaped = (string)typeof(LuaCompile).GetMethod("EscapeTrailBytes", BindingFlags.NonPublic | BindingFlags.Static).Invoke(null, [src]);
            Text(lines, "escaped", src, escaped);
            lines.Add(bad == null ? $"bytes {Fnv.Of(LuaLexer.ShiftJis.GetBytes(escaped))}" : "bytes");
        }
        catch (TargetInvocationException e) when (e.InnerException is EncoderFallbackException)
        {
            lines.Add("escaped throws");
        }
        lines.Add($"incomplete {LuaDecompile.IsIncomplete(src)}");
        return lines;
    }

    private static void Text(List<string> lines, string what, string src, string text) => lines.Add(text == src ? what : $"{what} {text}");

    /// <summary>Position, localization key and English text of each problem</summary>
    private static void Problems(string what, string src, List<LuaProblem> problems, List<string> lines, Func<List<LuaProblem>> again)
    {
        // In this language, a text is its key
        SetLanguage("Test Language");
        var keys = again();
        SetLanguage("English");
        lines.AddRange(problems.Zip(keys, (p, key) =>
        {
            // The C# names half of a character of two units, which isn't text: the Rust names all of it
            var message = key.Message == "LUA_Syntax_Unexpected_Character" ? LOC.Get(key.Message, Whole(src, p.Line, p.Column)) : p.Message;
            return $"{what} {p.Line}:{p.Column} {key.Message} {message}";
        }));
    }

    /// <summary>The character at a place, both halves of it if it has two</summary>
    private static string Whole(string src, int line, int column)
    {
        var at = 0;
        for (var l = 1; l < line; l++)
            at = src.IndexOf('\n', at) + 1;
        at += column - 1;
        if (char.IsLowSurrogate(src[at]) && at > 0)
            at--;
        return char.IsHighSurrogate(src[at]) ? src.Substring(at, 2) : src[at].ToString();
    }

    private static char Letter(LuaToken t) => t.Kind switch
    {
        LuaTokenKind.Name => 'n',
        LuaTokenKind.Keyword => 'k',
        LuaTokenKind.Number => 'd',
        LuaTokenKind.String => 's',
        LuaTokenKind.Comment => 'c',
        LuaTokenKind.Symbol => 'o',
        LuaTokenKind.EndOfFile => 'e',
        _ => 'x',
    };

    private static string Range(int first, int last) => first == last ? $"{first}" : $"{first}-{last}";

    private static string Bits(double value) => BitConverter.DoubleToInt64Bits(value).ToString("x");

    private static string References(List<LuaReference> list) =>
        string.Join(' ', list.Select(r => $"{r.Id}:{string.Join(',', r.Uses.Select(u => $"{u.Call}@{u.Line}"))}"));

    private static void Block(StringBuilder o, LuaBlock block)
    {
        o.Append('{').Append(Range(block.First, block.Last));
        foreach (var stat in block.Stats)
        {
            o.Append(" (").Append(Range(stat.First, stat.Last)).Append(' ');
            switch (stat)
            {
                case LuaIfStat s:
                    o.Append("if");
                    foreach (var (condition, body) in s.Clauses)
                    {
                        Expr(o, condition);
                        Block(o, body);
                    }
                    if (s.Else != null)
                    {
                        o.Append("else");
                        Block(o, s.Else);
                    }
                    break;
                case LuaAssignStat s:
                    o.Append("set");
                    s.Targets.ForEach(e => Expr(o, e));
                    o.Append(" =");
                    s.Values.ForEach(e => Expr(o, e));
                    break;
                case LuaLocalStat s:
                    o.Append("local ").AppendJoin(',', s.Names).Append(" =");
                    s.Values.ForEach(e => Expr(o, e));
                    break;
                case LuaCallStat s:
                    o.Append("do");
                    Expr(o, s.Call);
                    break;
                case LuaFunctionStat s:
                    o.Append(s.IsLocal ? "local function " : "function ").Append(s.Name);
                    Expr(o, s.Function);
                    break;
                case LuaReturnStat s:
                    o.Append("return");
                    s.Values.ForEach(e => Expr(o, e));
                    break;
                case LuaLoopStat s:
                    o.Append(s.Keyword);
                    Block(o, s.Body);
                    break;
                case LuaBreakStat:
                    o.Append("break");
                    break;
            }
            o.Append(')');
        }
        o.Append('}');
    }

    private static void Expr(StringBuilder o, LuaExpr e)
    {
        o.Append(" (").Append(Range(e.First, e.Last)).Append(' ');
        switch (e)
        {
            case LuaNumberExpr n:
                o.Append('#').Append(Bits(n.Value));
                break;
            case LuaStringExpr:
                o.Append('"');
                break;
            case LuaConstantExpr c:
                o.Append(c.Keyword);
                break;
            case LuaNameExpr n:
                o.Append(':').Append(n.Name);
                break;
            case LuaFieldExpr f:
                o.Append('.').Append(f.Name);
                Expr(o, f.Object);
                break;
            case LuaIndexExpr i:
                o.Append("[]");
                Expr(o, i.Object);
                Expr(o, i.Key);
                break;
            case LuaCallExpr c:
                o.Append("call ").Append(c.Method ?? "-");
                Expr(o, c.Callee);
                c.Arguments.ForEach(a => Expr(o, a));
                break;
            case LuaFunctionExpr f:
                o.Append("fn ").AppendJoin(',', f.Parameters).Append(f.IsVararg ? "..." : "");
                Block(o, f.Body);
                break;
            case LuaBinaryExpr b:
                o.Append(b.Operator);
                Expr(o, b.Left);
                Expr(o, b.Right);
                break;
            case LuaUnaryExpr u:
                o.Append('u').Append(u.Operator);
                Expr(o, u.Operand);
                break;
            case LuaParenExpr p:
                o.Append("()");
                Expr(o, p.Inner);
                break;
            case LuaTableExpr t:
                o.Append("{}");
                foreach (var f in t.Fields)
                {
                    if (f.Key != null)
                    {
                        o.Append(" [");
                        Expr(o, f.Key);
                        o.Append("]=");
                    }
                    else if (f.Name != null)
                        o.Append(' ').Append(f.Name).Append('=');
                    Expr(o, f.Value);
                }
                break;
        }
        o.Append(')');
    }

    /// <summary>The functions of LuaScriptStructure that take no script, on made-up names</summary>
    public static IEnumerable<object> StructureCases(Random random, int count)
    {
        string[] names =
        [
            "430000_battle", "Pot6130Battle", "006130", "GOAL_430000_Battle", "GOAL_EnemyJump6130_00006130", "x16130", "61306130", "6130６", "６6130",
            "０6130", "GOAL_NPC_YUPASAMA", "000", "0", "a0b00", "", "GOAL_", "end", "end\n", "a\n", "a\n\n", "_x9", "9x", "ａ", "表6130表", "-5", "0-5x",
            "GOAL_ﾞ6130", "Jump_0430000", "あ0430001い430001", "2147483647", "-2147483648",
        ];
        int[] ids = [6130, 430000, 430001, 0, -5, 5, 9999999, 100, 1, int.MaxValue, int.MinValue];
        double[] values = [430500, 6130.9, -0.5, 1e19, -1e19, double.NaN, double.PositiveInfinity, 0];

        T Pick<T>(T[] from) => from[random.Next(from.Length)];
        string Name() => random.Next(3) > 0 ? Pick(names) : string.Concat(Enumerable.Range(0, random.Next(12)).Select(_ => Pick(["0", "0", "6", "1", "3", "5", "_", "-", "a", "表", "１", "6130", "0"])));

        for (var i = 0; i < count; i++)
        {
            var s = i < names.Length ? names[i] : Name();
            (int From, int To)[] changes = Enumerable.Range(0, random.Next(1, 4)).Select(_ => (Pick(ids), Pick(ids))).ToArray();
            var constants = new Dictionary<string, string>();
            for (var k = random.Next(4); k > 0; k--)
                constants[random.Next(3) == 0 ? s : random.Next(2) == 0 ? "GOAL_" + s : Name()] = (random.Next(2) == 0 ? "GOAL_" : "") + Name();
            var value = Pick(values);
            var functions = new HashSet<string> { Name(), Name() + "_Activate", Name() };
            var goal = new LUAINFO.Goal(1, s, false, false, random.Next(2) == 0 ? Name() : null);

            yield return Case(s, changes, value, constants, functions, goal);
        }

        yield return Case("ﾞ6130", [(5, 6)], 0, new() { ["GOAL_ﾞ6130"] = "GOAL_ﾞ1" }, [], new LUAINFO.Goal(1, "a", false, false, null));
        yield return Case("6130６", [(6130, 5)], 0, [], [], new LUAINFO.Goal(1, "a", false, false, null));
        yield return Case("A", [(5, 6)], 0, new() { ["GOAL_A"] = "B" }, ["a_Activat"], new LUAINFO.Goal(1, "a", false, false, "b"));

        static object Case(string s, (int From, int To)[] changes, double value, Dictionary<string, string> constants, HashSet<string> functions, LUAINFO.Goal goal)
        {
            return new
            {
                Name = s,
                Ids = changes.Select(c => new[] { c.From, c.To }),
                Value = Bits(value),
                Constants = constants.Select(c => new[] { c.Key, c.Value }),
                Functions = functions.Order(StringComparer.Ordinal),
                Interrupt = goal.LogicInterruptName,
                RenameId = LuaScriptStructure.RenameId(s, changes[0].From, changes[0].To),
                ContainsId = LuaScriptStructure.ContainsId(s, changes[0].From),
                RenameIds = LuaScriptStructure.RenameIds(s, changes),
                CopyConstantName = LuaScriptStructure.CopyConstantName(s, changes, value),
                CopyRegistrationName = LuaScriptStructure.CopyRegistrationName(s, changes, constants),
                IsIdentifier = LuaScriptStructure.IsIdentifier(s),
                OwnsGoal = LuaScriptStructure.OwnsGoal(goal, functions),
            };
        }
    }

    /// <summary>What .NET's sort makes of lists with equal keys: short ones, and one its quicksort gives up on</summary>
    private static IEnumerable<object> SortCases()
    {
        var random = new Random(4);
        int[] Keys(int count, int limit) => Enumerable.Range(0, count).Select(_ => random.Next(limit)).ToArray();

        foreach (var keys in new[] { [2, 3, 1], [1, 1, 0], Keys(16, 4), Keys(17, 4), Keys(40, 6), HardKeys(60, random) })
        {
            var items = keys.Select((key, i) => (Key: key, Place: i)).ToList();
            items.Sort((a, b) => a.Key.CompareTo(b.Key));
            yield return new { Keys = keys, Order = items.Select(x => x.Place) };
        }
    }

    /// <summary>
    /// Keys that make a quicksort split off as little as possible each time, found by answering its own comparisons
    /// (M. D. McIlroy, "A Killer Adversary for Quicksort"). It never gets to the largest ones, so those can be any numbers.
    /// </summary>
    private static int[] HardKeys(int count, Random random)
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
        return keys.Select(k => k < 28 ? k : 28 + random.Next(6)).ToArray();
    }

    /// <summary>The templates, inserted and removed lines, and Shift-JIS, all of it as hashes</summary>
    private static object TextFacts()
    {
        var encoded = new Fnv();
        for (var i = 0; i <= char.MaxValue; i++)
        {
            // Half a character of two units never comes alone in Rust
            if (char.IsSurrogate((char)i))
                continue;
            encoded.Add(LuaLexer.FindUnencodable(((char)i).ToString()) == null
                ? Convert.ToHexString(LuaLexer.ShiftJis.GetBytes([(char)i])) : "-");
        }
        var decoded = new Fnv();
        for (var i = 0; i < 0x10000; i++)
            decoded.Add(LuaLexer.ShiftJis.GetString([(byte)(i >> 8), (byte)i, (byte)'a']));

        var random = new Random(3);
        string[] texts = ["", "\n", "a", "a\nb", "a\nb\n", "a\r\nb\r\n", "a\r\r\nb\nc", "\r", "a\r\n\r\n", "表\nソ\n能"];
        return new
        {
            ShiftJisEncoded = encoded.ToString(),
            ShiftJisDecoded = decoded.ToString(),
            TableTemplate = LuaScriptStructure.BattleTemplate("Test6130", true, false),
            BattleTemplate = LuaScriptStructure.BattleTemplate("Test6130", false, false),
            RegisteredBattleTemplate = LuaScriptStructure.BattleTemplate("Test6130", false, true),
            LogicTemplate = LuaScriptStructure.LogicTemplate("Test6130"),
            RegisteredLogicTemplate = LuaScriptStructure.LogicTemplate("Test6130", true),
            Sorted = SortCases(),
            Lines = Enumerable.Range(0, 50).Select(i =>
            {
                var text = texts[i % texts.Length];
                var added = Enumerable.Range(0, random.Next(5)).Select(k => (After: random.Next(6), Line: $"new{k}")).ToList();
                var removed = Enumerable.Range(0, random.Next(4)).Select(_ => (First: random.Next(5), Last: random.Next(6))).ToList();
                return new
                {
                    Text = text,
                    Added = added.Select(a => new object[] { a.After, a.Line }).ToArray(),
                    Removed = removed.Select(r => new[] { r.First, r.Last }).ToArray(),
                    Inserted = LuaScriptStructure.InsertLines(text, added),
                    Rest = LuaScriptStructure.RemoveLines(text, removed),
                };
            }).ToArray(),
        };
    }

    /// <summary>FNV-1a over UTF-16 units or bytes, each text followed by a separator</summary>
    private sealed class Fnv
    {
        private ulong Hash = 0xcbf29ce484222325;

        private void Add(uint unit) => Hash = (Hash ^ unit) * 0x100000001b3;

        public void Add(string text)
        {
            foreach (var c in text)
                Add((uint)c);
            Add(0x10000u);
        }

        public static string Of(byte[] bytes)
        {
            var hash = new Fnv();
            foreach (var b in bytes)
                hash.Add((uint)b);
            return hash.ToString();
        }

        public override string ToString() => Hash.ToString("x");
    }
}

/// <summary>Scripts in the style of the games', written for these tests, and random ones</summary>
public static class LuaSamples
{
    public static readonly (string Name, string Source)[] Scripts =
    [
        ("table goal", Lf("""
            RegisterTableGoal(GOAL_TestKnight_430000_Battle, "TestKnight_430000_Battle")
            REGISTER_GOAL_NO_UPDATE(GOAL_TestKnight_430000_Battle, true)

            Goal.Initialize = function (self, ai, goal, arg)
            end

            local chunkAnim = 3010
            Goal.Activate = function (self, ai, goal)
                Init_Pseudo_Global(ai, goal)
                local acts, funcs, after = {}, {}, {}
                Common_Clear_Param(acts, funcs, after)
                local dist = ai:GetDist(TARGET_ENE_0)
                local hprate = ai:GetHpRate(TARGET_SELF)
                local roll = ai:GetRandam_Int(1, 100)
                if ai:HasSpecialEffectId(TARGET_SELF, 5020) then
                    acts[20] = 100
                elseif dist >= 7.5 and hprate < 0.5 or not ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_F, 90) then
                    acts[1] = 30; acts[2] = 1e2
                else
                    acts[1] = SetCoolTime(ai, goal, 3000, 8, acts[1], 1)
                    acts[2] = SetCoolTime(ai, goal, chunkAnim, 8, acts[2], 1)
                end
                funcs[1] = REGIST_FUNC(ai, goal, TestKnight_Act01)
                funcs[20] = REGIST_FUNC(ai, goal, TestKnight_Act20)
                Common_Battle_Activate(ai, goal, acts, funcs, REGIST_FUNC(ai, goal, TestKnight_After), {})
            end

            function TestKnight_Act01(ai, goal, params)
                local anim = 3000
                local other = 3001
                other = other + 1
                local twice = 3002
                local twice = 3003
                goal:AddSubGoal(GOAL_COMMON_ApproachTarget, 5, TARGET_ENE_0, 2.9, TARGET_SELF, true, -1)
                goal:AddSubGoal(GOAL_COMMON_ComboAttackTunableSpin, 10, anim, TARGET_ENE_0, 9999, 0, 0, 0, 0)
                goal:AddSubGoal(GOAL_COMMON_ComboRepeat, 10, other, TARGET_ENE_0, 9999, 0, 0)
                goal:AddSubGoal(GOAL_COMMON_ComboRepeat, 10, twice, TARGET_ENE_0, 9999, 0, 0)
                goal:AddSubGoal(GOAL_COMMON_ComboFinal, 10, chunkAnim, TARGET_ENE_0, 9999, 0, 0)
                GetWellSpace_Odds = 0
                return GetWellSpace_Odds
            end

            Goal.Interrupt = function (self, ai, goal)
                if ai:IsInterupt(INTERUPT_ActivateSpecialEffect) then
                    if ai:GetSpecialEffectActivateInterruptId(5025) then
                        goal:ClearSubGoal()
                        ai:AddObserveSpecialEffectAttribute(TARGET_ENE_0, 90000)
                        ai:DeleteObserveSpecialEffectAttribute(TARGET_ENE_0, -1)
                        goal:AddSubGoal_Front(GOAL_COMMON_EndureAttack, 3, 3009, TARGET_ENE_0)
                        return true
                    end
                end
                return false
            end

            """)),
        ("global goal", Lf("""
            REGISTER_GOAL(GOAL_Pot6130_Battle, "Pot6130Battle")
            REGISTER_GOAL(GOAL_Pot6130_00006130, 'Pot6130Helper')
            REGISTER_GOAL(GOAL_Pot6130_Third)
            REGISTER_GOAL(GOAL_Pot6130_Fourth, [[Pot6130Fourth]])
            REGISTER_GOAL("text", "Pot6130Fifth")
            local localAttDist = 3
            local unusedDist, noValue, negative = 4.5, nil, - 7
            -- the acts: 近接攻撃
            function Pot6130Battle_Activate(ai, goal)
                local actPerArr = {}
                local actFuncArr = {}
                local defFuncParamTbl = {}
                Common_Clear_Param(actPerArr, actFuncArr, defFuncParamTbl)
                local fate = ai:GetRandam_Int(1, 100)
                if fate <= 40 then
                    goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000, TARGET_ENE_0, DIST_Middle, 0)
                elseif fate <= 40 + 30 then
                    goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3001, TARGET_ENE_0, DIST_Middle, 0) goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000, TARGET_ENE_0)
                    goal:AddSubGoal(GOAL_COMMON_Wait, 0.5, 99, 0, 0, 0)
                    goal:AddSubGoal(GOAL_COMMON_Wait, 0.5, 100.5, 0, 0, 0)
                end
                local tbl = { [1] = 10, name = "a", 5; ["key"] = { 1, 2, { 3 } }, f(), }
                Common_Battle_Activate(ai, goal, actPerArr, actFuncArr, Pot6130_ActAfter_AdjustSpace, defFuncParamTbl)
            end
            function Pot6130Battle_Update(ai, goal) return GOAL_RESULT_Continue end
            function Pot6130Battle_Terminate(ai, goal)
            end
            function Pot6130Battle_Interupt(ai, goal) return false; end
            """)),
        ("logic", Lf("""
            REGISTER_LOGIC_FUNC(LOGIC_ID_Hollow100000, "Hollow100000_Logic", "Hollow100000_Interupt")
            REGISTER_LOGIC_FUNC(LOGIC_ID_Hollow100001)
            REGISTER_LOGIC_FUNC(LOGIC_ID_Hollow100002, 5, "Only100002")
            REGISTER_LOGIC_FUNC()
            GOAL_ListA = 430000
            GOAL_ListB = -430001 GOAL_ListC = 0.5
            GOAL_ListD =
                430003
            GOAL_ListE, GOAL_ListF = 1, 2
            GOAL_ListG = "430004"
            function Hollow100000_Logic(ai)
                ai:AddTopGoal(GOAL_COMMON_Wait, 5, 3000, TARGET_NONE, 0, 0)
                ai:AddTopGoal(LogicGoal(), 5, 3000, TARGET_NONE, 0, 0)
            end
            function Hollow100000_Interupt(ai, goal)
                return false
            end
            """)),
        ("decompiled", Lf("""
            local f0_local0 = 3000
            local f0_local1 = GetDist(1)
            Goal.Activate = function (f1_arg0, f1_arg1, f1_arg2)
                local f1_local0 = {}
                local f1_local1 = {}
                local f1_local2 = {}
                Common_Clear_Param(f1_local0, f1_local1, f1_local2)
                local f1_local3 = f1_arg1:GetDist(TARGET_ENE_0)
                local f1_local4 = f1_arg1:GetRandam_Int(1, 100)
                local f1_local5 = f1_arg1:GetRandam_Int(1, 100)
                local f1_local6 = f1_arg1:GetHpRate(TARGET_SELF)
                local f1_local7 = f1_arg2:GetParam(0)
                local f1_local8 = f1_arg2:GetParam(1.5)
                local f1_local9 = f1_arg1:GetNumber(5)
                local f1_local10 = f1_arg1:GetNumber(f1_local9)
                local f1_local11 = f1_arg1:IsInsideTarget(TARGET_ENE_0, 1, 2)
                local f1_local12 = REGIST_FUNC(f1_arg1, f1_arg2, Test_After)
                local f1_local13 = Get_1()
                local f1_local14 = End(1)
                local f1_local15 = _()
                local f1_local16 = f1_local15(1)
                local f1_local17, f1_local18 = f1_arg1:GetTwo(1)
                local f1_local19 = f1_arg1:GetSpecialEffectActivateInterruptId(5025)
                local f1_local20 = _1(2)
                if f1_local3 < 5 then
                    f1_local0[1] = f1_local4
                end
                Common_Battle_Activate(f1_arg1, f1_arg2, f1_local0, f1_local1, f1_local12, f1_local2)
            end
            Goal.Update = function (f2_arg0, f2_arg1, f2_arg2)
                return Update_Default_NoSubGoal(f2_arg0, f2_arg1, f2_arg2)
            end
            Goal.Terminate = function (f3_arg0, f3_arg1, f3_arg2, f3_arg3)
                f3_arg1:Turn() f3_arg1:AddSubGoal()
                local ai, goal2, randInt = 1
            end
            function Plain(f4_arg0, f4_arg1)
                f4_arg1:AddSubGoal(1, 2)
                local f4_local0 = f4_arg0:GetRandam_Float(0, 1)
                local f4_local1 = f4_arg0:GetDistYSigned(TARGET_ENE_0)
                Common_Battle_Activate_PCbot(f4_arg0, f4_arg1, f4_local0, f4_local1, 5)
                Common_Kengeki_Activate(f4_arg0, f4_arg1, f4_local0, f4_local1, f4_local1)
            end
            Shared = f4_arg0
            """)),
        ("japanese", Lf("""
            -- 表示するソース：能力
            local 距離 = 5
            メッセージ = "表示"
            ｶﾅ = 'ソ能\n表' .. [[表]]　Ｇｅｔ１ = 1
            function 攻撃_Activate(ai, goal) goal:AddSubGoal(GOAL_攻撃, 5, 3000) end
            function f1_表示(f1_arg0, f1_arg１) f1_arg1:X() f1_arg１:AddSubGoal() end
            local f1_local0 = ai:Getﾞ(TARGET_ENE_0)
            local f１_local０ = ai:GetＤist(TARGET_ENE_0)
            local f1_local2 = ai:Get表(TARGET_SELF)
            local f1_local3 = ａｂｃ_ｄef_ЖЗ_жз(1)
            local f1_local4 = ＡＢＣ_ЖЗ(1)
            """)),
        ("outside the basic plane", "a = \"𠮷野家😀\" b = [[😀]] --[[ 😀 ]] c = '😀表' x = 1\nprint(\"é\", a) -- 😀\n-- ～\ny = 2"),
        ("statements", Lf("""
            do local a = 1; b = a end
            while a < 1 do break end
            for i = 1, 10 do print(i) end for i = 1, 10, 2 do i = 2 end
            for k, v in pairs(t) do k, v, w = v, k end
            repeat local x = f(); x = 1 until x == 1
            function a.b.c:d(x, ...) self.x = arg[1]; return x, 2 end
            local function fact(n) if n == 0 then return 1 else return n * fact(n - 1) end end
            a.b.c = function () inner = 1; inner2, a.b = 1 end
            a.b, c = function () end, 2
            t[1] = function () end
            f().x = function () end
            (g or h)(1){2}"three"[[four]]:five "six"
            x = -2 ^ 3 ^ 2 .. "a" .. "b" + 1 * 2 - 3 == 4 and not nil or true ~= false
            x = - - 5 x = not not a.b["c"][1](2):d(3) y = (1) z = {} w = { 1 }
            local e, f, g
            return
            """)),
        ("callbacks", Lf("""
            local shared = 5000
            Each(list, function (x) x:AddSubGoal(1, 2, 3000) Each(x, function (y) y:AddSubGoal(1, 2, shared) end) end)
            t = { function () z:AddSubGoal(1, 2, 3001) end }
            local f = function () local shared = 5001 z:AddSubGoal(1, 2, shared) return z:AddSubGoal(1, 2, 3002) end
            while z:AddSubGoal(1, 2, 3003) do z:AddSubGoal(1, 2, 3004) end
            shared2 = shared
            """)),
        ("operators", "x = a or b and c or d and e x = a == b < c .. d + e * f ^ g y = not a == b z = - a ^ - b * c"),
        ("order of calls", "x = f(1)(g(2), h(3)):i(j(4)) y = { [f(1)] = g(2), k = h(3), i(4) } z[a(1)][b(2)], z = c(3)[d(4)] .. e(5)"),
        ("names that are local", Lf("""
            local g local function h(arg, self) arg = 1 self = 2 end
            function g() end
            function a:b() self = 1 end
            function a:c() end
            function d(...) arg = 1 self = 1 end
            for k in f(function () k = 1 end) do end
            """)),
        ("registrations", Lf("""
            GOAL_A, GOAL_B = 1 GOAL_C = 1, 2
            RegisterTableGoal(GOAL_X, 5, "name") REGISTER_GOAL(GOAL_Y, 'even') REGISTER_GOAL(GOAL_Z, "even")
            """)),
        ("other numbers", Lf("""
            local shared = 5000
            do local inBlock = 4000 end
            function f(ai, goal)
                local shared = ai
                goal:AddSubGoal(G, 1, shared) goal:AddSubGoal(G, 1, inBlock)
                ai:DeleteObserveSpecialEffectAttribute(TARGET_SELF, 5030) ai:HasSpecialEffectId(TARGET_SELF, 0)
                goal:AddSubGoal(G, 1, 999999) goal:AddSubGoal(G, 1, 1000000) Other(1, 2, 3000) ai:SetCoolTime(1, 2, 3000)
            end
            """)),
        ("more names", Lf("""
            local f0_local1 = GetDist(1)
            local f0_local0 = GetDist(2)
            local f0_local01 = GetLife(1)
            dist3 = 1
            targetLife2 = 1
            function f(f1_arg0)
                local f1_local10 = GetDist(1) local f1_local9 = GetDist(1) local f1_local0 = GetLife(TARGET_ENE_0) local f1_local1 = GetLife(TARGET_ENE_0)
            end
            function g() local f2_local0 = GetDist(1) local f2_local1 = GetLife(TARGET_ENE_0) local f2_local2 = ai:Getﾟ(TARGET_ENE_0) end
            Goal.X = f(f3_arg1, f3_arg2)
            function h(f5_arg0) f5_arg0.AddSubGoal() local f5_local0 = _hit(b) local f5_local1 = GetParam(b) local f5_local2 = GetParam(b) local f5_local3 = GetParam(2) end
            a = Goal; X = function (f4_arg0, f4_arg1) end
            """)),
        // Many uses on few lines, whose order in the list is up to .NET's sort
        ("many uses", string.Concat(Enumerable.Range(0, 35).Select(i =>
            $"{(i % 7 == 0 ? "\n" : " ")}{(i % 5 == 0 ? "function f" + i + "() " : "")}a:AddSubGoal(G{i}, 1, {(i % 3 == 0 ? 3000 : 3001)}){(i % 5 == 0 ? " end" : "")}"))),
        ("three uses", "function f() a:AddSubGoal(G1, 1, 3000) a:AddSubGoal(G2, 1, 3000) end a:AddSubGoal(G3, 1, 3000)\nfunction g()\na:AddSubGoal(G1, 1, 3001) a:AddSubGoal(G2, 1, 3001) end\n"),
        ("windows line ends", "a = 1\r\n-- b\r\nb = \"x\\\r\n\"\r\n"),
        ("windows line ends, valid", "a = 1\r\n-- b\r\n\tb = [[x\r\ny]] c = 'x\\\ny'\r\nd = 1"),
        ("empty", ""),
        ("only a comment", "-- nothing"),
        ("numbers", "a = 0 b = 1. c = .5 d = 1.5e3 e = 1E-2 f = 1e+400 g = 1e-400 h = 123456789012345678901234567890 i = 0.1 j = 4.9406564584124654e-324 k = 2.2250738585072011e-308 l = 0e99999999999999999999"),
        ("incomplete", "-- Warning: block_5 was not used in code generation\na = 1"),
        ("incomplete function", "-- Warning: Function 3 using already code-generated block\na = 1"),
        ("odd spaces", "a\u00A0=\u30001\u2003b\u0085=\u20282\v\f\t"),
    ];

    /// <summary>Texts that span lines here have the line ends of this file, which can be Windows ones</summary>
    private static string Lf(string text) => text.ReplaceLineEndings("\n");

    public static readonly string[] Broken =
    [
        "x = (1", "x = (1\n+ 2", "x = f(1, 2\n\n", "if a then b() ", "if a then\nb()\nelse\nc()", "if a b() end", "while a do\n", "do\nx = 1\n",
        "for i = 1 do end", "for i, 5 in x do end", "for i of x do end", "for i, j = 1, 2 do end", "for i = 1, 2\nend", "for 5 = 1, 2 do end", "for i = 1, 2 do\n",
        "repeat x = 1", "repeat\nx = 1\n", "function", "function 5() end", "function a.5() end", "function a:b.c() end", "function f(a, 5) end", "function f(..., a) end",
        "function f(a\n", "function f()\nx = 1\n", "local", "local 5", "local a, 5", "local function", "local a = ", "local function f.g() end",
        "return 1\nx = 1", "return; x = 1", "break x = 1", "do return 1 x = 2 end", "do break; break end", "return return", "x = 1 end", "x = 1 else", "until x",
        "f() = 1", "a, f() = 1, 2", "(a) = 1", "a, (b) = 1, 2", "(a)", "a", "a.b", "a[1]", "a.b.c x = 1", "a b", "5", "\"a\"", "nil = 1", "x = ", "x = )", "x = 1 +", "x == 1",
        "a.5 = 1", "a. = 1", "a: = 1", "a:b = 1", "a:b", "a[1 = 2", "a[] = 1", "{} = 1", "x = {1, 2", "x = {1 2}", "x = {[1] 2}", "x = {[1 = 2}", "x = {a = }", "x = {,}", "x = {\n1,\n",
        "x = a and", "x = not", "x = ...", "function f(...) return ... end", "x = -", "x = 1 .. ", "a.b:c.d()", "a:b() = 1", "f{}.x", "goto a", "::a::", "x = 1 // 2", "x = a & b", "x = ~1",
        "x = #t", "x = 5 % 2", "x = 0x10", "x = 1e", "x = 1e+", "x = 1..2", "x = 1.2.3", "x = 5a", "x = ５", "x = 1ａ", "x != 1", "x = a ? b", "x = @", "x = $5", "x = `a`", "a = 1 \0 b = 2", "x = a\\b",
        "x = \"abc", "x = 'abc\ny = 1", "x = \"abc\\\ndef", "x = \"abc\\\ndef\nghi\"", "x = [[abc", "x = [[a\nbc\n\n", "x = [[a [[b]] ", "--[[ abc", "x = 1 --[[ a\nb\nc", "x = [==[a]==]", "--[==[ a\nb = ]==] c",
        "x = \"abc\\", "x = 'abc\\", "x = 😀", "𠮷 = 1", "x = \"😀\" y = 😀😀 z = %", "表 = = 1", "x = \"表", "x = ～1", "x = １", "\uFEFFx = 1", "x = ﾞ", "a = '\\", "[[a]]", "[", "]", ".", "..", "~", "=", "-", "--",
        "function f() return function() x = = 1 end end", "a.b.c = function() end x = ", "local q = 1 z = 1 function r() s = 1 end = ", "x = function\n(a)\nx = 1\n",
        "for i = 1, 2, 3, 4 do end", "x = {\n1 2}", "local f1_local0 = GetDist(1, 2) x = = 1",
    ];

    /// <summary>Random scripts: most parse, some are then damaged, and a few are only odd characters</summary>
    public static IEnumerable<(string Name, string Source)> Random(int seed, int count, int size)
    {
        var random = new Random(seed);
        for (var i = 0; i < count; i++)
        {
            var script = random.Next(12) == 0 ? new RandomLua(random).Soup(size / 4) : new RandomLua(random).Script(size);
            if (random.Next(2) == 0)
                script = RandomLua.Damage(random, script);
            yield return ($"random {seed} {i}", script);
        }
    }

    public static string Damage(Random random, string script) => RandomLua.Damage(random, script);

    /// <summary>Writes one random script</summary>
    private sealed class RandomLua(Random random)
    {
        private static readonly string[] Names =
        [
            "a", "b", "x", "i", "self", "arg", "ai", "goal", "goal2", "randInt", "Goal", "Goal", "targetDist", "actFuncs", "end_", "表", "ｶﾅ", "Ｇet", "_", "_1", "TARGET_ENE_0", "TARGET_SELF",
            "GOAL_430000", "GOAL_COMMON_Attack", "f0_local0", "f0_local1", "f1_local0", "f1_local1", "f1_local2", "f1_local3", "f2_local4", "f1_arg0", "f1_arg1", "f1_arg2", "f1_arg3", "f2_arg0",
            "f2_arg1", "f１_local１", "f1_arg０", "f1_localx", "f_local1", "f1_arg", "Common_Battle_Activate",
        ];

        private static readonly string[] Methods =
        [
            "GetDist", "GetRandam_Int", "GetRandam_Float", "GetSpecialEffectActivateInterruptId", "GetParam", "GetNumber", "Get", "get_x", "Get_1", "IsInsideTarget", "HasSpecialEffectId",
            "AddObserveSpecialEffectAttribute", "DeleteObserveSpecialEffectAttribute", "AddSubGoal", "AddTopGoal", "AddSubGoal_Front", "ClearSubGoal", "GetLife", "REGIST_FUNC", "GetＸ", "Getﾞ",
            "GetЖ_жЖ", "End", "IF", "__", "a_b_CD_eF", "GetTARGET", "表_示",
        ];

        private static readonly string[] Functions =
        [
            "SetCoolTime", "RegisterTableGoal", "REGISTER_GOAL", "REGISTER_LOGIC_FUNC", "Common_Battle_Activate", "Common_Kengeki_Activate", "Common_Battle_Activate_PCbot", "GetDist", "f1_local0", "print",
        ];

        private static readonly string[] Numbers = ["0", "1", "2", "3000", "3001", "3000", "5020", "99", "100", "999999", "1000000", "3000.5", "1e3", ".5", "7.", "2147483647", "1E-3", "430000"];

        private static readonly string[] Strings = ["\"a\"", "'b'", "\"表示\"", "'ソ\\n能'", "\"430000_battle\"", "[[表\n]]", "[[a [[b]] c]]", "\"\"", "\"\\\"\"", "'\\\nx'", "'GOAL_430000'"];

        private static readonly string[] Binary = ["+", "-", "*", "/", "^", "..", "==", "~=", "<", "<=", ">", ">=", "and", "or"];

        private readonly StringBuilder Out = new();
        private int Limit;

        private T Pick<T>(T[] from) => from[random.Next(from.Length)];

        private bool Chance(int percent) => random.Next(100) < percent;

        private RandomLua Put(string text)
        {
            var last = Out.Length > 0 ? Out[^1] : ' ';
            // Tokens that would run together otherwise, and now and then a space nobody needs
            if (char.IsLetterOrDigit(last) || last == '_' || last is '.' or '-' or '[' or '=' or '~' or '<' or '>' || Chance(30))
                Out.Append(random.Next(30) switch { 0 => "\r\n", 1 => "\t", 2 => " -- 表 x\n", 3 => Chance(5) ? "--[[ 😀\n ]]" : "--[[ a\n表 ]]", 4 => "　", 5 or 6 => "\n", _ => " " });
            Out.Append(text);
            return this;
        }

        public string Script(int size)
        {
            Limit = random.Next(size);
            while (Out.Length < Limit)
                Statement(0);
            if (Chance(10))
                Last(0);
            return Out.ToString();
        }

        public string Soup(int size)
        {
            string[] odd = ["--", "[[", "]]", "\n", "\r", "\\", "\"", "'", "#", "%", "表", "ソ", "😀", "𠮷", "１", "ﾞ", "　", "\u00A0", "é", "\0", "\u0085", "1e", "+", "...", "..", "~", "=", "0x1", "{", "}", "(", ")", "!", "\uE000", "・"];
            for (var i = random.Next(size); i > 0; i--)
                Out.Append(Chance(50) ? Pick(odd) : Chance(50) ? Pick(Names) : " ");
            return Out.ToString();
        }

        /// <summary>A few tokens or characters lost, doubled, swapped or put in</summary>
        public static string Damage(Random random, string script)
        {
            const string odd = "\n\"'[]-()={},;.:#%@\\表😀ﾞ１e 0\r";
            for (var i = random.Next(1, 4); i > 0 && script.Length > 0; i--)
            {
                var at = random.Next(script.Length);
                if (random.Next(2) == 0)
                {
                    List<LuaToken> tokens;
                    try
                    {
                        tokens = LuaLexer.Tokenize(script, null);
                    }
                    catch (ArgumentOutOfRangeException)
                    {
                        continue;
                    }
                    var a = tokens[random.Next(tokens.Count)];
                    var b = tokens[random.Next(tokens.Count)];
                    script = random.Next(3) switch
                    {
                        0 => script.Remove(a.Start, a.Length),
                        1 => script.Insert(b.Start, a.Text + " "),
                        _ => script.Remove(a.Start, a.Length).Insert(a.Start, b.Text),
                    };
                }
                else if (random.Next(2) == 0)
                    script = script.Remove(at, 1);
                else
                    script = script.Insert(at, odd[random.Next(odd.Length)].ToString());
            }
            // Half a character of two units can't be in a Rust string, nor in a file
            return Encoding.UTF8.GetString(Encoding.UTF8.GetBytes(script));
        }

        private void Name() => Put(Pick(Names));

        private void String() => Put(Chance(3) ? Pick(["\"é\"", "\"😀\"", "'ソ〜'"]) : Pick(Strings));

        private void Statement(int depth)
        {
            var deep = depth > 3 || Out.Length > Limit;
            switch (random.Next(deep ? 9 : 17))
            {
                case 0 or 1:
                    Put("local");
                    Name();
                    if (Chance(90))
                    {
                        Put("=");
                        Expression(depth + 1);
                    }
                    break;
                case 2:
                    Put("local");
                    Name();
                    Put("=");
                    Name();
                    if (Chance(70))
                        Put(":");
                    Put(Pick(Methods));
                    Arguments(depth + 1);
                    break;
                case 3 or 4:
                    Name();
                    Put(":").Put(Pick(Methods));
                    Arguments(depth + 1);
                    break;
                case 5:
                    Put(Pick(Functions));
                    Arguments(depth + 1);
                    break;
                case 6:
                    Target(depth + 1);
                    if (Chance(20))
                    {
                        Put(",");
                        Target(depth + 1);
                    }
                    Put("=");
                    List(depth + 1, 1, 3);
                    break;
                case 7:
                    Name();
                    Put("=").Put(Chance(30) ? "-" : "").Put(Pick(Numbers));
                    break;
                case 8:
                    Put(Pick(Functions)).Put("(");
                    for (var i = random.Next(3, 7); i > 0; i--)
                    {
                        Name();
                        if (i > 1)
                            Put(",");
                    }
                    Put(")");
                    break;
                case 9:
                    Put("Goal").Put(".").Put(Pick(["Activate", "Update"])).Put("=").Put("function");
                    Function(depth);
                    break;
                case 10:
                    Put("function");
                    Name();
                    while (Chance(30))
                    {
                        Put(".");
                        Name();
                    }
                    if (Chance(20))
                    {
                        Put(":");
                        Name();
                    }
                    Function(depth);
                    break;
                case 11:
                    Put("local").Put("function");
                    Name();
                    Function(depth);
                    break;
                case 12:
                    Put("if");
                    Expression(depth + 1);
                    Put("then");
                    Block(depth);
                    while (Chance(40))
                    {
                        Put("elseif");
                        Expression(depth + 1);
                        Put("then");
                        Block(depth);
                    }
                    if (Chance(40))
                    {
                        Put("else");
                        Block(depth);
                    }
                    Put("end");
                    break;
                case 13:
                    Put("while");
                    Expression(depth + 1);
                    Put("do");
                    Block(depth);
                    Put("end");
                    break;
                case 14:
                    Put("for");
                    Name();
                    if (Chance(50))
                    {
                        Put("=");
                        List(depth + 1, 2, 3);
                    }
                    else
                    {
                        if (Chance(50))
                        {
                            Put(",");
                            Name();
                        }
                        Put("in");
                        List(depth + 1, 1, 3);
                    }
                    Put("do");
                    Block(depth);
                    Put("end");
                    break;
                case 15:
                    Put("repeat");
                    Block(depth);
                    Put("until");
                    Expression(depth + 1);
                    break;
                case 16:
                    Put("do");
                    Block(depth);
                    Put("end");
                    break;
            }
            // Without it, a '(' on the next line would go on with this statement
            if (Chance(20))
                Put(";");
        }

        private void Last(int depth)
        {
            Put(Pick(["return", "break"]));
            if (Out[^1] == 'n' && Chance(70))
                List(depth + 1, 1, 2);
        }

        private void Block(int depth)
        {
            for (var i = random.Next(4); i > 0; i--)
                Statement(depth + 1);
            if (Chance(20))
                Last(depth + 1);
        }

        private void Function(int depth)
        {
            Put("(");
            var count = random.Next(4);
            for (var i = 0; i < count; i++)
            {
                Name();
                if (i < count - 1)
                    Put(",");
            }
            if (Chance(10))
                Put(count > 0 ? "," : "").Put("...");
            Put(")");
            Block(depth);
            Put("end");
        }

        private void List(int depth, int low, int high)
        {
            for (var i = random.Next(low, high + 1); i > 0; i--)
            {
                Expression(depth);
                if (i > 1)
                    Put(",");
            }
        }

        private void Arguments(int depth)
        {
            if (Chance(5))
            {
                String();
                return;
            }
            Put("(");
            if (Chance(90))
            {
                List(depth, 1, 2);
                if (Chance(60))
                    Put(",").Put(Pick(Numbers));
            }
            Put(")");
        }

        private void Target(int depth)
        {
            Name();
            while (Chance(40))
            {
                if (Chance(50))
                {
                    Put(".");
                    Name();
                }
                else
                {
                    Put("[");
                    Expression(depth + 1);
                    Put("]");
                }
            }
        }

        private void Expression(int depth)
        {
            switch (random.Next(depth > 4 || Out.Length > Limit ? 7 : 13))
            {
                case 0 or 1:
                    Put(Pick(Numbers));
                    break;
                case 2 or 3:
                    Name();
                    break;
                case 4:
                    String();
                    break;
                case 5:
                    Put(Pick(["nil", "true", "false"]));
                    break;
                case 6:
                    Put("-").Put(Pick(Numbers));
                    break;
                case 7:
                    Expression(depth + 1);
                    Put(Pick(Binary));
                    Expression(depth + 1);
                    break;
                case 8:
                    Put(Pick(["not", "-"]));
                    Expression(depth + 1);
                    break;
                case 9:
                    Put("(");
                    Expression(depth + 1);
                    Put(")");
                    break;
                case 10:
                    Name();
                    if (Chance(60))
                        Put(":").Put(Pick(Methods));
                    Arguments(depth + 1);
                    break;
                case 11:
                    Put("{");
                    for (var i = random.Next(4); i > 0; i--)
                    {
                        if (Chance(30))
                        {
                            Put("[");
                            Expression(depth + 1);
                            Put("]").Put("=");
                        }
                        else if (Chance(30))
                        {
                            Name();
                            Put("=");
                        }
                        Expression(depth + 1);
                        Put(Pick([",", ";"]));
                    }
                    Put("}");
                    break;
                case 12:
                    Put("function");
                    Function(depth);
                    break;
            }
        }
    }
}
