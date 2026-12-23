using System.Text;

/// My own scripts. Names, layouts and mutations are picked to reach what a few fixed word lists don't.
sealed class Gen(int seed)
{
    readonly Random R = new(seed);
    readonly StringBuilder O = new();
    int Budget;
    string Glue = " ";
    string[] Vocabulary;

    public static readonly string[] Tokens =
    [
        "a", "b", "Goal", "1", "\"s\"", "function", "end", "local", "if", "then", "else", "elseif", "while", "do", "for", "in", "repeat", "until", "return", "break",
        "nil", "not", "and", "-", "..", "^", "=", "==", "(", ")", "{", "}", "[", "]", ",", ";", ".", ":", "...",
    ];

    // Letters of many scripts, with and without case, and digits that aren't ASCII
    static readonly char[] Letters = Enumerable.Range(0x80, 0xFFFF - 0x80).Select(i => (char)i).Where(char.IsLetterOrDigit).ToArray();
    static readonly char[] Cased = Letters.Where(c => char.IsLower(c) || char.IsUpper(c) || char.ToUpperInvariant(c) != c || char.ToLowerInvariant(c) != c).ToArray();
    static readonly char[] Digits = Letters.Where(char.IsDigit).ToArray();
    static readonly Lazy<char[]> Stored = new(() => Letters.Where(LuaFacts.Encodable).ToArray());
    static readonly char[] Spaces = Enumerable.Range(0, 0xFFFF).Select(i => (char)i).Where(char.IsWhiteSpace).ToArray();

    T Pick<T>(params T[] from) => from[R.Next(from.Length)];
    bool P(int percent) => R.Next(100) < percent;

    string AnyName()
    {
        switch (R.Next(10))
        {
            case 0: return "f" + R.Next(4) + "_local" + R.Next(6);
            case 1: return "f" + R.Next(4) + "_arg" + R.Next(5);
            case 2: return Pick("Goal", "goal", "ai", "self", "arg", "TARGET_ENE_0", "TARGET_SELF", "SetCoolTime", "RegisterTableGoal", "REGISTER_GOAL", "REGISTER_LOGIC_FUNC", "Common_Battle_Activate");
            case 3:
            {
                var s = new StringBuilder();
                for (var i = R.Next(1, 6); i > 0; i--)
                    s.Append(P(50) ? Pick('a', 'Z', '_', 'q', 'R') : P(50) ? Pick(Cased) : Pick(Letters));
                return char.IsDigit(s[0]) ? "_" + s : s.ToString();
            }
            default: return Vocabulary[R.Next(Vocabulary.Length)];
        }
    }

    string AnyNumber() => R.Next(9) switch
    {
        0 => R.Next(10).ToString(),
        1 => R.Next(100000).ToString(),
        2 => "3000",
        3 => (R.NextDouble() * Math.Pow(10, R.Next(-20, 20))).ToString("R", System.Globalization.CultureInfo.InvariantCulture).Replace("-", R.Next(2) == 0 ? "-" : "-").TrimStart('-'),
        4 => "." + R.Next(1000),
        5 => R.Next(1000) + ".",
        6 => R.Next(10) + Pick("e", "E") + Pick("", "+", "-") + R.Next(400),
        7 => "0" + R.Next(100),
        _ => new string('0', R.Next(3)) + R.NextInt64() + Pick("", ".5", "e2", "e-3"),
    };

    string AnyString()
    {
        var q = Pick("\"", "'");
        if (P(20))
        {
            var inner = Pick("", "a", "]", "[", "a\nb", "[[x]]", "\r\n", "表\n", "--", "]a]", "\\", "'\"");
            return "[[" + inner + "]]";
        }
        var s = new StringBuilder(q);
        for (var i = R.Next(5); i > 0; i--)
            s.Append(Pick("a", "\\n", "\\\\", "\\" + q, "\\\n", "\\\r\n", "表", "ソ", "－", "ｱ", "--", "[[", "]]", q == "\"" ? "'" : "\"", "430000", "_Activate", "\\0", "\t", "é", "😀", "\\表", "\\😀"));
        return s.Append(q).ToString();
    }

    void T(string s)
    {
        if (O.Length > 0)
        {
            var a = O[^1];
            var b = s[0];
            bool word(char c) => char.IsLetterOrDigit(c) || c == '_';
            var needs = word(a) && (word(b) || b == '.') || a == '-' && b == '-' || a == '[' && b == '[' || a == '.' && (b == '.' || word(b)) || (a is '=' or '<' or '>' or '~') && b == '=' || (a is 'e' or 'E') && b is '-' or '+' || b == '[' && a == '[' || a == ']' && b == ']' && P(50);
            if (needs || P(Glue == " " ? 60 : 15))
                O.Append(P(80) ? Glue : R.Next(12) switch
                {
                    0 => "\n", 1 => "\r\n", 2 => "\r", 3 => "--c\n", 4 => "--[[c]]", 5 => "--[[\n[[c]]\n]]", 6 => "--[c\n", 7 => "--[=[c\n", 8 => "\t \v\f", 9 => Pick(Spaces).ToString(), 10 => "\n\n\n", _ => "--表😀\n",
                });
        }
        O.Append(s);
        Budget--;
    }

    public string Script(int budget)
    {
        O.Clear();
        Budget = budget;
        Glue = Pick(" ", " ", "\n", "", "\r\n");
        Vocabulary = Enumerable.Range(0, R.Next(2, 9)).Select(_ => Pick("a", "b", "c", "x1", "_", "__", "GOAL_A", "ToString", "e", "E", "f1", "f1_", "表示", "ｱｲ", "Ａ", "local_", "e1")).ToArray();
        while (Budget > 0)
            Stat(0);
        if (P(15))
            Last();
        return O.ToString();
    }

    void Last()
    {
        T(Pick("return", "break"));
        if (O[^1] == 'n' && P(60))
            Exprs(1, 3, 1);
        if (P(40))
            T(";");
    }

    void Body(int d)
    {
        for (var i = R.Next(d > 6 || Budget < 0 ? 2 : 4); i > 0; i--)
            Stat(d + 1);
        if (P(20))
            Last();
    }

    void Params()
    {
        T("(");
        var n = R.Next(4);
        for (var i = 0; i < n; i++)
        {
            T(AnyName());
            if (i < n - 1)
                T(",");
        }
        if (P(15))
        {
            if (n > 0)
                T(",");
            T("...");
        }
        T(")");
    }

    void Function(int d)
    {
        Params();
        Body(d);
        T("end");
    }

    void Stat(int d)
    {
        switch (R.Next(Budget < 0 || d > 8 ? 6 : 20))
        {
            case 0 or 1: Suffixed(d + 1, true); break;
            case 2: T("local"); T(AnyName()); while (P(25)) { T(","); T(AnyName()); } if (P(80)) { T("="); Exprs(1, 3, d + 1); } break;
            case 3 or 4: Suffixed(d + 1, false); while (P(15)) { T(","); Suffixed(d + 1, false); } T("="); Exprs(1, P(80) ? 1 : 3, d + 1); break;
            case 5: T(AnyName()); T("="); if (P(30)) T("-"); T(AnyNumber()); break;
            case 6: T("if"); Expr(d + 1); T("then"); Body(d); while (P(35)) { T("elseif"); Expr(d + 1); T("then"); Body(d); } if (P(35)) { T("else"); Body(d); } T("end"); break;
            case 7: T("while"); Expr(d + 1); T("do"); Body(d); T("end"); break;
            case 8: T("do"); Body(d); T("end"); break;
            case 9: T("repeat"); Body(d); T("until"); Expr(d + 1); break;
            case 10: T("for"); T(AnyName()); T("="); Exprs(2, 3, d + 1); T("do"); Body(d); T("end"); break;
            case 11: T("for"); T(AnyName()); while (P(40)) { T(","); T(AnyName()); } T("in"); Exprs(1, 3, d + 1); T("do"); Body(d); T("end"); break;
            case 12 or 13: T("function"); T(AnyName()); while (P(25)) { T("."); T(AnyName()); } if (P(15)) { T(":"); T(AnyName()); } Function(d); break;
            case 14: T("local"); T("function"); T(AnyName()); Function(d); break;
            case 15 or 16: Suffixed(d + 1, false); T("="); T("function"); Function(d); break;
            case 17: T("Goal"); T("."); T(Pick("Activate", "Update", "X")); T("="); T("function"); Function(d); break;
            case 18: Decompiled(d); break;
            case 19: Registration(d); break;
        }
        if (P(12))
            T(";");
    }

    /// local fN_localK = <something with a readable name>
    public void Decompiled(int d)
    {
        string N() => "f" + R.Next(3) + (P(80) ? "_local" : "_arg") + R.Next(7);
        switch (R.Next(6))
        {
            case 0:
                T(Pick("Common_Battle_Activate", "Common_Kengeki_Activate", "Common_Battle_Activate_X", "Common_Battle_Activat")); T("(");
                for (var i = R.Next(4, 8); i > 0; i--) { if (P(4)) T(AnyNumber()); else T(P(70) ? N() : AnyName()); if (i > 1) T(","); }
                T(")");
                break;
            case 1: T(N()); T(":"); T(Pick("AddSubGoal", "GetParam", "GetLife", "Turn", "GetDist")); T("("); T(")"); break;
            default:
                T("local"); T(P(90) ? N() : AnyName());
                if (P(8)) { T(","); T(N()); }
                T("=");
                if (P(60)) { T(P(50) ? N() : AnyName()); T(":"); }
                T(MethodName());
                T("(");
                if (P(80)) { T(Pick("TARGET_ENE_0", "TARGET_SELF", "TARGET_ENE_0", N(), AnyName(), AnyNumber())); if (P(50)) { T(","); T(AnyNumber()); } }
                T(")");
                break;
        }
    }

    public string MethodName()
    {
        if (P(35))
            return Pick("GetDist", "GetRandam_Int", "GetRandam_Float", "GetParam", "GetNumber", "GetSpecialEffectActivateInterruptId", "Get", "Getx", "GET_X", "Get_", "GetGet", "get", "GetEnd", "GetIf", "IF", "End", "THEN_", "_not", "local_", "f1_local0", "f0_arg1", "_", "___", "_9", "Get9", "Get_9a");
        var s = new StringBuilder(P(50) ? "Get" : "");
        for (var i = R.Next(1, 7); i > 0; i--)
            s.Append(R.Next(6) switch { 0 => "_", 1 => (char)R.Next('a', 'z' + 1), 2 => (char)R.Next('A', 'Z' + 1), 3 => Pick(Cased), 4 => Pick("TARGET", "Dist", "id", "9"), _ => Pick(Letters) });
        return s.Length == 0 || char.IsDigit(s[0]) ? "x" + s : s.ToString();
    }

    void Registration(int d)
    {
        T(Pick("RegisterTableGoal", "REGISTER_GOAL", "REGISTER_LOGIC_FUNC", "REGISTER_LOGIC_FUNC"));
        if (P(5)) { T(":"); T("x"); }
        T("(");
        for (var i = R.Next(5); i > 0; i--)
        {
            if (P(70)) T(P(50) ? "GOAL_" + R.Next(9) : AnyString()); else Expr(d + 6);
            if (i > 1) T(",");
        }
        T(")");
    }

    /// References with constants, shadowing and bodies in all places
    public string References(int budget)
    {
        O.Clear();
        Budget = budget;
        Glue = Pick(" ", " ", "\n");
        Vocabulary = ["anim", "se", "anim2", "z"];
        void Call()
        {
            string Id() => R.Next(9) switch { 0 => "-3000", 1 => Pick("anim", "se", "anim2", "z"), 2 => "99", 3 => "100", 4 => "999999", 5 => "1e6", 6 => Pick("2147483646", "2147483647", "2147483648", "0", "-1", "3000.5", "0.0"), _ => Pick("3000", "3001", "5020") };
            switch (R.Next(9))
            {
                case 0: O.Append($"SetCoolTime(ai, goal, {Id()}, 1) "); break;
                case 1: O.Append($"x.SetCoolTime(ai, goal, {Id()}) "); break;
                case 2: O.Append($"ai:HasSpecialEffectId(T, {Id()}) "); break;
                case 3: O.Append($"ai:GetSpecialEffectActivateInterruptId({Id()}) "); break;
                case 4: O.Append($"ai:{Pick("AddObserveSpecialEffectAttribute", "DeleteObserveSpecialEffectAttribute", "HasSpecialEffectID")}({Id()}, {Id()}) "); break;
                case 5: O.Append($"SetCoolTime(ai) ai:AddSubGoal(1, 2) ai:HasSpecialEffectId() "); break;
                default: O.Append($"goal:{Pick("AddSubGoal", "AddTopGoal", "AddSubGoal_Front")}({Pick("GOAL_X", "GOAL_Y", "x.y", "5", "f(goal:AddSubGoal(G, 1, 3000))")}, 5, {Id()}) "); break;
            }
        }
        void Many(int d)
        {
            for (var i = R.Next(d == 0 ? 30 : 9); i > 0 && O.Length < budget; i--)
            {
                if (P(15)) O.Append('\n');
                if (d > 5) { Call(); continue; }
                switch (R.Next(19))
                {
                    case 0: O.Append($"local {Pick("anim", "se", "anim2", "z")} = {Pick("3000", "3001", "-5", "5020", "nil", "- -3000", "(3000)", "f()", "3e3")} "); break;
                    case 1: O.Append($"local anim, se, anim = {Pick("3000", "3000, 5020", "1, 2, 3")} "); break;
                    case 2: O.Append($"{Pick("anim", "se", "anim2")}{Pick("", "", ", z", ".x", "[1]")} = {Pick("1", "anim", "1, 2")} "); break;
                    case 3: O.Append("function f() "); Many(d + 1); O.Append("end "); break;
                    case 4: O.Append("local function f() "); Many(d + 1); O.Append("end "); break;
                    case 5: O.Append("local q, r = function() "); Many(d + 1); O.Append("end, function() "); Many(d + 1); O.Append("end "); break;
                    case 6: O.Append("x.y = function() "); Many(d + 1); O.Append("end "); break;
                    case 7: O.Append("each(1, function() "); Many(d + 1); O.Append("end) "); break;
                    case 8: O.Append("t = { function() "); Many(d + 1); O.Append("end } "); break;
                    case 9: O.Append("if ai:HasSpecialEffectId(T, 5020) then "); Many(d + 1); O.Append("elseif goal:AddSubGoal(G, 1, anim) then "); Many(d + 1); O.Append("else "); Many(d + 1); O.Append("end "); break;
                    case 10: O.Append("while ai:HasSpecialEffectId(T, 1) do "); Many(d + 1); O.Append("end "); break;
                    case 11: O.Append("do "); Many(d + 1); O.Append("end "); break;
                    case 12: O.Append("x = -(goal:AddSubGoal(G, 1, 3000)) .. { [goal:AddSubGoal(H, 1, 3000)] = goal:AddSubGoal(I, 1, 3000) } "); break;
                    default: Call(); break;
                }
            }
        }
        Many(0);
        return O.ToString();
    }

    public string Names(int statements)
    {
        O.Clear();
        Budget = 100000;
        Glue = Pick(" ", " ", "\n");
        // Names that the new ones have to keep clear of
        Vocabulary = ["targetDist", "targetDist2", "dist", "randInt", "randInt2", "actWeights", "actFuncs2", "param1", "value", "goal", "ai2", "self", "end_"];
        for (var i = 0; i < statements; i++)
        {
            if (P(60))
            {
                T(P(50) ? "Goal" : AnyName()); T("."); T("X"); T("="); T("function"); T("(");
                for (var k = R.Next(5); k > 0; k--) { T("f" + R.Next(3) + "_arg" + (P(80) ? R.Next(4).ToString() : "1" + R.Next(3))); if (k > 1) T(","); }
                T(")");
                for (var k = R.Next(9); k > 0; k--) if (P(70)) Decompiled(0); else Stat(7);
                T("end");
            }
            else if (P(70))
                Decompiled(0);
            else
                Stat(6);
        }
        return O.ToString();
    }

    /// Anything inside anything, to a depth
    public string Nested(int depth)
    {
        O.Clear();
        Budget = 0;
        Glue = Pick(" ", " ", "\n");
        Vocabulary = ["a", "b", "c"];
        NestedStat(depth);
        return O.ToString();
    }

    void NestedStat(int d)
    {
        if (P(10)) Stat(20);
        if (d <= 0) { Stat(20); return; }
        switch (R.Next(15))
        {
            case 0: T("if"); T("a"); T("then"); NestedStat(d - 1); if (P(50)) { T("else"); T("b"); T("("); T(")"); } T("end"); break;
            case 1: T("if"); NestedExpr(d - 1); T("then"); T("end"); break;
            case 2: T("while"); NestedExpr(d - 1); T("do"); T("end"); break;
            case 3: T("while"); T("a"); T("do"); NestedStat(d - 1); T("end"); break;
            case 4: T("repeat"); NestedStat(d - 1); T("until"); T("a"); break;
            case 5: T("repeat"); T("until"); NestedExpr(d - 1); break;
            case 6: T("for"); T("a"); T("="); T("1"); T(","); NestedExpr(d - 1); T("do"); T("end"); break;
            case 7: T("for"); T("a"); T(","); T("b"); T("in"); T("c"); T("do"); NestedStat(d - 1); T("end"); break;
            case 8: T("function"); T("a"); T(":"); T("b"); T("("); T(")"); NestedStat(d - 1); T("end"); break;
            case 9: T("local"); T("function"); T("a"); T("("); T(")"); NestedStat(d - 1); T("end"); break;
            case 10: T("do"); NestedStat(d - 1); T("end"); break;
            case 11: T("a"); T("."); T("b"); T("="); T("function"); T("("); T(")"); NestedStat(d - 1); T("end"); break;
            case 12: T("a"); T("["); NestedExpr(d - 1); T("]"); T("="); T("1"); break;
            case 13: T("a"); T(":"); T("b"); T("("); NestedExpr(d - 1); T(")"); break;
            default: T("local"); T("a"); T("="); NestedExpr(d - 1); break;
        }
    }

    void NestedExpr(int d)
    {
        if (d <= 0) { T(Pick("a", "1", "nil", "'x'")); return; }
        switch (R.Next(12))
        {
            case 0: T("("); NestedExpr(d - 1); T(")"); break;
            case 1: T("-"); NestedExpr(d - 1); break;
            case 2: T("not"); NestedExpr(d - 1); break;
            case 3: T("a"); T(Pick("..", "^", "+", "and", "==")); NestedExpr(d - 1); break;
            case 4: T("{"); NestedExpr(d - 1); T("}"); break;
            case 5: T("{"); T("["); NestedExpr(d - 1); T("]"); T("="); T("1"); T("}"); break;
            case 6: T("{"); T("a"); T("="); NestedExpr(d - 1); T(";"); T("}"); break;
            case 7: T("a"); T("("); NestedExpr(d - 1); T(")"); break;
            case 8: T("a"); T("{"); NestedExpr(d - 1); T("}"); break;
            case 9: T("a"); T("["); NestedExpr(d - 1); T("]"); break;
            case 10: T("("); T("a"); T(")"); T(":"); T("b"); T("("); T("1"); T(","); NestedExpr(d - 1); T(")"); break;
            default: T("function"); T("("); T(")"); NestedStat(d - 1); T("end"); break;
        }
    }

    void Exprs(int low, int high, int d)
    {
        for (var i = R.Next(low, high + 1); i > 0; i--)
        {
            Expr(d);
            if (i > 1)
                T(",");
        }
    }

    void Suffixed(int d, bool call)
    {
        if (P(12)) { T("("); Expr(d + 1); T(")"); } else T(AnyName());
        for (var i = 0; i < 5 && P(45) || call && i == 0; i++)
            switch (R.Next(call ? 3 : 6))
            {
                case 0: T("("); if (P(70)) Exprs(1, 3, d + 1); T(")"); break;
                case 1: T(":"); T(P(50) ? MethodName() : AnyName()); if (P(60)) { T("("); if (P(80)) Exprs(1, 3, d + 1); T(")"); } else if (P(50)) T(AnyString()); else Table(d); break;
                case 2: if (P(50)) T(AnyString()); else Table(d); break;
                case 3 or 4: T("."); T(AnyName()); break;
                case 5: T("["); Expr(d + 1); T("]"); break;
            }
        // Ends as a call, or most often as something that can be set
        if (call && P(30)) { T("("); T(")"); }
        else if (!call && P(50)) { T("."); T(AnyName()); }
    }

    void Table(int d)
    {
        T("{");
        for (var i = R.Next(d > 6 || Budget < 0 ? 2 : 5); i > 0; i--)
        {
            if (P(25)) { T("["); Expr(d + 1); T("]"); T("="); } else if (P(25)) { T(AnyName()); T("="); }
            Expr(d + 1);
            if (i > 1 || P(30)) T(Pick(",", ";"));
        }
        T("}");
    }

    void Expr(int d)
    {
        switch (R.Next(Budget < 0 || d > 8 ? 4 : 11))
        {
            case 0: T(AnyNumber()); break;
            case 1: T(AnyName()); break;
            case 2: T(AnyString()); break;
            case 3: T(Pick("nil", "true", "false")); break;
            case 4: T(Pick("not", "-")); Expr(d + 1); break;
            case 5 or 6: Expr(d + 1); T(Pick("+", "-", "*", "/", "^", "..", "==", "~=", "<", "<=", ">", ">=", "and", "or")); Expr(d + 1); break;
            case 7: Table(d); break;
            case 8: T("function"); Function(d); break;
            default: Suffixed(d + 1, P(50)); break;
        }
    }

    /// Cut, spliced, doubled, swapped or with characters put in from all of Unicode
    public string Mutate(string s, string other)
    {
        for (var i = R.Next(1, 4); i > 0; i--)
        {
            var a = R.Next(s.Length + 1);
            var b = Math.Min(s.Length, a + R.Next(1, P(50) ? 3 : 40));
            s = R.Next(11) switch
            {
                0 => s[..a],
                1 => s[a..],
                2 => s[..a] + s[b..],
                3 => s[..b] + s[a..],
                4 => s[..a] + other[R.Next(other.Length + 1)..],
                5 => s[..a] + (char)R.Next(1, 128) + s[a..],
                6 => s[..a] + (char)R.Next(1, 128) + s[b..],
                7 => s[..a] + (char)R.Next(1, 0xD800) + s[a..],
                8 => s[..a] + Pick(Tokens) + s[a..],
                9 => s[..a] + Pick("\n", "\\", "\"", "'", "[[", "]]", "--", "--[[", "\\\n", "\r", "\0", "😀", "\uFEFF", "\u0085", "\u2028", "0x", "e", ".", "~", "!") + s[a..],
                _ => s[..a] + new string(s[a..b].Reverse().ToArray()) + s[b..],
            };
        }
        return s;
    }

    public string Case()
    {
        string Bit() => Pick("0", "00", "1", "6130", "430000", "7", "_", "a", "GOAL_", "Battle", "-", "表", "٣", "０", "₁", "ﾞ", "\n", " ", "end", "\U0001D7CE", "2147483647", "-2147483648", "\"", "\r\n");
        string Name() => P(3) ? "" : string.Concat(Enumerable.Range(0, R.Next(1, 7)).Select(_ => Bit()));
        int Id() => Pick(0, 1, 7, 61, 6130, 430000, 613, -1, -6130, int.MaxValue, int.MinValue, R.Next(), R.Next(100), R.Next(10000));
        var name = P(20) ? Pick("end", "end\n", "a_b9", "a_b9\n", "_", "9", "a\nb", "and", "ａ", "é") : Name();
        var constants = new Dictionary<string, string>();
        for (var i = R.Next(5); i > 0; i--)
            constants[R.Next(4) switch { 0 => name, 1 => "GOAL_" + name, 2 => "GOAL_GOAL_" + name, _ => Name() }] = R.Next(3) switch { 0 => "GOAL_" + Name(), 1 => "GOAL_" + Pick(Stored.Value) + Name(), _ => Name() };
        var value = R.Next(8) switch { 0 => double.NaN, 1 => double.PositiveInfinity, 2 => double.NegativeInfinity, 3 => R.NextDouble() * 1e6, 4 => -R.NextDouble() * 1e25, 5 => 9.2233720368547748e18, 6 => BitConverter.Int64BitsToDouble(R.NextInt64(long.MinValue, long.MaxValue)), _ => R.Next() };
        var functions = Enumerable.Range(0, R.Next(4)).Select(_ => R.Next(4) switch { 0 => name, 1 => name + "_Activate", 2 => "_Activate", _ => Name() });
        return string.Join('\u0001', name, string.Join(',', Enumerable.Range(0, R.Next(1, 5)).Select(_ => Id() + ":" + Id())), BitConverter.DoubleToInt64Bits(value).ToString("x"),
            string.Join('\u0003', constants.Select(c => c.Key + "\u0002" + c.Value)), string.Join('\u0002', functions), P(40) ? "\u0004" : P(40) ? name : Name());
    }

    public string RandomBytes()
    {
        var b = new byte[R.Next(1, 40)];
        R.NextBytes(b);
        if (P(50))
            for (var i = 0; i < b.Length; i++)
                b[i] = (byte)Pick(R.Next(0x81, 0xA0), R.Next(0xE0, 0x100), R.Next(0x40, 0x7F), R.Next(0xA0, 0xE0), R.Next(0x80), 0x80, 0xA0, 0xFD, 0x5C, 0xED, 0x87, 0xFA);
        return Convert.ToHexString(b);
    }

    /// Digits and exponents near the limits of what a double and .NET's parser hold
    public string Numbers()
    {
        string D(int n) => string.Concat(Enumerable.Range(0, n).Select(_ => (char)('0' + R.Next(10))));
        var s = new StringBuilder();
        for (var i = 0; i < 20; i++)
        {
            s.Append("a = ").Append(R.Next(14) switch
            {
                0 => "0." + new string('0', R.Next(400)) + D(R.Next(1, 30)),
                1 => D(R.Next(1, 30)) + new string('0', R.Next(400)),
                2 => D(R.Next(1, 25)) + "e" + R.Next(280, 330),
                3 => D(R.Next(1, 25)) + "E-" + R.Next(300, 350),
                4 => "." + D(R.Next(1, 800)),
                5 => D(R.Next(750, 800)) + "e-" + R.Next(400, 1100),
                6 => "0." + new string('0', 9995 + R.Next(20)) + "1e" + (9990 + R.Next(20)),
                7 => D(3) + "e" + D(R.Next(1, 15)),
                8 => D(3) + "e-" + D(R.Next(1, 15)),
                9 => "0e" + D(12),
                10 => "9007199254740993" + Pick("", ".0", ".00000000000000000000000000000001"),
                11 => "1.7976931348623157" + D(4) + "e308",
                12 => "2.4703282292062327" + Pick("", "20882843964341106861825299013071623822127928412503377536351043", "2089") + "e-324",
                _ => Pick("1e", "1e+", "1.e1", "1..2", "1.2e3.4", "1ee1", "1e1e1", "1e1.5", "0x1p3", "1f", "1d", "1L", "1e5_", "1.e", ".1.", "1E+e1", "1e-+1", "1٣", "1.٣", "١", "1e٣", "1,5"),
            }).Append('\n');
        }
        return s.ToString();
    }
}

static class LuaFacts
{
    public static bool Encodable(char c) => StudioCore.Editors.LuaEditor.LuaLexer.FindUnencodable(c.ToString()) == null;
}
