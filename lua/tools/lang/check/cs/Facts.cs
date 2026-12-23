using System.Reflection;
using System.Text;
using System.Text.Json;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.LuaEditor;
using StudioCore.Interface;

/// What the C# says, as one text. The Rust in ../rs writes the same.
static class Facts
{
    public static void Setup()
    {
        System.Globalization.CultureInfo.CurrentCulture = System.Globalization.CultureInfo.InvariantCulture;
        Language("English");
        var texts = (Dictionary<string, string>)typeof(LOC).GetField("Localization", BindingFlags.NonPublic | BindingFlags.Static).GetValue(null);
        using var file = JsonDocument.Parse(File.ReadAllText("/home/user/wt/lua-lang/src/Smithbox.Data/Assets/Localization/English/Lua-Editor.json"));
        foreach (var e in file.RootElement.GetProperty("Entries").EnumerateArray())
            texts[e.GetProperty("Key").GetString()] = e.GetProperty("Text").GetString();
    }

    static void Language(string name) => Startup.Current = new Startup { Program_Language = name, SetProgramLanguage = true };

    static readonly Func<string, string> Escape =
        typeof(LuaCompile).GetMethod("EscapeTrailBytes", BindingFlags.NonPublic | BindingFlags.Static).CreateDelegate<Func<string, string>>();

    public static uint H(string s, uint seed = 0)
    {
        var h = 2166136261u ^ seed;
        foreach (var c in s)
            h = (h ^ c) * 16777619u;
        return h ^ (h >> 15);
    }

    public static ulong Hash(StringBuilder s)
    {
        var h = 0xcbf29ce484222325ul;
        foreach (var chunk in s.GetChunks())
            foreach (var c in chunk.Span)
                h = (h ^ c) * 0x100000001b3ul;
        return h;
    }

    public static StringBuilder Of(char mode, string src)
    {
        var o = new StringBuilder();
        switch (mode)
        {
            case 'f': Script(o, src, true); break;
            case 'l': Script(o, src, false); break;
            case 's': Structure(o, src); break;
            case 'b': Bytes(o, src); break;
        }
        return o;
    }

    static string Bits(double v) => BitConverter.DoubleToInt64Bits(v).ToString("x");

    static void Problems(StringBuilder o, string src, List<LuaProblem> problems, Func<List<LuaProblem>> again)
    {
        o.Append("\nP");
        if (problems.Count == 0)
            return;
        Language("Test Language");
        var keys = again();
        Language("English");
        for (var i = 0; i < problems.Count; i++)
        {
            var p = problems[i];
            // Half a character: named whole in Rust
            var odd = keys[i].Message == "LUA_Syntax_Unexpected_Character" && p.Message.Any(char.IsSurrogate);
            o.Append('\n').Append(p.Line).Append(':').Append(p.Column).Append(' ').Append(keys[i].Message).Append(' ').Append(odd ? "odd" : p.Message);
        }
    }

    static void Script(StringBuilder o, string src, bool full)
    {
        List<LuaToken> all;
        var problems = new List<LuaProblem>();
        try
        {
            all = LuaLexer.Tokenize(src, problems, true);
        }
        catch (ArgumentOutOfRangeException)
        {
            o.Append("THROWS");
            return;
        }
        o.Append('T');
        foreach (var t in all)
        {
            o.Append(' ').Append((int)t.Kind).Append(',').Append(t.Start).Append(',').Append(t.Length).Append(',').Append(t.Line).Append(',').Append(t.Column);
            if (full && t.Kind != LuaTokenKind.Error)
                o.Append(',').Append(t.Text);
        }
        Problems(o, src, problems, () => { var l = new List<LuaProblem>(); LuaLexer.Tokenize(src, l, true); return l; });

        var parse = LuaParser.Parse(src);
        var tk = parse.Tokens;
        o.Append("\nT2 ").Append(tk.Count).Append(' ').Append(tk.SequenceEqual(all.Where(t => t.Kind != LuaTokenKind.Comment)));
        Problems(o, src, parse.Problems, () => LuaParser.Parse(src).Problems);
        o.Append("\nG ").AppendJoin(' ', parse.Globals);
        o.Append("\nD");
        foreach (var d in parse.Definitions)
            o.Append(' ').Append(d.Name ?? "?").Append(':').Append(d.Line).Append(':').Append(d.Column).Append(d.IsFunction ? 'f' : 'v').Append(d.IsTopLevel ? 't' : 'n');
        o.Append("\nS");
        foreach (var (a, b) in parse.TopLevelStatements)
            o.Append(' ').Append(a).Append('-').Append(b);
        o.Append("\nL ").AppendJoin(' ', parse.TopLevelLocals.Order(StringComparer.Ordinal));
        if (parse.Tree != null)
        {
            o.Append("\nX ");
            Block(o, parse.Tree, src, tk, full);
        }
        var names = LuaNames.Apply(src);
        o.Append("\nN ").Append(names == src ? "=" : names);
        if (!full)
            return;

        try { o.Append("\nN2 ").Append(LuaNames.Apply(names)); }
        catch (ArgumentOutOfRangeException) { o.Append("throws"); }

        if (parse.Tree != null)
        {
            var functions = new Dictionary<string, LuaFunctionExpr>();
            parse.Tree.AddGlobalFunctions(functions);
            o.Append("\nF");
            foreach (var (n, f) in functions)
                o.Append(' ').Append(n).Append(':').Append(f.First);
        }
        o.Append("\nR");
        foreach (var r in LuaScriptStructure.Registrations(parse))
            o.Append(' ').Append(r.Constant).Append(':').Append(r.NameToken);
        o.Append("\nC");
        foreach (var c in LuaScriptStructure.ListConstants(parse))
            o.Append(' ').Append(c.Name).Append(':').Append(Bits(c.Value)).Append(':').Append(c.FirstLine).Append(':').Append(c.LastLine);
        var some = tk.Where(t => t.Kind == LuaTokenKind.Name).Select(t => t.Text).Distinct().ToList();
        o.Append("\nO ");
        if (parse.Definitions.Any(d => d.IsFunction && d.Name == null))
        {
            try { LuaScriptStructure.DefinedFunctions(parse); o.Append("odd"); }
            catch (NullReferenceException) { o.Append("throws"); }
        }
        else
        {
            var defined = LuaScriptStructure.DefinedFunctions(parse);
            o.AppendJoin(' ', defined.Order(StringComparer.Ordinal)).Append(' ');
            foreach (var n in some.Take(40))
            {
                var shorter = n.EndsWith("_Activate", StringComparison.Ordinal) ? n[..^9] : "-";
                o.Append(LuaScriptStructure.OwnsGoal(new LUAINFO.Goal(1, n, false, false, null), defined) ? '1' : '0');
                o.Append(LuaScriptStructure.OwnsGoal(new LUAINFO.Goal(1, shorter, false, false, null), defined) ? '1' : '0');
                o.Append(LuaScriptStructure.OwnsGoal(new LUAINFO.Goal(1, "-", false, false, n), defined) ? '1' : '0');
            }
        }
        var refs = LuaReferences.Read(parse);
        foreach (var list in new[] { refs.SpEffects, refs.Animations })
        {
            o.Append("\nU");
            foreach (var r in list)
            {
                o.Append(' ').Append(r.Id);
                foreach (var u in r.Uses)
                    o.Append(',').Append(u.Call).Append('@').Append(u.Line);
            }
        }

        var renames = new Dictionary<string, string>();
        foreach (var n in some)
            if (H(n) % 5 is var h && h < 2)
                renames[n] = h == 0 ? n + "_" + H(n) % 100 : H(n) % 25 == 1 ? "" : "Ｘ" + n;
        o.Append("\nM ").Append(LuaScriptStructure.RenameScript(src, parse, s => (H(s) % 4) switch { 0 => s, 1 => s + s, 2 => "\"", _ => "" }, renames));
        Lines(o, src);

        o.Append("\nE ");
        var bad = LuaLexer.FindUnencodable(src);
        if (bad is { } b2)
            o.Append(b2.Line).Append(':').Append(b2.Column).Append(':').Append(char.IsSurrogate(b2.Char) ? "odd" : b2.Char.ToString());
        try
        {
            var escaped = Escape(src);
            o.Append("\nB ").Append(escaped);
            if (bad == null)
                o.Append('\n').Append(Convert.ToHexString(LuaLexer.ShiftJis.GetBytes(escaped)));
        }
        catch (EncoderFallbackException) { o.Append("\nB throws"); }
        o.Append("\nJ ").Append(LuaLexer.ShiftJis.GetString(Encoding.UTF8.GetBytes(src)));
        o.Append("\nI ").Append(LuaDecompile.IsIncomplete(src) ? 1 : 0).Append(LuaDecompile.IsBytecode(Encoding.UTF8.GetBytes(src)) ? 1 : 0);
        foreach (var t in tk.Take(60))
            if (t.Kind != LuaTokenKind.Error)
                o.Append(LuaScriptStructure.IsIdentifier(t.Text) ? 1 : 0).Append(LuaScriptStructure.IsIdentifier(t.Text + "\n") ? 1 : 0);
    }

    static void Lines(StringBuilder o, string src)
    {
        var h = H(src, 77);
        string[] texts = ["L", "", "a\nb", "c\r", "表"];
        var added = new List<(int, string)>();
        for (var i = 0u; i < h % 5; i++)
            added.Add((H(src, 100 + i) % 9 == 8 ? int.MaxValue : (int)(H(src, 200 + i) % 12), texts[H(src, 300 + i) % 5]));
        var removed = new List<(int, int)>();
        for (var i = 0u; i < h / 5 % 5; i++)
            removed.Add(((int)(H(src, 400 + i) % 10), (int)(H(src, 500 + i) % 12)));
        o.Append("\nI+ ").Append(LuaScriptStructure.InsertLines(src, added));
        o.Append("\nI- ").Append(LuaScriptStructure.RemoveLines(src, removed));
    }

    static void Node(StringBuilder o, LuaNode n, string src, List<LuaToken> t, bool full)
    {
        o.Append(n.First).Append('-').Append(n.Last).Append(' ');
        if (!full)
            return;
        o.Append('<').Append(n.SourceOf(src, t)).Append('>');
        if (n is LuaBlock)
            return;
        foreach (var c in n.Calls())
            o.Append(c.First).Append('.').Append(c.Last).Append(' ');
        if (n is LuaExpr e && e.AsNumber() is { } v)
            o.Append('#').Append(Bits(v));
        if (n is LuaStat s)
            foreach (var b in LuaSyntaxExtensions.ChildBlocks(s))
                o.Append('/').Append(b.First).Append('.').Append(b.Last);
    }

    static void Block(StringBuilder o, LuaBlock b, string src, List<LuaToken> t, bool full)
    {
        o.Append('{');
        Node(o, b, src, t, full);
        if (full)
            foreach (var s in b.AllStatements())
                o.Append(s.First).Append('.').Append(s.Last).Append(' ');
        void Many(string what, IEnumerable<LuaExpr> list)
        {
            o.Append(what).Append('[');
            foreach (var e in list)
                Expr(o, e, src, t, full);
            o.Append(']');
        }
        foreach (var s in b.Stats)
        {
            o.Append(';');
            Node(o, s, src, t, full);
            switch (s)
            {
                case LuaIfStat i:
                    o.Append("if");
                    foreach (var (c, body) in i.Clauses)
                    {
                        Expr(o, c, src, t, full);
                        Block(o, body, src, t, full);
                    }
                    if (i.Else != null)
                    {
                        o.Append("else");
                        Block(o, i.Else, src, t, full);
                    }
                    break;
                case LuaAssignStat a: Many("to", a.Targets); Many("is", a.Values); break;
                case LuaLocalStat l: o.Append("local ").AppendJoin(',', l.Names); Many("is", l.Values); break;
                case LuaCallStat c: o.Append("call"); Expr(o, c.Call, src, t, full); break;
                case LuaFunctionStat f: o.Append(f.IsLocal ? "local function " : "function ").Append(f.Name); Expr(o, f.Function, src, t, full); break;
                case LuaReturnStat r: Many("return", r.Values); break;
                case LuaLoopStat l: o.Append(l.Keyword); Block(o, l.Body, src, t, full); break;
                case LuaBreakStat: o.Append("break"); break;
            }
        }
        o.Append('}');
    }

    static void Expr(StringBuilder o, LuaExpr e, string src, List<LuaToken> t, bool full)
    {
        o.Append('(');
        Node(o, e, src, t, full);
        void Sub(LuaExpr x) => Expr(o, x, src, t, full);
        switch (e)
        {
            case LuaNumberExpr n: o.Append('n').Append(Bits(n.Value)); break;
            case LuaStringExpr: o.Append('s'); break;
            case LuaConstantExpr c: o.Append(c.Keyword); break;
            case LuaNameExpr n: o.Append('$').Append(n.Name); break;
            case LuaFieldExpr f: Sub(f.Object); o.Append('.').Append(f.Name); break;
            case LuaIndexExpr i: Sub(i.Object); o.Append("[]"); Sub(i.Key); break;
            case LuaCallExpr c:
                Sub(c.Callee);
                if (c.Method != null)
                    o.Append(':').Append(c.Method);
                o.Append('!');
                foreach (var a in c.Arguments)
                    Sub(a);
                break;
            case LuaFunctionExpr f:
                o.Append("fn").AppendJoin(',', f.Parameters).Append(f.IsVararg ? "..." : ".");
                Block(o, f.Body, src, t, full);
                break;
            case LuaBinaryExpr b: Sub(b.Left); o.Append(b.Operator); Sub(b.Right); break;
            case LuaUnaryExpr u: o.Append('u').Append(u.Operator); Sub(u.Operand); break;
            case LuaParenExpr p: o.Append('p'); Sub(p.Inner); break;
            case LuaTableExpr x:
                o.Append('t');
                foreach (var f in x.Fields)
                {
                    if (f.Key != null)
                    {
                        o.Append('k');
                        Sub(f.Key);
                    }
                    if (f.Name != null)
                        o.Append('m').Append(f.Name);
                    o.Append('=');
                    Sub(f.Value);
                }
                break;
            default: throw new InvalidDataException();
        }
        o.Append(')');
    }

    static void Structure(StringBuilder o, string src)
    {
        var f = src.Split('\u0001');
        var name = f[0];
        var ids = f[1].Split(',').Select(p => p.Split(':')).Select(p => (int.Parse(p[0]), int.Parse(p[1]))).ToList();
        var value = BitConverter.Int64BitsToDouble((long)ulong.Parse(f[2], System.Globalization.NumberStyles.HexNumber));
        var constants = new Dictionary<string, string>();
        foreach (var p in f[3].Split('\u0003', StringSplitOptions.RemoveEmptyEntries))
            constants.Add(p.Split('\u0002')[0], p.Split('\u0002')[1]);
        var functions = f[4].Split('\u0002').ToHashSet();
        foreach (var (a, b) in ids)
            o.Append('\n').Append(LuaScriptStructure.RenameId(name, a, b)).Append(LuaScriptStructure.ContainsId(name, a) ? 1 : 0);
        o.Append('\n').Append(LuaScriptStructure.RenameIds(name, ids));
        o.Append('\n').Append(LuaScriptStructure.CopyConstantName(name, ids, value));
        o.Append('\n').Append(LuaScriptStructure.CopyRegistrationName(name, ids, constants));
        o.Append('\n').Append(LuaScriptStructure.OwnsGoal(new LUAINFO.Goal(1, name, false, false, f[5] == "\u0004" ? null : f[5]), functions) ? 1 : 0);
        o.Append(LuaScriptStructure.IsIdentifier(name) ? 1 : 0);
        // The templates take a checked name in the application, so a line end in it is no case
        if (!name.Contains("\r\n"))
        {
        for (var i = 0; i < 4; i++)
            o.Append('\n').Append(LuaScriptStructure.BattleTemplate(name, i % 2 == 1, i / 2 == 1));
        o.Append('\n').Append(LuaScriptStructure.LogicTemplate(name)).Append('\n').Append(LuaScriptStructure.LogicTemplate(name, true));
        }
        Lines(o, src);
    }

    static void Bytes(StringBuilder o, string src)
    {
        var text = LuaLexer.ShiftJis.GetString(Convert.FromHexString(src));
        o.Append(text).Append('\n').Append(LuaLexer.FindUnencodable(text) == null).Append('\n').Append(Convert.ToHexString(LuaLexer.ShiftJis.GetBytes(text)));
    }
}
