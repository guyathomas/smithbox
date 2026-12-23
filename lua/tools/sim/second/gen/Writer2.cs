using System.Text;
// Scripts from a grammar of their own: everything Lua's syntax allows around the names the simulation looks for
public sealed class Writer2(Random r)
{
    readonly StringBuilder O = new();
    int Budget;
    string W = "act_w", F = "act_f";
    public bool IsLibrary;
    string One(params string[] a) => a[r.Next(a.Length)];
    bool P(int percent) => r.Next(100) < percent;
    string Gap() => r.Next(40) switch { 0 => " --[[ \u6ce8\u610f ]] ", 1 => "\n", 2 => "\r\n\t", 3 => "  ", 4 => " -- note\n", _ => " " };
    void L(string s) { O.Append(s); O.Append((s.StartsWith("ai:") || s.StartsWith("goal:") || s.StartsWith("x = ") || s.StartsWith("local a = ")) && P(12) ? " ;\n" : P(5) ? " " : P(5) ? "\r\n" : "\n"); }

    static readonly string[] Locals = { "a", "b", "c", "dist", "rnd", "tbl", "act_w", "act_f", "x", "TARGET_SELF", "MY_CONST", "up1", "up2", "UP_Three", "self", "ai", "goal", "rate", "\u8ddd\u96e2" };
    string Loc() => One(Locals);
    string Num() => One("0", "1", "2", "3", "4", "100", "3000", "3000.0", "3001", "20000", "999999", "1000000", "99", "99.5", ".5", "5.", "1e1", "1e10", "1e400", "2147483648", "4294967297", "0.1", "0.30000000000000004", "1e-320", "360", "45", "90", "180", "7.5", "12", "- 1", "-1", "-2147483649", "- 0", "(3)", "(-3)", "-(3)", "- - 2");
    string Idx() => One("1", "2", "3", "4", "5", "1", "2", "3", "2.5", "-1", "- 1", "(1)", "1e10", "4294967297", "0", "\"1\"", "x", "MY_CONST", "1 + 1", "KEY_One");
    string Who() => One("TARGET_ENE_0", "TARGET_ENE_0", "TARGET_ENE_0", "TARGET_SELF", "TARGET_SELF", "(TARGET_ENE_0)", "TARGET_LOWHP", "x", "\"TARGET_SELF\"");
    string Dir() => "AI_DIR_TYPE_" + One("F", "B", "L", "R", "FL", "FR", "BL", "BR", "CENTER", "ToF", "f");
    string Obj() => One("ai", "ai", "ai", "ai", "goal", "a.b", "f()", "TARGET_SELF", "SetCoolTime", "REGIST_FUNC");
    string Args(int n, int d) => string.Join(One(", ", ",", " , "), Enumerable.Range(0, n).Select(_ => E(d + 1)));
    string Call(int d) => r.Next(34) switch
    {
        0 or 1 => $"{Obj()}:{One("GetDist", "GetDistXZ", "GetOriginDist", "GetDistY", "GetDistYSigned", "GetToTargetAngle", "GetRelativeAngleFromTarget")}({Who()}{(P(8) ? ", 1" : "")})",
        2 => $"ai:IsInsideTarget({Who()}, {One(Dir(), Dir(), "x", "1")}, {One(Num(), Num(), E(d + 1))}{One("", "", ", 5")})",
        3 => $"ai:IsInsideTargetCustom({Who()}, {Who()}, {Dir()}, {Num()}, {Num()}, {One(Num(), Num(), "x")}{One("", ", 1")})",
        4 => $"ai:IsInsideTargetEx({Who()}, {Who()}, {Dir()}, {Num()}, {One(Num(), "x")})",
        5 => $"ai:GetRandam_{One("Int", "Float")}({Num()}{Gap()}, {One(Num(), Num(), "x")})",
        6 => $"ai:GetHpRate({Who()})",
        7 or 8 => $"ai:HasSpecialEffectId({Who()}, {One(Num(), Num(), "SP_One", "SP_Unknown", "x", "SP_One + 1")})",
        9 => $"ai:GetMapHitRadius({Who()})",
        10 => $"ai:IsTargetGuard({Who()})",
        11 or 12 => $"ai:GetTeamOrder({One("ORDER_TYPE_Role", "ORDER_TYPE_Role", "ORDER_TYPE_CoopNum", "0")})",
        13 => $"ai:GetExcelParam({One("AI_EXCEL_THINK_PARAM_TYPE__", "AI_EXCEL_THINK_PARAM_TYPE__a", "AI_EXCEL_THINK_PARAM_TYPE__eye_dist", "AI_EXCEL_THINK_PARAM_TYPE__ab_cd", "AI_EXCEL_OTHER__a")})",
        14 or 15 => $"ai:GetStringIndexedNumber({One("\"K1\"", "\"K2\"", "'K1'", "KEY_One", " \"K1\"", "x")})",
        16 or 17 => $"SetCoolTime(ai,{Gap()}goal, {One("3000", "3001", "3000.0", "x", "- 1", "3000 + 1")}, {One(Num(), "x", "SEC_Short")}, {E(d + 1)}{One(", 1", "", ", 0, 2")})",
        18 => $"SetCoolTime:odd(ai, goal, 3000, 5, {E(d + 1)})",
        19 => $"SetCoolTime(ai, goal, 3000, 5)",
        20 or 21 or 22 or 23 => $"{One("LibNear", "LibRoom", "LibBoth", "LibSet", "LibKeep", "LibL1", "LibL2", "LibL3", "LibL4", "LibL5", "OwnA", "OwnB", "OwnC", "LibTable", "LibOdd", "LibMutA", "LibMutB")}({One("ai", "ai", "x", W)}{(P(80) ? ", " + E(d + 1) : "")}{(P(50) ? ", " + E(d + 1) : "")})",
        24 => $"ai:{One("IsExistMeshOnLine", "GetExistMeshOnLineDist", "GetExistMeshOnLineDistEx", "GetExistMeshOnLineDistSpecifyAngle", "GetExistMeshOnLineDistSpecifyAngleEx")}({Who()}, {One(Dir(), "90")}, {E(d + 1)}{One("", ", 1", ", AI_DIR_TYPE_F, 1, 0")})",
        25 => $"ai:IsInterupt({One("INTERUPT_Damaged", "INTERUPT_Shoot", "INTERUPT_", "INTERUPT_ActivateSpecialEffect", "OTHER_Damaged", "x", "(INTERUPT_Damaged)")})",
        26 => $"ai:GetSpecialEffectActivateInterruptId({One("5", "14", "2.5", "x", "SP_One", "-1")})",
        27 => $"{One("a.b.c", "f(1)", "(f)", "tbl[1]")}({Args(r.Next(3), d)})",
        28 => $"{One("a.b", "tbl[1]", "x")}:{One("GetDist", "Get", "IsInterupt")}({Args(r.Next(3), d)})",
        29 => $"ai:Get{{{E(d + 1)}}}",
        30 => "ai:Say\"text\"",
        31 => $"{One("self", "Goal", "goal")}.{One("Act1", "Check", "Kengeki_Activate")}({Args(r.Next(3), d)})",
        32 => $"EZ_Rec({Args(3, d)})",
        _ => $"ai:GetNumber({One("0", "1", "2", " 0", "0 ")})",
    };
    public string E(int d = 0)
    {
        if (d > 4 || Budget-- < 0) return One(Num(), Loc(), "nil", "true");
        return r.Next(30) switch
        {
            0 or 1 or 2 or 3 => Num(),
            4 or 5 or 6 => Loc(),
            7 or 8 or 9 or 10 or 11 => Call(d),
            12 or 13 => $"{E(d + 1)}{Gap()}{One("+", "-", "*", "/", "^", "..")}{Gap()}{E(d + 1)}",
            14 or 15 or 16 => $"{E(d + 1)} {One("<", "<=", ">", ">=", "==", "~=")} {E(d + 1)}",
            17 or 18 => $"{E(d + 1)} {One("and", "or")} {E(d + 1)}",
            19 => $"not {E(d + 1)}",
            20 => $"({E(d + 1)})",
            21 => One("nil", "true", "false"),
            22 => $"{One(W, W, "tbl")}[{Idx()}]",
            23 => $"{{{One("", E(d + 1))}{One("", $"{(P(0) ? "" : ", ")}")}}}".Replace("{, }", "{}"),
            24 => $"{{{E(d + 1)}, [{Num()}] = {E(d + 1)}, {E(d + 1)}, y = {E(d + 1)}; y = {E(d + 1)}, [{One("ROLE_None", "KEY_One", "nil", "x", "true")}] = {E(d + 1)},}}",
            25 => $"{One("tbl", "x", "up2", "UP_Three", "ENUM_Kind")}{One(".y", ".KIND", "[1]", $"[{E(d + 1)}]", "[ROLE_None]")}{One("", "", ".y", "[1]", "[2].y")}",
            26 => One("\"s\"", "[[long\nstring]]", "'\\'q\\''", "\"\u5f37\u653b\u6483\""),
            27 => $"function (ai) return {E(d + 1)} end",
            28 => One("ROLE_TYPE_Kankyaku", "ROLE_None", "ROLE_Same", "KEY_One", "SP_One", "GLOBAL_n", "Global", "phase", "TARGET_ENE_0"),
            _ => $"- {E(d + 1)}",
        };
    }
    string Cond(int d = 0) => r.Next(8) switch
    {
        0 => $"{Loc()} {One("<", "<=", ">", ">=", "==", "~=")} {E(1)}",
        1 => $"ai:GetTeamOrder(ORDER_TYPE_Role) {One("==", "~=", "<=")} {One("ROLE_TYPE_Kankyaku", "ROLE_None", "ROLE_Same", "1", "(ROLE_None)")}",
        2 => $"{E(1)} {One("==", "~=")} {One("true", "false", "nil", "1", "ROLE_None")}",
        3 when d < 3 => $"{Cond(d + 1)} {One("and", "or")} {Cond(d + 1)}",
        4 when d < 3 => $"not ({Cond(d + 1)})",
        _ => E(1),
    };
    // (sets) false in functions whose calls plan steps
    void Stat(int d, Action other)
    {
        if (Budget-- < 0) { L($"x = {Num()}"); return; }
        switch (r.Next(26))
        {
            case 0: case 1: L($"local {Loc()} = {E()}"); break;
            case 2: L($"local {Loc()}{(P(40) ? ", " + Loc() : "")} = {E()}{(P(40) ? ", " + E() : "")}{(P(10) ? ", 9" : "")}"); break;
            case 3: L($"{Loc()} = {E()}"); break;
            case 4: L($"{Loc()}, {One(W + $"[{Idx()}]", Loc())} = {E()}{(P(70) ? ", " + E() : "")}"); break;
            case 5 or 6 or 7 when d < 4:
                L($"if {Cond()} then"); Block(d, other);
                for (var i = r.Next(3); i > 0; i--) { L($"elseif {Cond()} then"); Block(d, other); }
                if (P(45)) { L("else"); Block(d, other); }
                L("end"); break;
            case 8 when d < 3 && P(35):
                L(One("while x do", "repeat", "for i = 1, 2 do", "for k, v in t do", "do")); var rep = O.ToString().TrimEnd(' ', '\r', '\n', ';').EndsWith("repeat");
                Block(d, other); L(rep ? "until x" : "end"); break;
            case 9 when P(25): L(One("do return end", $"do return {E()} end", "do return true end")); break;
            case 10: L($"ai:SetStringIndexedNumber({One("\"K1\"", "\"K2\"", "'K1'", "KEY_One")}, {One(Num(), "SEC_Short", "KEY_One", "nil", E())})"); break;
            case 11 when P(20): L($"local function {Loc()}(p) {One("", "return p", "goal:AddSubGoal(GOAL_COMMON_Attack, 1, 3000)")} end"); break;
            case 12 when P(20): L($"function Nested{r.Next(3)}(ai) ai:AddObserveSpecialEffectAttribute({Who()}, {Num()}) end"); break;
            default: other(); break;
        }
    }
    void Block(int d, Action other) { for (var i = r.Next(4); i > 0; i--) Stat(d + 1, other); }
    void Body(int budget, int most, Action other) { Budget = budget; for (var i = r.Next(most) + 1; i > 0; i--) Stat(0, other); }

    void Weigh()
    {
        switch (r.Next(12))
        {
            case 0: L($"{W}[{Idx()}] = SetCoolTime(ai, goal, {One("3000", "3001", "x")}, {Num()}, {One(W + "[" + Idx() + "]", Num())}, 1)"); break;
            case 1: L($"{W}[{Idx()}] = {E()}"); break;
            case 2: L($"{One("LibSet", "LibKeep", "LibOdd", "OwnA", "OwnC", "Common")}({W}, {Idx()}, {One(Num(), E())}, {Num()}{(P(60) ? ", " + E() : "")})"); break;
            case 3: L($"EZOP_SetCoolTime(ai, {One(W, W, W, "tbl")}, {Idx()}, {One(Num(), "x")}, {E(2)})"); break;
            case 4: L($"{W}[{Idx()}], {W}[{Idx()}] = {Num()}, {Num()}"); break;
            case 5: L($"ai:{One("AddObserveSpecialEffectAttribute", "DeleteObserveSpecialEffectAttribute", "HasSpecialEffectId")}({Who()}, {Num()})"); break;
            case 6: L($"{F}[{Idx()}] = {One("REGIST_FUNC(ai, goal, Late)", "5", "REGIST_FUNC:x(ai, goal, OwnAct1)")}"); break;
            default: L($"{W}[{Idx()}] = {Num()}"); break;
        }
    }
    string GoalName() => One("GOAL_COMMON_", "GOAL_COMMON_", "GOAL_COMMON_", "", "GOAL_") + One("Attack", "ComboRepeat", "AttackTunableSpin", "ApproachTarget", "ApproachTarget2", "ApproachSettingDirection", "LeaveTarget", "LeaveTarget_2", "SidewayMove", "FlexibleSidewayMove", "Turn", "Turn_", "Turning", "SpecialTurn", "SpecialTurn2", "Wait", "WaitX", "StepSafety", "StepSafety2", "SpinStep");
    void Step()
    {
        switch (r.Next(13))
        {
            case 0 or 1 or 2 or 3 or 4:
                L($"goal:AddSubGoal({One(GoalName(), GoalName(), GoalName(), "2004", "x", "GOAL_COMMON_Wait .. 1", "(GOAL_COMMON_Wait)")}, {One(Num(), E())}{string.Concat(Enumerable.Range(0, r.Next(8)).Select(_ => ", " + One(Num(), Num(), Who(), E(1))))})"); break;
            case 5: L($"Approach_Act_Flex(ai, goal, {E(1)}, {E(1)}, {E(1)}, {One("0", "50", "100", "49.9", E(1))}, 0{One("", ", 3", ", 3, " + E(1))})"); break;
            case 6: L($"{One("OwnAct1", "OwnAct2", "OwnAct3", "Goal.Act1", "self.Act1", "goal.Act1", "Goal.Nope", "OwnA", "LibNear", "Nope")}(ai, goal)"); break;
            case 7: L($"arr:Add({One("EZ_Rec", "EZ_Kind", "EZ_Sym", "EZ_Late", "EZ_None", "OwnC", "LibTable", "EZ_Dup")}({Args(1 + r.Next(4), 1)}))"); break;
            case 8: L($"goal:ClearSubGoal()"); break;
            case 9: L($"ai:Replaning()"); break;
            case 10: L($"ai:{One("AddObserveSpecialEffectAttribute", "HasSpecialEffectId", "DeleteObserveSpecialEffectAttribute")}({Who()}, {Num()})"); break;
            case 11: L($"{One("goal", "Approach_Act_Flex")}:{One("AddSubGoal", "Do")}({One(GoalName(), "2")}, {Num()}, {Num()}, {Num()}, {Num()}, {Num()}, {Num()}, {Num()}, {Num()})"); break;
            default: L($"return {E()}"); O.Length--; O.Append('\n'); if (true) { var s = O.ToString(); var at = s.LastIndexOf("return ", StringComparison.Ordinal); O.Clear(); O.Append(s, 0, at).Append("do ").Append(s, at, s.Length - at).Append(" end\n"); } break;
        }
    }
    void Fn(string header, Action body) { L(header); body(); L("end"); }
    void ActTable(bool isMethod)
    {
        L($"local {W} = {{}}");
        var names = isMethod ? new[] { "self.Act1", "Goal.Act1", "Goal.Nope", "OwnAct1", "(OwnAct1)", "a.Act1" } : new[] { "OwnAct1", "OwnAct2", "OwnAct3", "Goal.Act1", "Late", "self.Act1" };
        string Reg() => $"REGIST_FUNC(ai, goal, {One(names)}{One("", ", 1")})";
        if (P(30)) L($"local {F} = {{[1] = {Reg()}, [{Idx()}] = {Reg()}, {Reg()}, z = {Reg()}, [3] = 5}}");
        else L($"local {F} = {{}}");
        if (P(50)) L("local dist = ai:GetDist(TARGET_ENE_0)");
        if (P(50)) L("local rnd = ai:GetRandam_Int(1, 100)");
        if (P(40)) L($"ai:SetStringIndexedNumber(\"K1\", {One("2", "SEC_Short", "x", "- 1", "(4)")})");
        Body(120, 9, Weigh);
        for (var i = r.Next(5); i > 0; i--) L($"{F}[{Idx()}] = {Reg()}");
        var after = One("after", "after", "5", F);
        if (P(75)) L($"local after = {One(Reg(), Reg(), "5", "REGIST_FUNC(ai, goal)")}");
        L($"{One("Common_Battle_Activate", "Common_Battle_Activate", "Common_Battle_Activate", "Common_Battle_Activate", "Common_Kengeki_Activate", "Common_Battle_Activate2", P(30) ? "Common_Battle_Activate:x" : "Common_Battle_Activate", P(30) ? "Common_battle" : "Common_Battle_Activate")}(ai, goal, {One(W, W, W, W, W, W, W, W, P(50) ? "tbl" : "(act_w)")}, {F}, {after}{One("", ", {}", ", 1, 2")})");
        if (P(10)) Weigh();
    }
    void Chain()
    {
        L("local w1, w2, w3 = 10, 20, 5"); L($"local w4 = {One(Num(), E())}"); if (P(60)) L($"local roll = ai:GetRandam_Int(0, 100)");
        Body(40, 5, () => { if (P(50)) L($"{One("w1", "w2", "w3", "w4")} = {One(Num(), E())}"); else Step(); });
        var sum = ""; var n = 2 + r.Next(4); var bad = P(12) ? r.Next(n) : -1;
        for (var i = 0; i < n; i++)
        {
            var term = One($"w{i + 1}", $"w{i + 1}", Num().Replace("- - 2", "2"), $"ai:GetNumber({i})", "w1");
            if (term.StartsWith('-')) term = "(" + term + ")";
            sum = i == 0 ? One(term, "(" + term + ")", term) : sum + " + " + term;
            L($"{(i == 0 ? "if" : "elseif")} {(i == bad ? One("x", "(roll)", "roll2") : "roll")} {One("<=", "<=", "<")} {sum} then"); Budget = 10; Block(1, Step);
        }
        if (P(50)) { L("else"); Budget = 10; Block(1, Step); }
        L("end"); if (P(30)) Step();
    }
    public string Script()
    {
        if (P(20)) { W = One("W_TBL", "tbl", "TARGET_SELF"); }
        if (P(10)) F = W;
        if (P(15)) L("\uFEFF".Length > 0 ? "-- \u6575\u306e\u601d\u8003" : "");
        L($"local up1, up2 = {One(Num(), "2.5 - 1", "ROLE_None", "nil", "ai:GetNumber(1)")}, {{y = {Num()}, KIND = 3, {Num()}}}");
        L("local UP_Three = up1 + 1"); if (P(30)) L($"local up1 = {E(3)}"); if (P(30)) L($"up2 = 5");
        var style = r.Next(12);
        void Functions()
        {
            foreach (var n in new[] { "OwnAct1", "OwnAct2", "OwnAct3" }) if (P(75)) { Fn($"{(P(7) ? "local " : "")}function {n}({One("ai, goal", "ai, goal, x", "", "goal, ai")})", () => Body(35, 5, Step)); }
            if (P(50)) Fn("function OwnA(ai, x, y)", () => L(One("return x", "return ai:GetDist(TARGET_ENE_0) < x", "if ai:GetDistY(TARGET_ENE_0) == 0 then return y end", "return OwnB(ai, x)", "x[y] = 5 return x", "act_w[1] = 9", "return ai:HasSpecialEffectId(TARGET_SELF, x)")));
            if (P(50)) Fn("function OwnB(ai, x)", () => L(One("return OwnA(ai, 2)", "return {x, y = x}", "if x then return 1 elseif nil then return 2 else return ai:GetToTargetAngle(TARGET_ENE_0) end", "return SetCoolTime(ai, goal, 3000, 5, x)", "local z = x; return z .. 1")));
            if (P(50)) Fn("function OwnC(tbl, act, w)", () => L(One("tbl[act] = w", "tbl[act] = tbl[1]", "if w then tbl[act], tbl[act + 1] = w, 3 end return tbl", "LibSet(tbl, act, w) return LibSet(tbl, 2, 7)", "return EZ_Rec(1, 2, 3)")));
            if (P(15)) Fn("function OwnAct1(ai, goal)", Step); if (P(12)) Fn($"function {One("Goal.Act1", "Goal.Nope", "Goal:Act1", "Old:Do", "Goal.Table2", "goal.Act1")}(ai, goal)", Step); if (P(6)) Fn($"function {One("Goal.Activate", "Goal.Kengeki_Activate", "My.Battle_Activate", "Goal.Interrupt", "Old_Battle_Activate")}(ai, goal)", () => ActTable(P(50)));
        }
        if (P(60)) Functions();
        if (style < 7)
        {
            for (var n = 1 + r.Next(2); n > 0; n--)
            {
                L($"RegisterTableGoal({One("GOAL_Two_Battle", "GOAL_two_bAttLe_3", "GOAL_Two", "5", "Goal", "x.y")}{One("", ", \"n\"")})");
                if (P(60)) Fn($"Goal.Act1 = function ({One("ai, goal", "")})", () => Body(30, 4, Step));
                if (P(25)) Fn("Goal.Kengeki_Activate = function (self, ai, goal)", () => ActTable(true));
                if (P(25)) Fn($"{One("Goal.Table2 = function (self, ai, goal)", "function Table2(ai, goal)")}", () => ActTable(true));
                if (P(90)) Fn($"Goal.Activate = function ({One("self, ai, goal", "a, ai, goal", "")})", () =>
                {
                    if (P(35)) L($"if {Cond()} then {One("self.Table2(self, ai, goal)", "Goal.Table2(ai)", "Table2(ai, goal)", "a.Table2()", "self:Table2()")} end");
                    if (style < 4) ActTable(true); else if (style == 4) Chain(); else Body(60, 6, Step);
                });
                if (P(75)) Fn($"Goal.{One("Interrupt", "Interupt", "Interrupt")} = function ({One("self, ai, goal", "me, ai")})", () => Interrupt());
            }
        }
        else if (style < 9)
        {
            Fn("function Old_Battle_Activate(ai, goal)", () => { if (style == 7) ActTable(false); else if (P(50)) Chain(); else Body(50, 5, Step); });
            if (P(70)) Fn($"function Old_Battle_{One("Interupt", "Interrupt")}(ai, goal)", Interrupt);
            if (P(20)) Fn("function _Activate(ai, goal)", () => ActTable(false));
        }
        else
        {
            W = "tbl"; var way = r.Next(3);
            void Tactics() { L("local tbl = {}"); Body(110, 9, Weigh); if (P(30)) L("if x then return 5 end"); L(One("return EZOP_MakeActLotTable(tbl)", "return EZOP_MakeActLotTable(tbl)", "do return EZOP_MakeActLotTable(tbl) end", "return tbl")); }
            void Ops() { for (var i = 0; i < 4; i++) { L($"[{Idx()}] = function (ai, goal)"); Body(30, 4, Step); L("end,"); } L($"[2] = 5, {One("", "n = function () end")}"); }
            if (way == 0) { Fn("function Tac(ai, goal)", Tactics); L("TacCtrlFuncArr[MY_ID] = Tac"); }
            else if (way == 1) { Fn("local tac, ops = function (ai, goal)", Tactics); L("TacCtrlFuncArr[5] = tac"); }
            else Fn("TacCtrlFuncArr[5] = function (ai, goal)", Tactics);
            if (P(85)) { L("OpSetArr[5] = {"); Ops(); L("}"); }
            if (P(70)) Fn("function Back(ai, goal)", Interrupt);
            Fn("function Setup(ai)", () => { L($"EZOP_SetUpInterruptFunc(ai, {One("Back", "Back", "tac", "5", "function (ai) return true end")})"); });
        }
        if (P(60)) Functions();
        // Most scripts of the games are longer than what they use of aicommon
        if (P(70)) L("local filler = {" + string.Concat(Enumerable.Repeat("1, two, \"three\", ", 200)) + "}");
        return O.ToString();
    }
    void Interrupt()
    {
        Budget = 40;
        for (var i = 1 + r.Next(5); i > 0; i--)
        {
            switch (r.Next(6))
            {
                case 0: L($"if ai:GetSpecialEffectActivateInterruptId({One("5", "14", "2.5", "x")}) then"); Block(0, Step); L("end"); break;
                case 1 or 2: L($"if {One("", "not ")}ai:IsInterupt(INTERUPT_{One("Damaged", "Shoot", "ActivateSpecialEffect")}){One("", "", " and " + Cond(1))} then"); Block(0, Step); if (P(60)) L("return " + One("true", "true", "false", "nil", "1", E(2))); L("end"); break;
                default: Stat(0, Step); break;
            }
        }
        if (P(30)) L("return " + One("true", "false", E(2)));
    }
    public static string[] Library(Random r)
    {
        var w = new Writer2(r) { Budget = 1000 };
        var one = w.One("return near", "if near then return near end", "local near = near", "return near > 1 and near", "return a or near");
        return [
            $"TARGET_SELF = 0 TARGET_ENE_0 = 1 ROLE_None = -1 ROLE_Same = {w.One("0", "2")} SP_One = 14 MY_CONST = 2 KEY_One = 1 GLOBAL_n = {w.Num()} MY_CONST = {w.One("3", "2.5", "3000")}\nSEC_Short = - 3 NOT_num = \"x\" GOAL_COMMON_Wait = 2000\n" +
            $"function LibNear(ai, near) return ai:GetDist(TARGET_ENE_0) {w.One("<=", "<", "-", "==")} near end\n" +
            $"function LibRoom(ai, a, b) local open = ai:GetExistMeshOnLineDist(TARGET_SELF, AI_DIR_TYPE_F, a * 2) if open >= a then return {w.One("true", "open", "b", "{open, y = b}")} end return ai:GetMapHitRadius(TARGET_SELF) end\n" +
            $"function LibBoth(ai, a, b) {w.One("return LibNear(ai, a) and LibRoom(ai, b)", "if LibNear(ai, a) then return LibNear(ai, b) end", "local v = LibRoom(ai, a, b) v = v + 1 return v", "return not LibNear(ai, a)")} end\n" +
            $"function LibMutA(ai, a) if a == 1 then {one} end return LibMutB(ai, a) end function LibMutB(ai, a) return LibMutA(ai, a) end\n" +
            $"function LibL1(ai, near) {one} end function LibL2(ai, near) return LibL1(ai, near) end function LibL3(ai, near) return LibL2(ai, near) end function LibL4(ai, near) return LibL3(ai, near) end function LibL5(ai, near) return LibL4(ai, near) end\n",
            $"function LibSet(tbl, act, w, otherwise, c) if c == nil or c then tbl[act] = w else tbl[act] = otherwise end {w.One("", "return tbl", "return w", "do return end")} end\n" +
            $"function LibKeep(t, act, w) local old = t[act] {w.One("t[act] = w", "t[act] = old", "if ai:IsTargetGuard(TARGET_ENE_0) then t[act] = w end t[4] = 1", "LibSet(t, act, w) LibSet(t, w, 5)", "t[1], t[2] = w")} end\n" +
            $"function LibTable(ai, a) local t = {{a, {{a}}, y = {{y = a}}}} {w.One("return t", "return t.y", "return t[2][1]", "t.y = 5 return t.y.y", "return t[a]")} end\n" +
            $"function LibOdd(ai, a, b) {w.One("while a do return 5 end", "if a then for i = 1, 2 do end end return b", "if Unknown.x then return 1 end return 2", "if a then if \"s\" then return 1 end end tbl[1] = 5 return b", "return SetCoolTime(ai, goal, 3000, 5, a)")} end\n" +
            $"function EZ_Rec(ai, life, dist) return {{EZOP_OPERATION.{w.One("MOVE_APPROACH", "MOVE_LEAVE", "SIDEWAY_L", "TURN_LEAVE", "WAIT", "WAIT_", "ATTACK")}, life, nil, {{{{1, EZOP_OpEndChk_CloserThan, {{ai, dist}}}}, 5, {{1, EZOP_OpEndChk_{w.One("FartherThan", "CloserThan")}, {{ai, dist + 1}}}}, [1] = {w.One("{1, EZOP_OpEndChk_FartherThan, {1, life}}", "nil", "{}")}}}}} end\n" +
            $"function EZ_Kind(ai, kind, life) return {{kind, life}} end function EZ_Sym(ai) return {{{w.One("KEY_One", "MOVE_LEAVE", "EZOP_OPERATION", "EZOP_OPERATION.MOVE_SIDEWAY.x", "ENUM.TURN")}}} end\n" +
            $"function EZ_Late(ai, life) local t = {{EZOP_OPERATION.WAIT, life}} if ai:IsTargetGuard(TARGET_ENE_0) then return t end return {{[2] = life, [1] = EZOP_OPERATION.WAIT}} end function EZ_None(ai) end\n" +
            $"function EZ_Dup(ai, a) return {{[4] = {{x = {{0, EZOP_OpEndChk_CloserThan, {{0, a}}}}, y = {{0, EZOP_OpEndChk_CloserThan, {{0, 77}}}}}}, EZOP_OPERATION.MOVE_APPROACH, a}} end\n" +
            $"function LibNear(ai) return 5 end\n",
        ];
    }
}
