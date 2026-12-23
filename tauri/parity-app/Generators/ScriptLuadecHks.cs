using System.Globalization;
using System.Text;
using System.Text.Json;
using LuaDecompilerCore;
using LuaDecompilerCore.LanguageDecompilers;
using LuaDecompilerCore.Utilities;

namespace Smithbox.Parity.ScriptLuadecHks;

/// <summary>
/// The Havok Script decompiler: bytecode, and its text and intermediate representation (IR). There is no compiler for Havok
/// Script here and no file of a game, so <see cref="HksCompiler"/> makes the bytecode, from what the decompiler expects.
/// </summary>
public sealed class ScriptLuadecHks : IFixtureGenerator
{
    /// <summary>
    /// The C# decompiler asks for gigabytes of memory for these of the damaged files, which count that many parameters.
    /// </summary>
    private static readonly HashSet<int> LargeDamaged = [217, 1240];

    /// <summary>The scripts whose IR is kept in full. For all of them there is a hash after each pass.</summary>
    private static readonly string[] FullIr = ["update"];

    private const int DamagedCount = 2000;
    private const int RandomCount = 60;

    public string Crate => "sb-lua";

    private sealed record Script(string Name, HksOptions Options, string Source)
    {
        public byte[] Bytecode { get; } =
            HksCompiler.Compile(Source, Options).ToFile(Options.IsDouble, Options.HasDebugInfo);
    }

    public void Generate(Fixtures fixtures)
    {
        // As the application does at its start
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var scripts = Scripts().ToArray();
        fixtures.Json("luadec_hks/scripts.json", scripts.Select(s => Describe(s.Name, s.Source, s.Bytecode)));
        fixtures.Json("luadec_hks/ir.json", scripts.Where(s => FullIr.Contains(s.Name)).ToDictionary(s => s.Name, s =>
            Decompile(Read(s.Bytecode), true).IrResults.ToDictionary(r => r.Pass, r => r.Ir)));
        fixtures.Json("luadec_hks/functions.json", scripts.Where(s => !s.Name.Contains('_')).ToDictionary(s => s.Name, s =>
            Functions(Read(s.Bytecode).MainFunction).Select(FunctionText)));
        var random = new Random(3);
        fixtures.Json("luadec_hks/random.json", Enumerable.Range(0, RandomCount).Select(i =>
        {
            var file = RandomInstructions.File(random, i);
            var result = Decompile(Read(file), true);
            return new
            {
                Bytecode = Shorten(file),
                Result = ResultOf(result),
                IrHash = Hash(string.Concat(result.IrResults.Select(r => $"{r.Pass}\n{r.Ir}\n")))
            };
        }));
        fixtures.Json("luadec_hks/instructions.json", Instructions.All().Select(HashOf).Chunk(16)
            .Select(hashes => string.Join(' ', hashes)));
        fixtures.Json("luadec_hks/damaged.json", Damaged(scripts));
        // The application doesn't look at a file's version before it decompiles it
        var lua50 = JsonDocument.Parse(File.ReadAllText(Path.Join(fixtures.Directory, "luadec_passes", "programs.json")));
        fixtures.Json("luadec_hks/lua50.json", lua50.RootElement.EnumerateArray()
            .Select(p => ResultOf(p.GetProperty("Bytecode").GetBytesFromBase64())));
    }

    // Decompiling

    private static LuaFile Read(byte[] data) => new(new BinaryReaderEx(false, new MemoryStream(data)));

    /// <summary>As HavokScript.Load does it</summary>
    private static DecompilationResult Decompile(LuaFile file, bool dumpIr)
    {
        var options = new DecompilationOptions { CatchPassExceptions = true };
        if (dumpIr)
            options.DumpIrPasses = new HashSet<string> { "all" };
        var main = new LuaDecompilerCore.IR.Function(file.MainFunction.FunctionId);
        return new LuaDecompiler(options).DecompileLuaFunction(new HksDecompiler(), main, file.MainFunction);
    }

    private static object Describe(string name, string source, byte[] bytecode)
    {
        var result = Decompile(Read(bytecode), true);
        return new
        {
            Name = name,
            Source = source,
            Bytecode = Shorten(bytecode),
            Text = result.DecompiledSource?.Replace("\r\n", "\n"),
            Error = ErrorOf(result),
            IrHashes = string.Join(' ', result.IrResults.Select(r => Hash($"{r.Pass}\n{r.Ir}")))
        };
    }

    private static IEnumerable<LuaFile.Function> Functions(LuaFile.Function function) =>
        function.ChildFunctions.SelectMany(Functions).Prepend(function);

    /// <summary>A function on its own. The count of up-values isn't set by the decompiler then.</summary>
    private static string FunctionText(LuaFile.Function function)
    {
        var main = new LuaDecompilerCore.IR.Function(function.FunctionId) { UpValueCount = function.UpValuesCount };
        var result = new LuaDecompiler(new DecompilationOptions { CatchPassExceptions = true })
            .DecompileLuaFunction(new HksDecompiler(), main, function);
        return result.DecompiledSource?.Replace("\r\n", "\n") ?? ErrorOf(result);
    }

    /// <summary>The error message without the stack trace of the exception</summary>
    private static string ErrorOf(DecompilationResult result)
    {
        var trace = result.ErrorMessage?.LastIndexOf("\n\n   at ", StringComparison.Ordinal) ?? -1;
        return trace < 0 ? result.ErrorMessage : result.ErrorMessage[..trace];
    }

    /// <summary>
    /// What comes out of damaged files: "read" if the file can't be read, "text" or "error" with the hash of the text or
    /// message, or "print" for an exception of the printer, which isn't caught. The test damages the same bytes.
    /// </summary>
    private static List<string> Damaged(Script[] scripts)
    {
        var random = new Lcg { State = 1 };
        var results = new List<string>();
        for (var i = 0; i < DamagedCount; i++)
        {
            var data = scripts[random.Below(scripts.Length)].Bytecode.ToArray();
            if (random.Below(40) == 0)
                data = data[..random.Below(data.Length)];
            // Nothing reads the bytes between the header and the main function
            for (var n = random.Below(3); n >= 0 && data.Length > HksFunction.Start; n--)
            {
                var at = HksFunction.Start + random.Below(data.Length - HksFunction.Start);
                data[at] = random.Below(3) == 0 ? (byte)random.Below(256) : (byte)(data[at] ^ 1 << random.Below(8));
            }
            results.Add(LargeDamaged.Contains(i) ? "memory" : ResultOf(data));
        }
        return results;
    }

    private static string ResultOf(byte[] data)
    {
        LuaFile file;
        try
        {
            file = Read(data);
        }
        catch
        {
            return "read";
        }
        try
        {
            return ResultOf(Decompile(file, false));
        }
        catch
        {
            return "print";
        }
    }

    /// <summary>
    /// One hash of the text or message and the IR after each pass, except that the IR of a function without a RETURN at its
    /// end can't be printed.
    /// </summary>
    private static string HashOf(byte[] data)
    {
        var file = Read(data);
        var result = Decompile(file, file.MainFunction.Bytecode[^4] >> 1 == (int)HksOp.Return);
        return Hash(string.Concat(result.IrResults.Select(r => $"{r.Pass}\n{r.Ir}\n").Prepend($"{ResultOf(result)}\n")));
    }

    private static string ResultOf(DecompilationResult result) => result switch
    {
        { DecompiledSource: { } text } => $"text {Hash(text.Replace("\r\n", "\n"))}",
        _ => $"error {Hash(ErrorOf(result))}"
    };

    /// <summary>A file without the bytes between its header and the main function, which are zeros here</summary>
    private static byte[] Shorten(byte[] file) => [.. file[..12], .. file[HksFunction.Start..]];

    /// <summary>A generator of random numbers that the Rust test has as well</summary>
    private struct Lcg
    {
        public uint State;

        public int Below(int count)
        {
            State = State * 1664525 + 1013904223;
            return (int)((ulong)State * (uint)count >> 32);
        }
    }

    /// <summary>FNV-1a</summary>
    private static string Hash(string text)
    {
        var hash = 2166136261;
        foreach (var b in Encoding.UTF8.GetBytes(text))
            hash = (hash ^ b) * 16777619;
        return hash.ToString("x8");
    }

    // Scripts

    private static IEnumerable<Script> Scripts()
    {
        var plain = new HksOptions();
        var debug = new HksOptions { HasDebugInfo = true, GlobalMem = true, LateLoopVariables = true, NilAtStart = true };
        var fast = new HksOptions { R1 = true, IsDouble = true, NilAtStart = true };
        foreach (var (name, source) in Sources)
        {
            yield return new Script(name, plain, source);
            yield return new Script(name + "_debug", debug, source);
            yield return new Script(name + "_fast", fast, source);
        }
        var update = Sources.First(s => s.Name == "update").Source;
        yield return new Script("update_data", debug with { MoreData = true, R1 = true }, update);
        yield return new Script("update_other", plain with { Plain = true, CountsUsedParameters = true }, update);
        var loops = Sources.First(s => s.Name == "loops").Source;
        yield return new Script("loops_locals", new HksOptions { HasDebugInfo = true }, loops);
        // What the C# doesn't know
        yield return new Script("close", new HksOptions { HasClose = true },
            "for i = 1, 3 do local a = i f(function () return a end) end");
        var unknown = new HksOptions { Unknown = true, R1 = true };
        yield return new Script("not_r1", unknown, "local a = g local b = not a");
        yield return new Script("testset", unknown, "local a = g local b = a or 1");
        yield return new Script("eq_bk", unknown, "if 1 == g then f() end");
        yield return new Script("settable_bk", unknown with { Plain = true }, "local a = {} a[1] = 2");
    }

    private static readonly (string Name, string Source)[] Sources =
    [
        ("update", """
            function Move_onActivate()
                SetVariable("MoveSpeedLevel", 0)
                g_stateTime = 0
            end

            function Move_onUpdate(self, dt)
                g_stateTime = g_stateTime + dt
                if env(ENV_IsFalling, 0) == TRUE then
                    act(ACT_ResetFall)
                    ExecEvent("W_FallStart")
                    return
                end
                if env(ENV_Stamina) <= 0 and self.speed > 1.5 then
                    return FALSE
                end
                if not CommonCheck(BLEND_ON, self.hand, TRUE) then
                    self:SetSpeed(self.speed * 0.5, dt)
                end
                return TRUE
            end
            """),
        ("chain", """
            function GetAttackEvent(kind, hand)
                if kind == ATTACK_RIGHT_LIGHT then
                    act(2001, hand)
                    return "W_AttackRightLight1"
                elseif kind == ATTACK_RIGHT_HEAVY then
                    if hand == HAND_BOTH then
                        return "W_AttackBothHeavyStart"
                    else
                        return "W_AttackRightHeavyStart"
                    end
                elseif kind == ATTACK_LEFT_LIGHT or kind == ATTACK_LEFT_HEAVY then
                    act(2002)
                elseif kind == 7 and hand ~= nil and hand ~= 3 then
                    act(2003)
                elseif 8 < kind or not (hand > 2 and kind >= 0) then
                    act(2004, kind, hand)
                elseif kind == true then
                    act(2005)
                elseif kind == "dodge" then
                    act(2006)
                else
                    return
                end
                return INVALID
            end
            """),
        ("locals", """
            local a, b, c = 1, "two", nil
            local d, e, f = false
            local g, h, i
            local j, k = true, false
            local l = a
            local m, n, o = f(), g()
            a, b = b, a
            a.x, b[1], c = b, d, e
            local p, q, r = f(), 5
            print(a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r)
            """),
        ("numbers", """
            x = {0, 1, 0.5, 0.1, -3, 100000, 1e10, 1e16, 1e-5, 1e30, 3.14159, 123456789, 1.0000001}
            y = {-0.25, 2147483648, 65535, 1 / 3, 2 ^ 0.5, 7 % 4}
            """),
        ("operators", """
            function f(a, b, c)
                g(a + b * c, (a + b) * c, a - (b - c), a / b / c, a ^ b ^ c, a % b, -a, #b, not c)
                g(1 + a, 2 - a, 3 * a, 4 / a, 5 % a, 2 ^ a, a + 1, a - 2, a * 3, a / 4, a % 5, a ^ 2)
                g(a .. b, a .. "-" .. b .. 1, (a .. b) .. c, -(a + b), not (a == b), #"text", -a ^ 2)
                x = 0 * a + (b + 0)
                y = 1 / 0 == a
            end
            """),
        ("compare", """
            function f(a, b)
                if a < b then g(1) end
                if a <= b then g(2) end
                if a > b then g(3) end
                if a >= b then g(4) end
                if a == b then g(5) end
                if a ~= b then g(6) end
                if a < 1 then g(7) end
                if a <= 1 then g(8) end
                if a > 1 then g(9) end
                if a >= 1 then g(10) end
                if 1 == a then g(11) end
                if 1 ~= a then g(12) end
                if not (a < b) then g(13) end
                if not (1 <= a) then g(14) end
                if a then g(15) end
                if not a then g(16) end
                if a == nil then g(17) else g(18) end
                if 1 < 2 then g(19) end
            end
            """),
        ("conditions", """
            function f(a, b, c)
                if a and b then g(1) end
                if a or b then g(2) end
                if a and b or c then g(3) end
            end
            function g(a, b, c)
                if (a or b) and c then g(4) else g(5) end
                if not (a and b) then g(6) end
            end
            function h(a, b, c)
                if a and (b or c) and x == 1 then g(7) end
                if (a == 1 or a == 2 or a == 3) and (b < 1 or b > 2) then g(8) end
            end
            function i(a, b, c)
                while a and b < c do
                    a = next(a)
                end
            end
            """),
        ("values", """
            function f(a, b, c)
                local d = a == b
                local e = not (a < 1)
                g(d, e, a == nil, not a)
            end
            function g(a, b, c)
                local h = a and b
                local i = a or 1
                local j = a and b or c
                g(h, i, j)
            end
            function h(a, b, c)
                g(a == 1 and "yes" or "no", a and b ~= c)
                t.x = a or b
                t[a] = a > b and c
                return a ~= nil and b
            end
            """),
        ("tables", """
            idleEvents = {"W_Idle", "W_IdleBattle", [10] = "W_IdleRare"}
            params = {speed = 1.5, hand = HAND_RIGHT, nested = {1, {2, 3}, x = {}}, [5] = 1, [true] = 2, f = g(1)}
            local list = {
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
                31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57
            }
            local calls = {f(), g(1)}
            local all = {...}
            empty = {}
            offsets = {{0.1, 0.2}, {0.3, 0.4, 0.5}}
            """),
        ("loops", """
            function Sum(list, count)
                local sum = 0
                for i = 1, count do
                    sum = sum + list[i]
                end
                return sum
            end
            function Search(list, count)
                for i = count, 1, -1 do
                    if list[i] == nil then
                        break
                    end
                    g(i)
                end
            end
            function Each(list)
                for key, value in pairs(list) do
                    g(key, value)
                end
                for word in words, list do
                    if word == "end" then
                        return word
                    end
                end
            end
            function While(sum)
                while sum > 10 do
                    sum = sum - 1
                    if sum == 20 then
                        break
                    end
                    g(sum)
                end
                while true do
                    if g() then
                        return
                    end
                end
            end
            """),
        ("repeats", """
            function f(sum)
                repeat
                    sum = sum + 1
                    g(sum)
                until sum > 5
            end
            """),
        ("nested", """
            function f(a, n)
                for i = 1, n do
                    for j = i, n, 2 do
                        if a[i][j] == TRUE then
                            act(a, i)
                        elseif i == j then
                            act(0)
                        end
                    end
                end
            end
            function g(a, n)
                for i = 1, n do
                    for k, v in ipairs(a[i]) do
                        while v > 0 do
                            v = v - k
                        end
                        act(k, v)
                    end
                end
                return n
            end
            """),
        ("closures", """
            local count = 0
            local step = 1
            function Increase(by)
                count = count + (by or step)
                return count
            end
            local get = function () return count, step end
            local function recursive(n)
                if n > 0 then
                    return recursive(n - 1)
                end
                count = nil
            end
            list.sort(t, function (a, b) return a.x < b.x end)
            """),
        ("deep", """
            function f(a)
                local b = 1
                return function (c)
                    return function ()
                        b = c
                        return a + b
                    end
                end
            end
            """),
        ("varargs", """
            function f(...)
                local a, b = ...
                local t = {...}
                g(#t, a, b)
                return a
            end
            function h(a, ...)
                x = ...
                return ...
            end
            """),
        ("varargs2", "function f(a, ...) g(a, ...) end"),
        ("calls", """
            local node = root:Find("name"):Get(1)
            node.child.list[1].f(x)
            node:Set({a = 1}, function () end)
            local a, b = node.f(), node:g(h())
            f(g(h()))
            f(g(h()), 1)
            f "text"
            f {1}
            a.b.c.d = b.c.d.e
            a["key"] = a["not a name"]
            a[b] = a[a[b]]
            a[1], a[2] = a[2], a[1]
            """),
        ("returns", """
            function f(a)
                if a == 1 then
                    return
                elseif a == 2 then
                    return 1, 2, a
                elseif a == 3 then
                    return g(a)
                elseif a == 4 then
                    return g(a), 1
                elseif a == 5 then
                    return a:g()
                elseif a == 6 then
                    return f(g())
                end
                do
                    return (g(a))
                end
            end
            """),
        ("strings", """
            print("後退", "ソ", "a\nb", "say \"x\"", "\\", "\0", "", 'it\'s')
            print("\131\92\144\255", "tab\t", "%d")
            t["後退"] = 1
            t.end_ = 2
            """),
        ("structures", """
            function Throw(self)
                g_throw = self
                if env(1) == TRUE then
                    if env(2) == TRUE then
                        if env(3) == TRUE then
                            act(1)
                        end
                    else
                        act(2)
                    end
                end
                if env(4) == TRUE then
                elseif env(5) == TRUE then
                    act(3)
                else
                end
                do
                    local a = env(6)
                    act(a, a)
                end
                local b = env(7)
                if b == TRUE then
                    b = env(8)
                end
                act(b)
            end
            """),
        ("parameters", """
            function f(a, b, c, d)
                local e = b
                e.x = 1
            end
            function g(a, b)
                return 1
            end
            function h(a, b) end
            """),
        ("globals", """
            TRUE = 1
            FALSE = 0
            g_paramHkbState = {}
            g_paramHkbState[Idle] = {0, "Idle"}
            g_style, g_hand = TRUE, FALSE
            """),
        ("empty", ""),
        ("unset", """
            local target
            local distance, angle
            if g then
                target = 1
            end
            print(target, distance, angle)
            """),
        ("switched", """
            function f(a)
                local event, speed
                if a == 1 then
                    event = "W_Step"
                    speed = 1
                elseif a == 2 then
                    event = "W_Roll"
                    speed = 2
                else
                    event = "W_Jump"
                end
                local lock = false
                if a > 1 and speed then
                    lock = true
                end
                act(event, speed, lock)
            end
            """)
    ];
}

/// <summary>The instructions of Havok Script that the compiler below emits, or that stand for a group of others</summary>
internal enum HksOp
{
    GetField = 0, Test = 1, CallI = 2, Eq = 4, EqBk = 5, GetGlobal = 6, Move = 7, Self = 8, Return = 9,
    GetTableS = 10, GetTable = 12, LoadBool = 13, TForLoop = 14, SetField = 15, SetTableS = 16, SetTableSBk = 17,
    SetTable = 20, SetTableBk = 21, TailCallI = 22, LoadK = 25, LoadNil = 26, SetGlobal = 27, Jmp = 28,
    Call = 30, GetUpVal = 38, SetUpVal = 39, Add = 40, AddBk = 41, Sub = 42, Mul = 44, Div = 46, Mod = 48, Pow = 50,
    NewTable = 52, Unm = 53, Not = 54, Len = 55, Lt = 56, LtBk = 57, Le = 58, LeBk = 59, Concat = 60,
    TestSet = 61, ForPrep = 62, ForLoop = 63, SetList = 64, Close = 65, Closure = 66, VarArg = 67, TailCallIR1 = 68,
    CallIR1 = 69, SetUpValR1 = 70, TestR1 = 71, NotR1 = 72, GetFieldR1 = 73, SetFieldR1 = 74, Data = 76,
    GetGlobalMem = 91
}

/// <summary>A compiled function, and how a file stores it</summary>
internal sealed class HksFunction
{
    public string Name;
    public int ParameterCount;
    public bool IsVarArg;
    public readonly List<uint> Code = [];
    /// <summary>Where the main function starts in a file</summary>
    public const int Start = 0xEE;

    /// <summary>null, bool, double, string with a byte in each char, or DBNull for a string without a value</summary>
    public readonly List<object> Constants = [];
    public readonly List<(string Name, int Start, int End)> Locals = [];
    public readonly List<string> UpValues = [];
    public readonly List<HksFunction> Functions = [];

    /// <summary>
    /// The instructions have the opcode in the high 7 bits, then B (8 bits), C (9 bits) and A (8 bits). Bx is B and C.
    /// </summary>
    public static uint Encode(HksOp op, int a, int b, int c) =>
        (uint)op << 25 | (uint)(b & 0xFF) << 17 | (uint)(c & 0x1FF) << 8 | (uint)(a & 0xFF);

    public static uint EncodeBx(HksOp op, int a, int bx) =>
        (uint)op << 25 | (uint)(bx & 0x1FFFF) << 8 | (uint)(a & 0xFF);

    /// <summary>A jump, whose offset counts from -65535</summary>
    public static uint EncodeJump(HksOp op, int a, int offset) => EncodeBx(op, a, offset + 0xFFFF);

    /// <summary>A file with this as its main function. All numbers are big endian, and the functions start at 0xEE.</summary>
    public byte[] ToFile(bool isDouble, bool hasDebugInfo)
    {
        var bytes = new List<byte>(0x200)
        {
            0x1B, (byte)'L', (byte)'u', (byte)'a', 0x51, 0x0E, 0, 4, 8, 4, (byte)(isDouble ? 8 : 4), 0
        };
        bytes.AddRange(new byte[Start - bytes.Count]);
        Write(this);
        return bytes.ToArray();

        void Write(HksFunction f)
        {
            Int(0);
            Int(f.ParameterCount);
            bytes.Add((byte)(f.IsVarArg ? 2 : 0));
            Int(f.Code.Select(i => (int)(i & 0xFF) + 1).Append(2).Max());
            Int(0);
            Int(f.Code.Count);
            while (bytes.Count % 4 != 0)
                bytes.Add(0);
            f.Code.ForEach(i => Int((int)i));
            Int(f.Constants.Count);
            foreach (var constant in f.Constants)
            {
                switch (constant)
                {
                    case null:
                        bytes.Add(0);
                        break;
                    case bool value:
                        bytes.Add(1);
                        bytes.Add((byte)(value ? 1 : 0));
                        break;
                    case double number:
                        bytes.Add(3);
                        if (isDouble)
                            Long(BitConverter.DoubleToInt64Bits(number));
                        else
                            Int(BitConverter.SingleToInt32Bits((float)number));
                        break;
                    case string text:
                        bytes.Add(4);
                        Text(text);
                        break;
                    case DBNull:
                        // A string without a value
                        bytes.Add(4);
                        Text(null);
                        break;
                }
            }
            Int(1);
            Int(0);
            Int(hasDebugInfo ? f.Locals.Count : 0);
            Int(f.UpValues.Count);
            Int(0);
            Int(0);
            Text(hasDebugInfo ? "script.lua" : null);
            Text(hasDebugInfo ? f.Name : null);
            f.Code.ForEach(_ => Int(0));
            foreach (var (name, start, end) in hasDebugInfo ? f.Locals : [])
            {
                Text(name);
                Int(start);
                Int(end);
            }
            f.UpValues.ForEach(name => Text(hasDebugInfo ? name : null));
            Int(f.Functions.Count);
            f.Functions.ForEach(Write);
        }

        void Int(int value)
        {
            for (var shift = 24; shift >= 0; shift -= 8)
                bytes.Add((byte)(value >> shift));
        }

        void Long(long value)
        {
            Int((int)(value >> 32));
            Int((int)value);
        }

        void Text(string text)
        {
            Long(text == null ? 0 : text.Length + 1);
            if (text == null)
                return;
            bytes.AddRange(text.Select(c => (byte)c));
            bytes.Add(0);
        }
    }
}

/// <summary>How a script is compiled. What Havok's compiler does isn't known in detail, so these are the choices.</summary>
internal sealed record HksOptions
{
    /// <summary>Numbers take 8 bytes instead of 4.</summary>
    public bool IsDouble { get; init; }
    public bool HasDebugInfo { get; init; }
    /// <summary>GETGLOBAL_MEM with a DATA after it instead of GETGLOBAL</summary>
    public bool GlobalMem { get; init; }
    /// <summary>A DATA after each GETFIELD, GETTABLE_S and CALL_I as well</summary>
    public bool MoreData { get; init; }
    /// <summary>The _R1 forms if the instruction before sets the register, except NOT_R1</summary>
    public bool R1 { get; init; }
    /// <summary>NOT_R1, EQ_BK, SETTABLE_BK and TESTSET, which the C# doesn't know</summary>
    public bool Unknown { get; init; }
    /// <summary>CLOSE for the up-values in a loop or block, as Lua 5.1 has it. The C# doesn't know this one either.</summary>
    public bool HasClose { get; init; }
    /// <summary>GETTABLE, SETTABLE and CALL instead of GETTABLE_S, SETTABLE_S and CALL_I</summary>
    public bool Plain { get; init; }
    /// <summary>The file only counts the parameters up to the last one that is used.</summary>
    public bool CountsUsedParameters { get; init; }
    /// <summary>The variables of loops start where the C# looks for them, which isn't where Lua 5.1 has them.</summary>
    public bool LateLoopVariables { get; init; }
    /// <summary>VARARG has the number of values itself, not one more.</summary>
    public bool ExactVarArg { get; init; }
    /// <summary>`local a` at the start of a function gets a LOADNIL, although the registers are nil then.</summary>
    public bool NilAtStart { get; init; }

    public static HksOptions FromSeed(int seed)
    {
        var random = new Random(seed);
        bool Chance(int percent) => random.Next(100) < percent;
        return new HksOptions
        {
            IsDouble = Chance(30), HasDebugInfo = Chance(50), GlobalMem = Chance(60), MoreData = Chance(20), R1 = Chance(60),
            Unknown = Chance(3), HasClose = Chance(15), Plain = Chance(15), CountsUsedParameters = Chance(50),
            LateLoopVariables = Chance(50), ExactVarArg = Chance(30), NilAtStart = Chance(70)
        };
    }
}

/// <summary>
/// Compiles Lua 5.1 to Havok Script. It works like Lua's own compiler (one pass, jump lists, the same use of registers),
/// since the decompiler relies on that, but with the instructions that Havok's compiler plausibly emits.
/// </summary>
internal sealed class HksCompiler
{
    private const int NoJump = -1;
    private const int NoRegister = 255;
    private const int ConstantBit = 256;
    private const int MultipleResults = -1;

    private enum Kind
    {
        Void, Nil, True, False, Constant, Number, Local, UpValue, Global, Indexed, Jump, Relocatable, Fixed, Call, VarArg
    }

    private sealed class Expression
    {
        public Kind Kind;
        /// <summary>A register, constant, up-value, or the instruction with the value</summary>
        public int Info;
        /// <summary>The register or constant of an index</summary>
        public int Index;
        public double Number;
        /// <summary>The jumps out of the expression if it is true or false</summary>
        public int WhenTrue = NoJump, WhenFalse = NoJump;

        public bool HasJumps => WhenTrue != WhenFalse;
        public bool HasMultipleResults => Kind is Kind.Call or Kind.VarArg;
        public bool IsNumeral => Kind == Kind.Number && !HasJumps;

        public Expression(Kind kind, int info = 0)
        {
            Kind = kind;
            Info = info;
        }

        public void Set(Expression other)
        {
            (Kind, Info, Index, Number) = (other.Kind, other.Info, other.Index, other.Number);
            (WhenTrue, WhenFalse) = (other.WhenTrue, other.WhenFalse);
        }
    }

    private sealed class Block
    {
        public Block Outer;
        public int LocalCount;
        public int Breaks = NoJump;
        public bool IsLoop;
        public bool HasUpValue;
    }

    private sealed class State
    {
        public readonly HksFunction Function = new();
        public State Outer;
        public Block Block;
        public readonly Dictionary<object, int> Constants = [];
        public readonly List<(bool IsLocal, int Index)> UpValues = [];
        /// <summary>The visible locals by register, as indices in the function's list</summary>
        public readonly List<int> Locals = [];
        public readonly List<int> NewLocals = [];
        public int FreeRegister;
        /// <summary>Jumps to the next instruction</summary>
        public int PendingJumps = NoJump;
        public int LastTarget = -1;
        public int DeclaredParameters, UsedParameters;

        public List<uint> Code => Function.Code;
    }

    private readonly HksOptions Options;
    private readonly List<(char Kind, string Text, double Number)> Tokens = [];
    private int Position;
    private State F;

    private HksCompiler(string source, HksOptions options)
    {
        Options = options;
        Tokenize(source);
    }

    /// <summary>The source is UTF-8, as a string or as bytes.</summary>
    public static HksFunction Compile(string source, HksOptions options) =>
        Compile(Encoding.UTF8.GetBytes(source), options);

    public static HksFunction Compile(byte[] source, HksOptions options)
    {
        var compiler = new HksCompiler(Encoding.Latin1.GetString(source), options);
        compiler.F = new State { Function = { IsVarArg = true } };
        compiler.Chunk();
        compiler.Expect("");
        return compiler.CloseFunction();
    }

    // Tokens: a name (n), string (s), number (d), symbol or keyword (its text), or the end (an empty text)

    private static readonly HashSet<string> Keywords =
    [
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or",
        "repeat", "return", "then", "true", "until", "while"
    ];

    private static readonly string[] Symbols = ["...", "..", "==", "~=", "<=", ">="];

    private void Tokenize(string s)
    {
        var i = 0;
        while (i < s.Length)
        {
            var start = i;
            var c = s[i];
            if (char.IsWhiteSpace(c))
            {
                i++;
            }
            else if (c == '-' && i + 1 < s.Length && s[i + 1] == '-')
            {
                while (i < s.Length && s[i] != '\n')
                    i++;
            }
            else if (char.IsAsciiLetter(c) || c == '_')
            {
                while (i < s.Length && (char.IsAsciiLetterOrDigit(s[i]) || s[i] == '_'))
                    i++;
                var text = s[start..i];
                Tokens.Add((Keywords.Contains(text) ? 'k' : 'n', text, 0));
            }
            else if (char.IsAsciiDigit(c) || (c == '.' && i + 1 < s.Length && char.IsAsciiDigit(s[i + 1])))
            {
                while (i < s.Length && (char.IsAsciiLetterOrDigit(s[i]) || s[i] == '.' ||
                    (s[i] is '-' or '+' && s[i - 1] == 'e')))
                    i++;
                Tokens.Add(('d', "", double.Parse(s[start..i], CultureInfo.InvariantCulture)));
            }
            else if (c is '"' or '\'')
            {
                var text = new StringBuilder();
                for (i++; s[i] != c; i++)
                {
                    if (s[i] != '\\')
                    {
                        text.Append(s[i]);
                        continue;
                    }
                    i++;
                    if (char.IsAsciiDigit(s[i]))
                    {
                        var end = i;
                        while (end < i + 3 && char.IsAsciiDigit(s[end]))
                            end++;
                        text.Append((char)int.Parse(s[i..end]));
                        i = end - 1;
                    }
                    else
                    {
                        text.Append(s[i] switch
                        {
                            'n' => '\n', 't' => '\t', 'r' => '\r', 'v' => '\v', 'f' => '\f', var other => other
                        });
                    }
                }
                i++;
                Tokens.Add(('s', text.ToString(), 0));
            }
            else
            {
                var symbol = Symbols.FirstOrDefault(x => string.CompareOrdinal(s, i, x, 0, x.Length) == 0) ?? c.ToString();
                i += symbol.Length;
                Tokens.Add(('k', symbol, 0));
            }
        }
        Tokens.Add(('k', "", 0));
    }

    private bool Is(string symbol) => Tokens[Position].Kind == 'k' && Tokens[Position].Text == symbol;

    private bool Accept(string symbol)
    {
        if (!Is(symbol))
            return false;
        Position++;
        return true;
    }

    private void Expect(string symbol)
    {
        if (!Accept(symbol))
        {
            var near = Tokens.Skip(Position - 3).Take(6).Select(t => t.Text);
            throw new FormatException($"'{symbol}' expected near {string.Join(' ', near)}");
        }
    }

    private string Name()
    {
        if (Tokens[Position].Kind != 'n')
            throw new FormatException($"Name expected near {Tokens[Position].Text}");
        return Tokens[Position++].Text;
    }

    // Instructions

    private static HksOp OpOf(uint instruction) => (HksOp)(instruction >> 25);
    private static int A(uint instruction) => (int)(instruction & 0xFF);
    private static int B(uint instruction) => (int)(instruction >> 17 & 0xFF);
    private static int C(uint instruction) => (int)(instruction >> 8 & 0x1FF);

    private void SetA(int pc, int a) => F.Code[pc] = F.Code[pc] & ~0xFFu | (uint)(a & 0xFF);
    private void SetB(int pc, int b) => F.Code[pc] = F.Code[pc] & ~(0xFFu << 17) | (uint)(b & 0xFF) << 17;
    private void SetC(int pc, int c) => F.Code[pc] = F.Code[pc] & ~(0x1FFu << 8) | (uint)(c & 0x1FF) << 8;
    private void SetOp(int pc, HksOp op) => F.Code[pc] = F.Code[pc] & 0x1FFFFFF | (uint)op << 25;

    private int Emit(uint instruction)
    {
        PatchList(F.PendingJumps, F.Code.Count, NoRegister, F.Code.Count);
        F.PendingJumps = NoJump;
        F.Code.Add(instruction);
        return F.Code.Count - 1;
    }

    private int Emit(HksOp op, int a, int b, int c) => Emit(HksFunction.Encode(op, a, b, c));

    private void EmitData(bool isEmitted)
    {
        if (isEmitted)
            Emit(HksOp.Data, 0, 0, 0);
    }

    private int ConstantId(object value)
    {
        // Doubles compare as numbers, but 0 and -0 are two constants
        var key = value switch { null => "nil", double d => BitConverter.DoubleToInt64Bits(d), string s => "s" + s, _ => value };
        if (!F.Constants.TryGetValue(key, out var id))
        {
            id = F.Function.Constants.Count;
            F.Constants.Add(key, id);
            F.Function.Constants.Add(value);
        }
        return id;
    }

    // Jumps

    private int JumpTarget(int pc)
    {
        var offset = (int)(F.Code[pc] >> 8 & 0x1FFFF) - 0xFFFF;
        return offset == NoJump ? NoJump : pc + 1 + offset;
    }

    private void SetJump(int pc, int target)
    {
        var jump = F.Code[pc];
        F.Code[pc] = HksFunction.EncodeJump(OpOf(jump), A(jump), target - (pc + 1));
    }

    private void Join(ref int list, int other)
    {
        if (other == NoJump)
            return;
        if (list == NoJump)
        {
            list = other;
            return;
        }
        var last = list;
        while (JumpTarget(last) is var next and not NoJump)
            last = next;
        SetJump(last, other);
    }

    private int Jump()
    {
        var pending = F.PendingJumps;
        F.PendingJumps = NoJump;
        var jump = Emit(HksFunction.EncodeJump(HksOp.Jmp, 0, NoJump));
        Join(ref jump, pending);
        return jump;
    }

    private int ConditionalJump(HksOp op, int a, int b, int c)
    {
        Emit(op, a, b, c);
        return Jump();
    }

    private int Label() => F.LastTarget = F.Code.Count;

    /// <summary>The instruction that decides about a jump</summary>
    private int JumpControl(int pc)
    {
        var isTest = pc > 0 && OpOf(F.Code[pc - 1]) is HksOp.Eq or HksOp.EqBk or HksOp.Test or HksOp.TestR1 or HksOp.TestSet
            or (>= HksOp.Lt and <= HksOp.LeBk) or HksOp.TForLoop;
        return isTest ? pc - 1 : pc;
    }

    /// <summary>Whether a jump of the list comes from a comparison, which leaves no value in a register</summary>
    private bool NeedsValue(int list)
    {
        for (; list != NoJump; list = JumpTarget(list))
            if (OpOf(F.Code[JumpControl(list)]) != HksOp.TestSet)
                return true;
        return false;
    }

    private bool PatchTest(int pc, int register)
    {
        pc = JumpControl(pc);
        var test = F.Code[pc];
        if (OpOf(test) != HksOp.TestSet)
            return false;
        if (register != NoRegister && register != B(test))
            SetA(pc, register);
        else
            F.Code[pc] = HksFunction.Encode(HksOp.Test, B(test), 0, C(test));
        return true;
    }

    private void PatchList(int list, int valueTarget, int register, int target)
    {
        while (list != NoJump)
        {
            var next = JumpTarget(list);
            SetJump(list, PatchTest(list, register) ? valueTarget : target);
            list = next;
        }
    }

    private void PatchList(int list, int target)
    {
        if (target == F.Code.Count)
            PatchToHere(list);
        else
            PatchList(list, target, NoRegister, target);
    }

    private void PatchToHere(int list)
    {
        Label();
        Join(ref F.PendingJumps, list);
    }

    // Registers and values

    private void Reserve(int count)
    {
        F.FreeRegister += count;
        if (F.FreeRegister > 250)
            throw new FormatException("function or expression too complex");
    }

    private void Free(int register)
    {
        if (register < ConstantBit && register >= F.Locals.Count)
            F.FreeRegister--;
    }

    private void Free(Expression e)
    {
        if (e.Kind == Kind.Fixed)
            Free(e.Info);
    }

    private void SetResults(Expression e, int count)
    {
        if (e.Kind == Kind.Call)
        {
            SetC(e.Info, count + 1);
        }
        else if (e.Kind == Kind.VarArg)
        {
            SetB(e.Info, count + 1 - (Options.ExactVarArg && count > 0 ? 1 : 0));
            SetA(e.Info, F.FreeRegister);
            Reserve(1);
        }
    }

    private void Discharge(Expression e)
    {
        switch (e.Kind)
        {
            case Kind.Local:
                e.Kind = Kind.Fixed;
                break;
            case Kind.UpValue:
                e.Info = Emit(HksOp.GetUpVal, 0, e.Info, 0);
                e.Kind = Kind.Relocatable;
                break;
            case Kind.Global:
                e.Info = Emit(HksFunction.EncodeBx(Options.GlobalMem ? HksOp.GetGlobalMem : HksOp.GetGlobal, 0, e.Info));
                EmitData(Options.GlobalMem);
                e.Kind = Kind.Relocatable;
                break;
            case Kind.Indexed:
                Free(e.Index);
                Free(e.Info);
                var isName = e.Index >= ConstantBit && F.Function.Constants[e.Index - ConstantBit] is string;
                e.Info = isName
                    ? Emit(HksOp.GetField, 0, e.Info, e.Index - ConstantBit)
                    : Emit(Options.Plain ? HksOp.GetTable : HksOp.GetTableS, 0, e.Info, e.Index);
                EmitData(Options.MoreData);
                e.Kind = Kind.Relocatable;
                break;
            case Kind.Call:
                e.Kind = Kind.Fixed;
                e.Info = A(F.Code[e.Info]);
                break;
            case Kind.VarArg:
                SetB(e.Info, Options.ExactVarArg ? 1 : 2);
                e.Kind = Kind.Relocatable;
                break;
        }
    }

    private void DischargeTo(Expression e, int register)
    {
        Discharge(e);
        switch (e.Kind)
        {
            case Kind.Nil:
                EmitNil(register, 1);
                break;
            case Kind.True or Kind.False:
                Emit(HksOp.LoadBool, register, e.Kind == Kind.True ? 1 : 0, 0);
                break;
            case Kind.Constant:
                Emit(HksFunction.EncodeBx(HksOp.LoadK, register, e.Info));
                break;
            case Kind.Number:
                Emit(HksFunction.EncodeBx(HksOp.LoadK, register, ConstantId(e.Number)));
                break;
            case Kind.Relocatable:
                SetA(e.Info, register);
                break;
            case Kind.Fixed when register != e.Info:
                Emit(HksOp.Move, register, e.Info, 0);
                break;
            case Kind.Void or Kind.Jump:
                return;
        }
        e.Info = register;
        e.Kind = Kind.Fixed;
    }

    private void EmitNil(int from, int count)
    {
        if (F.Code.Count > F.LastTarget)
        {
            if (F.Code.Count == 0 && from >= F.Locals.Count && !Options.NilAtStart)
                return;
            if (F.Code.Count > 0 && OpOf(F.Code[^1]) == HksOp.LoadNil)
            {
                var last = F.Code[^1];
                if (A(last) <= from && from <= B(last) + 1)
                {
                    SetB(F.Code.Count - 1, Math.Max(B(last), from + count - 1));
                    return;
                }
            }
        }
        Emit(HksOp.LoadNil, from, from + count - 1, 0);
    }

    private void ToRegister(Expression e, int register)
    {
        DischargeTo(e, register);
        if (e.Kind == Kind.Jump)
            Join(ref e.WhenTrue, e.Info);
        if (e.HasJumps)
        {
            int whenFalse = NoJump, whenTrue = NoJump;
            if (NeedsValue(e.WhenTrue) || NeedsValue(e.WhenFalse))
            {
                var skip = e.Kind == Kind.Jump ? NoJump : Jump();
                Label();
                whenFalse = Emit(HksOp.LoadBool, register, 0, 1);
                Label();
                whenTrue = Emit(HksOp.LoadBool, register, 1, 0);
                PatchToHere(skip);
            }
            var end = Label();
            PatchList(e.WhenFalse, end, register, whenFalse);
            PatchList(e.WhenTrue, end, register, whenTrue);
        }
        e.Set(new Expression(Kind.Fixed, register));
    }

    private void ToNextRegister(Expression e)
    {
        Discharge(e);
        Free(e);
        Reserve(1);
        ToRegister(e, F.FreeRegister - 1);
    }

    private int ToAnyRegister(Expression e)
    {
        Discharge(e);
        if (e.Kind == Kind.Fixed)
        {
            if (!e.HasJumps)
                return e.Info;
            if (e.Info >= F.Locals.Count)
            {
                ToRegister(e, e.Info);
                return e.Info;
            }
        }
        ToNextRegister(e);
        return e.Info;
    }

    private void ToValue(Expression e)
    {
        if (e.HasJumps)
            ToAnyRegister(e);
        else
            Discharge(e);
    }

    /// <summary>The register of a value, or its constant with the constant bit</summary>
    private int ToOperand(Expression e)
    {
        ToValue(e);
        if (e.Kind is Kind.Number or Kind.True or Kind.False or Kind.Nil && F.Function.Constants.Count < ConstantBit)
        {
            e.Info = ConstantId(e.Kind switch { Kind.Number => e.Number, Kind.Nil => null, _ => e.Kind == Kind.True });
            e.Kind = Kind.Constant;
        }
        return e.Kind == Kind.Constant && e.Info < ConstantBit ? e.Info | ConstantBit : ToAnyRegister(e);
    }

    private void Store(Expression variable, Expression e)
    {
        switch (variable.Kind)
        {
            case Kind.Local:
                // There is no TESTSET, so a value of "and" or "or" has to be where it was tested
                if (!Options.Unknown && e.HasJumps)
                    ToNextRegister(e);
                Free(e);
                ToRegister(e, variable.Info);
                return;
            case Kind.UpValue:
                var register = ToAnyRegister(e);
                Emit(HksOp.SetUpVal, register, variable.Info, 0);
                break;
            case Kind.Global:
                Emit(HksFunction.EncodeBx(HksOp.SetGlobal, ToAnyRegister(e), variable.Info));
                break;
            case Kind.Indexed:
                SetElement(variable.Info, variable.Index, ToOperand(e));
                break;
        }
        Free(e);
    }

    private void SetElement(int table, int index, int value)
    {
        if (index < ConstantBit)
            Emit(Options.Plain ? HksOp.SetTable : HksOp.SetTableS, table, index, value);
        else if (F.Function.Constants[index - ConstantBit] is string)
            Emit(HksOp.SetField, table, index, value);
        else
            Emit(Options.Plain && Options.Unknown ? HksOp.SetTableBk : HksOp.SetTableSBk, table, index, value);
    }

    // Conditions

    private void Invert(Expression e)
    {
        var control = JumpControl(e.Info);
        SetA(control, A(F.Code[control]) == 0 ? 1 : 0);
    }

    /// <summary>
    /// A jump if the value is true or false. The value is tested where it is if it isn't needed afterwards. Otherwise it is
    /// put where the result of the whole expression goes, because there is no TESTSET.
    /// </summary>
    private int JumpIf(Expression e, bool condition, bool isCondition)
    {
        if (e.Kind == Kind.Relocatable && e.Info == F.Code.Count - 1 && OpOf(F.Code[e.Info]) == HksOp.Not)
        {
            var register = B(F.Code[e.Info]);
            F.Code.RemoveAt(F.Code.Count - 1);
            return ConditionalJump(HksOp.Test, register, 0, condition ? 0 : 1);
        }
        if (e.Kind != Kind.Fixed || (!isCondition && !Options.Unknown && e.Info < F.Locals.Count))
        {
            Free(e);
            Reserve(1);
            DischargeTo(e, F.FreeRegister - 1);
        }
        Free(e);
        return ConditionalJump(HksOp.TestSet, NoRegister, e.Info, condition ? 1 : 0);
    }

    private void GoIfTrue(Expression e, bool isCondition)
    {
        Discharge(e);
        var jump = NoJump;
        if (e.Kind == Kind.Jump)
        {
            Invert(e);
            jump = e.Info;
        }
        else if (e.Kind is not (Kind.Constant or Kind.Number or Kind.True))
        {
            jump = JumpIf(e, false, isCondition);
        }
        Join(ref e.WhenFalse, jump);
        PatchToHere(e.WhenTrue);
        e.WhenTrue = NoJump;
    }

    private void GoIfFalse(Expression e, bool isCondition)
    {
        Discharge(e);
        var jump = NoJump;
        if (e.Kind == Kind.Jump)
            jump = e.Info;
        else if (e.Kind is not (Kind.Nil or Kind.False))
            jump = JumpIf(e, true, isCondition);
        Join(ref e.WhenTrue, jump);
        PatchToHere(e.WhenFalse);
        e.WhenFalse = NoJump;
    }

    // Operators

    private void Not(Expression e)
    {
        Discharge(e);
        switch (e.Kind)
        {
            case Kind.Nil or Kind.False:
                e.Kind = Kind.True;
                break;
            case Kind.Constant or Kind.Number or Kind.True:
                e.Kind = Kind.False;
                break;
            case Kind.Jump:
                Invert(e);
                break;
            default:
                Unary(HksOp.Not, e);
                break;
        }
        (e.WhenTrue, e.WhenFalse) = (e.WhenFalse, e.WhenTrue);
        foreach (var jumps in new[] { e.WhenTrue, e.WhenFalse })
            for (var list = jumps; list != NoJump; list = JumpTarget(list))
                PatchTest(list, NoRegister);
    }

    /// <summary>NOT, UNM or LEN of an expression without jumps</summary>
    private void Unary(HksOp op, Expression e)
    {
        Discharge(e);
        if (e.Kind != Kind.Fixed)
        {
            Reserve(1);
            DischargeTo(e, F.FreeRegister - 1);
        }
        Free(e);
        e.Info = Emit(op, 0, e.Info, 0);
        e.Kind = Kind.Relocatable;
    }

    private void Prefix(string op, Expression e)
    {
        if (op == "not")
        {
            Not(e);
        }
        else if (op == "-" && e.IsNumeral)
        {
            e.Number = -e.Number;
        }
        else
        {
            if (e.Kind == Kind.Number || op == "#")
                ToAnyRegister(e);
            ToValue(e);
            Unary(op == "-" ? HksOp.Unm : HksOp.Len, e);
        }
    }

    private void BeforeRight(string op, Expression left, bool isCondition)
    {
        if (op == "and")
            GoIfTrue(left, isCondition);
        else if (op == "or")
            GoIfFalse(left, isCondition);
        else if (op == "..")
            ToNextRegister(left);
        else if (!left.IsNumeral || Priorities[op].Left == 3)
            ToOperand(left);
    }

    private void AfterRight(string op, Expression left, Expression right)
    {
        switch (op)
        {
            case "and":
                Join(ref right.WhenFalse, left.WhenFalse);
                left.Set(right);
                break;
            case "or":
                Join(ref right.WhenTrue, left.WhenTrue);
                left.Set(right);
                break;
            case "..":
                ToValue(right);
                if (right.Kind == Kind.Relocatable && OpOf(F.Code[right.Info]) == HksOp.Concat)
                {
                    Free(left);
                    SetB(right.Info, left.Info);
                    left.Kind = Kind.Relocatable;
                    left.Info = right.Info;
                }
                else
                {
                    ToNextRegister(right);
                    var (first, last) = (left.Info, right.Info);
                    Free(right);
                    Free(left);
                    left.Info = Emit(HksOp.Concat, 0, first, last);
                    left.Kind = Kind.Relocatable;
                }
                break;
            case "==" or "~=":
                Compare(HksOp.Eq, op == "==", left, right);
                break;
            case "<" or "<=":
                Compare(op == "<" ? HksOp.Lt : HksOp.Le, true, left, right);
                break;
            case ">" or ">=":
                Compare(op == ">" ? HksOp.Lt : HksOp.Le, false, left, right);
                break;
            default:
                Arithmetic(op, left, right);
                break;
        }
    }

    private void Arithmetic(string op, Expression left, Expression right)
    {
        if (left.IsNumeral && right.IsNumeral && !(op is "/" or "%" && right.Number == 0))
        {
            var (a, b) = (left.Number, right.Number);
            var result = op switch
            {
                "+" => a + b, "-" => a - b, "*" => a * b, "/" => a / b, "^" => Math.Pow(a, b),
                _ => a - Math.Floor(a / b) * b
            };
            if (!double.IsNaN(result))
            {
                left.Number = result;
                return;
            }
        }
        var opcode = op switch
        {
            "+" => HksOp.Add, "-" => HksOp.Sub, "*" => HksOp.Mul, "/" => HksOp.Div, "%" => HksOp.Mod, _ => HksOp.Pow
        };
        var second = ToOperand(right);
        var first = ToOperand(left);
        FreeBoth(first, second);
        left.Info = EmitOperands(opcode, 0, first, second);
        left.Kind = Kind.Relocatable;
        left.WhenTrue = left.WhenFalse = NoJump;
    }

    private void FreeBoth(int first, int second)
    {
        Free(first > second && first < ConstantBit ? first : second);
        Free(first > second && first < ConstantBit ? second : first);
    }

    /// <summary>
    /// Only the right operand of an instruction can be a register or a constant. If the left one is a constant, it is
    /// another instruction (_BK), and one of two constants has to go to a register.
    /// </summary>
    private int EmitOperands(HksOp op, int a, int left, int right)
    {
        if (left < ConstantBit)
            return Emit(op, a, left, right);
        if (op == HksOp.Eq && right < ConstantBit && !Options.Unknown)
            return Emit(op, a, right, left);
        if (right < ConstantBit)
            return Emit(op + 1, a, left, right);
        Emit(HksFunction.EncodeBx(HksOp.LoadK, F.FreeRegister, left - ConstantBit));
        return Emit(op, a, F.FreeRegister, right);
    }

    private void Compare(HksOp op, bool condition, Expression left, Expression right)
    {
        var first = ToOperand(left);
        var second = ToOperand(right);
        FreeBoth(first, second);
        if (!condition && op != HksOp.Eq)
            (first, second, condition) = (second, first, true);
        EmitOperands(op, condition ? 1 : 0, first, second);
        left.Set(new Expression(Kind.Jump, Jump()));
    }

    // Names

    private void MakeVisible(int count)
    {
        foreach (var local in F.NewLocals.Take(count))
        {
            F.Function.Locals[local] = F.Function.Locals[local] with { Start = F.Code.Count };
            F.Locals.Add(local);
        }
        F.NewLocals.RemoveRange(0, count);
    }

    private void NewLocal(string name)
    {
        F.NewLocals.Add(F.Function.Locals.Count);
        F.Function.Locals.Add((name, 0, 0));
    }

    private void RemoveLocals(int count)
    {
        foreach (var local in F.Locals.Skip(count))
            F.Function.Locals[local] = F.Function.Locals[local] with { End = F.Code.Count };
        F.Locals.RemoveRange(count, F.Locals.Count - count);
    }

    private Expression Variable(string name)
    {
        var kind = Resolve(F, name, true, out var index);
        return new Expression(kind, kind == Kind.Global ? ConstantId(name) : index);
    }

    private static Kind Resolve(State f, string name, bool isInFunction, out int index)
    {
        index = 0;
        if (f == null)
            return Kind.Global;
        for (var register = f.Locals.Count - 1; register >= 0; register--)
        {
            if (f.Function.Locals[f.Locals[register]].Name != name)
                continue;
            index = register;
            if (register < f.DeclaredParameters)
                f.UsedParameters = Math.Max(f.UsedParameters, register + 1);
            if (!isInFunction)
            {
                var block = f.Block;
                while (block != null && block.LocalCount > register)
                    block = block.Outer;
                if (block != null)
                    block.HasUpValue = true;
            }
            return Kind.Local;
        }
        var kind = Resolve(f.Outer, name, false, out var outer);
        if (kind == Kind.Global)
            return kind;
        var upValue = (kind == Kind.Local, outer);
        index = f.UpValues.IndexOf(upValue);
        if (index < 0)
        {
            index = f.UpValues.Count;
            f.UpValues.Add(upValue);
            f.Function.UpValues.Add(name);
        }
        return Kind.UpValue;
    }

    // Expressions

    private static readonly Dictionary<string, (int Left, int Right)> Priorities = new()
    {
        ["+"] = (6, 6), ["-"] = (6, 6), ["*"] = (7, 7), ["/"] = (7, 7), ["%"] = (7, 7), ["^"] = (10, 9), [".."] = (5, 4),
        ["=="] = (3, 3), ["~="] = (3, 3), ["<"] = (3, 3), ["<="] = (3, 3), [">"] = (3, 3), [">="] = (3, 3),
        ["and"] = (2, 2), ["or"] = (1, 1)
    };

    /// <summary>An expression. `isCondition` is whether it only decides about a jump, so that its value isn't needed.</summary>
    private Expression Parse(int limit = 0, bool isCondition = false)
    {
        Expression left;
        if (Is("not") || Is("-") || Is("#"))
        {
            var op = Tokens[Position++].Text;
            left = Parse(8, isCondition && op == "not");
            Prefix(op, left);
        }
        else
        {
            left = Simple(isCondition);
        }
        while (Tokens[Position].Kind == 'k' && Priorities.TryGetValue(Tokens[Position].Text, out var priority) &&
            priority.Left > limit)
        {
            var op = Tokens[Position++].Text;
            BeforeRight(op, left, isCondition);
            AfterRight(op, left, Parse(priority.Right, isCondition && op is "and" or "or"));
        }
        return left;
    }

    private Expression Simple(bool isCondition)
    {
        var (kind, text, number) = Tokens[Position];
        if (kind == 'd')
        {
            Position++;
            return new Expression(Kind.Number) { Number = number };
        }
        if (kind == 's')
        {
            Position++;
            return new Expression(Kind.Constant, ConstantId(text));
        }
        switch (kind == 'k' ? text : "")
        {
            case "nil" or "true" or "false":
                Position++;
                return new Expression(text switch { "nil" => Kind.Nil, "true" => Kind.True, _ => Kind.False });
            case "...":
                Position++;
                return new Expression(Kind.VarArg, Emit(HksOp.VarArg, 0, 1, 0));
            case "{":
                return Table();
            case "function":
                Position++;
                return Body(false, "");
            default:
                return Primary(isCondition);
        }
    }

    private Expression Primary(bool isCondition = false)
    {
        Expression e;
        if (Is("("))
        {
            e = Parenthesized(isCondition);
        }
        else
        {
            e = Variable(Name());
        }
        while (true)
        {
            if (Accept("."))
            {
                ToAnyRegister(e);
                Index(e, new Expression(Kind.Constant, ConstantId(Name())));
            }
            else if (Accept("["))
            {
                ToAnyRegister(e);
                var index = Parse();
                ToValue(index);
                Expect("]");
                Index(e, index);
            }
            else if (Accept(":"))
            {
                var name = new Expression(Kind.Constant, ConstantId(Name()));
                ToAnyRegister(e);
                Free(e);
                var function = F.FreeRegister;
                Reserve(2);
                Emit(HksOp.Self, function, e.Info, ToOperand(name));
                Free(name);
                e = new Expression(Kind.Fixed, function);
                Arguments(e);
            }
            else if (Is("(") || Is("{") || Tokens[Position].Kind == 's')
            {
                ToNextRegister(e);
                Arguments(e);
            }
            else
            {
                return e;
            }
        }
    }

    private Expression Parenthesized(bool isCondition)
    {
        // What follows the parentheses says whether something needs the value
        var (end, depth) = (Position, 0);
        do
        {
            if (Tokens[end].Kind == 'k')
                depth += Tokens[end].Text switch { "(" => 1, ")" => -1, _ => 0 };
            end++;
        } while (depth > 0);
        isCondition &= Tokens[end].Kind == 'k' && Tokens[end].Text is "and" or "or" or ")" or "then" or "do" or "";
        Expect("(");
        var e = Parse(0, isCondition);
        Expect(")");
        Discharge(e);
        return e;
    }

    private void Index(Expression table, Expression index)
    {
        table.Index = ToOperand(index);
        table.Kind = Kind.Indexed;
    }

    private void Arguments(Expression function)
    {
        var arguments = new Expression(Kind.Void);
        if (Tokens[Position].Kind == 's' || Is("{"))
        {
            arguments = Simple(false);
        }
        else
        {
            Expect("(");
            if (!Is(")"))
                (_, arguments) = ExpressionList();
            Expect(")");
            SetResults(arguments, MultipleResults);
        }
        var first = function.Info;
        int count;
        if (arguments.HasMultipleResults)
        {
            count = MultipleResults;
        }
        else
        {
            if (arguments.Kind != Kind.Void)
                ToNextRegister(arguments);
            count = F.FreeRegister - (first + 1);
        }
        function.Set(new Expression(Kind.Call, Emit(Options.Plain ? HksOp.Call : HksOp.CallI, first, count + 1, 2)));
        EmitData(Options.MoreData);
        F.FreeRegister = first + 1;
    }

    /// <summary>All expressions but the last are in registers.</summary>
    private (int Count, Expression Last) ExpressionList()
    {
        var count = 1;
        var last = Parse();
        while (Accept(","))
        {
            ToNextRegister(last);
            last = Parse();
            count++;
        }
        return (count, last);
    }

    private Expression Table()
    {
        var table = new Expression(Kind.Relocatable, Emit(HksOp.NewTable, 0, 0, 0));
        ToNextRegister(table);
        var item = new Expression(Kind.Void);
        var (count, pending) = (0, 0);
        Expect("{");
        while (!Is("}"))
        {
            if (item.Kind != Kind.Void)
            {
                ToNextRegister(item);
                item = new Expression(Kind.Void);
                if (pending == 50)
                    SetList(ref pending);
            }
            var isName = Tokens[Position].Kind == 'n' && Tokens[Position + 1] is { Kind: 'k', Text: "=" };
            if (isName || Is("["))
            {
                var register = F.FreeRegister;
                Expression index;
                if (isName)
                {
                    index = new Expression(Kind.Constant, ConstantId(Name()));
                }
                else
                {
                    Expect("[");
                    index = Parse();
                    ToValue(index);
                    Expect("]");
                }
                Expect("=");
                var key = ToOperand(index);
                SetElement(table.Info, key, ToOperand(Parse()));
                F.FreeRegister = register;
            }
            else
            {
                item = Parse();
                count++;
                pending++;
            }
            if (!Accept(",") && !Accept(";"))
                break;
        }
        Expect("}");
        if (pending > 0)
        {
            if (item.HasMultipleResults)
            {
                SetResults(item, MultipleResults);
                pending = MultipleResults;
            }
            else if (item.Kind != Kind.Void)
            {
                ToNextRegister(item);
            }
            SetList(ref pending);
        }
        return table;

        void SetList(ref int values)
        {
            Emit(HksOp.SetList, table.Info, values == MultipleResults ? 0 : values, (count - 1) / 50 + 1);
            F.FreeRegister = table.Info + 1;
            values = 0;
        }
    }

    private Expression Body(bool hasSelf, string name)
    {
        F = new State { Outer = F, Function = { Name = name } };
        if (hasSelf)
            NewLocal("self");
        Expect("(");
        while (!Accept(")"))
        {
            if (Accept("..."))
                F.Function.IsVarArg = true;
            else
                NewLocal(Name());
            Accept(",");
        }
        F.DeclaredParameters = F.NewLocals.Count;
        MakeVisible(F.DeclaredParameters);
        Reserve(F.DeclaredParameters);
        Chunk();
        Expect("end");
        var upValues = F.UpValues;
        var outer = F.Outer;
        var function = CloseFunction();
        F = outer;
        F.Function.Functions.Add(function);
        var closure = Emit(HksFunction.EncodeBx(HksOp.Closure, 0, F.Function.Functions.Count - 1));
        // A DATA for each up-value says where it is
        foreach (var (isLocal, index) in upValues)
            Emit(HksFunction.EncodeBx(HksOp.Data, isLocal ? 1 : 2, index));
        return new Expression(Kind.Relocatable, closure);
    }

    private HksFunction CloseFunction()
    {
        RemoveLocals(0);
        Emit(HksOp.Return, 0, 1, 0);
        var function = F.Function;
        function.ParameterCount = Options.CountsUsedParameters ? F.UsedParameters : F.DeclaredParameters;
        if (Options.R1)
            UseR1(function.Code);
        return function;
    }

    /// <summary>
    /// The _R1 forms, if the instruction before always runs and sets the register. What Havok's compiler asks for isn't
    /// known. The C# doesn't know NOT_R1.
    /// </summary>
    private void UseR1(List<uint> code)
    {
        var targets = new HashSet<int>();
        for (var pc = 0; pc < code.Count; pc++)
        {
            var op = OpOf(code[pc]);
            if (op is HksOp.Jmp or HksOp.ForPrep or HksOp.ForLoop)
                targets.Add(JumpTarget(pc));
            else if (op is HksOp.LoadBool or HksOp.Test or HksOp.TestSet or HksOp.TForLoop or HksOp.Eq or HksOp.EqBk or
                (>= HksOp.Lt and <= HksOp.LeBk))
                targets.Add(pc + 2);
        }
        for (var pc = 1; pc < code.Count; pc++)
        {
            var before = pc - 1;
            while (before > 0 && OpOf(code[before]) == HksOp.Data)
                before--;
            var isValue = OpOf(code[before]) is HksOp.GetField or HksOp.GetFieldR1 or HksOp.GetGlobal or HksOp.GetGlobalMem
                or HksOp.Move or HksOp.LoadK or HksOp.LoadBool or HksOp.GetUpVal or HksOp.GetTableS or HksOp.GetTable
                or HksOp.Not or HksOp.CallI or (>= HksOp.Add and <= HksOp.Concat and not (>= HksOp.Lt and <= HksOp.LeBk));
            if (!isValue || targets.Contains(pc))
                continue;
            var (last, instruction) = (A(code[before]), code[pc]);
            var op = OpOf(instruction) switch
            {
                HksOp.Test when A(instruction) == last => HksOp.TestR1,
                HksOp.GetField when B(instruction) == last => HksOp.GetFieldR1,
                HksOp.SetField when A(instruction) == last || C(instruction) == last => HksOp.SetFieldR1,
                HksOp.SetUpVal when A(instruction) == last => HksOp.SetUpValR1,
                HksOp.CallI when A(instruction) + B(instruction) - 1 == last => HksOp.CallIR1,
                HksOp.TailCallI when A(instruction) + B(instruction) - 1 == last => HksOp.TailCallIR1,
                HksOp.Not when B(instruction) == last && Options.Unknown => HksOp.NotR1,
                var other => other
            };
            code[pc] = instruction & 0x1FFFFFF | (uint)op << 25;
        }
    }

    // Statements

    private void EnterBlock(bool isLoop) =>
        F.Block = new Block { Outer = F.Block, LocalCount = F.Locals.Count, IsLoop = isLoop };

    private void LeaveBlock()
    {
        var block = F.Block;
        F.Block = block.Outer;
        RemoveLocals(block.LocalCount);
        if (block.HasUpValue && Options.HasClose)
            Emit(HksOp.Close, block.LocalCount, 0, 0);
        F.FreeRegister = F.Locals.Count;
        PatchToHere(block.Breaks);
    }

    private void Chunk()
    {
        while (!Is("") && !Is("end") && !Is("else") && !Is("elseif") && !Is("until"))
        {
            var isLast = Is("return") || Is("break");
            Statement();
            Accept(";");
            F.FreeRegister = F.Locals.Count;
            if (isLast)
                return;
        }
    }

    private void BlockOf(bool isLoop = false)
    {
        EnterBlock(isLoop);
        Chunk();
        LeaveBlock();
    }

    private int Condition()
    {
        var e = Parse(0, true);
        if (e.Kind == Kind.Nil)
            e.Kind = Kind.False;
        GoIfTrue(e, true);
        return e.WhenFalse;
    }

    private void Statement()
    {
        switch (Tokens[Position].Kind == 'k' ? Tokens[Position].Text : "")
        {
            case "if":
                If();
                break;
            case "while":
                Position++;
                var start = Label();
                var exit = Condition();
                EnterBlock(true);
                Expect("do");
                BlockOf();
                PatchList(Jump(), start);
                Expect("end");
                LeaveBlock();
                PatchToHere(exit);
                break;
            case "do":
                Position++;
                BlockOf();
                Expect("end");
                break;
            case "for":
                For();
                break;
            case "repeat":
                Repeat();
                break;
            case "function":
                Position++;
                var name = Name();
                var target = Variable(name);
                var hasSelf = false;
                while (!hasSelf && (Is(".") || Is(":")))
                {
                    hasSelf = Tokens[Position++].Text == ":";
                    ToAnyRegister(target);
                    name = Name();
                    Index(target, new Expression(Kind.Constant, ConstantId(name)));
                }
                Store(target, Body(hasSelf, name));
                break;
            case "local":
                Local();
                break;
            case "return":
                Return();
                break;
            case "break":
                Position++;
                Break();
                break;
            default:
                var e = Primary();
                if (e.Kind == Kind.Call)
                    SetC(e.Info, 1);
                else
                    Assignment([e]);
                break;
        }
    }

    private void Break()
    {
        var block = F.Block;
        var hasUpValue = false;
        for (; block is { IsLoop: false }; block = block.Outer)
            hasUpValue |= block.HasUpValue;
        if (block == null)
            throw new FormatException("no loop to break");
        if (hasUpValue && Options.HasClose)
            Emit(HksOp.Close, block.LocalCount, 0, 0);
        Join(ref block.Breaks, Jump());
    }

    private void If()
    {
        var ends = NoJump;
        while (true)
        {
            Position++;
            var next = Condition();
            Expect("then");
            BlockOf();
            if (!Is("elseif") && !Is("else"))
            {
                Join(ref ends, next);
                break;
            }
            Join(ref ends, Jump());
            PatchToHere(next);
            if (Accept("else"))
            {
                BlockOf();
                break;
            }
        }
        PatchToHere(ends);
        Expect("end");
    }

    private void Repeat()
    {
        Position++;
        var start = Label();
        EnterBlock(true);
        EnterBlock(false);
        Chunk();
        Expect("until");
        var again = Condition();
        if (!F.Block.HasUpValue)
        {
            LeaveBlock();
            PatchList(again, start);
        }
        else
        {
            Break();
            PatchToHere(again);
            LeaveBlock();
            PatchList(Jump(), start);
        }
        LeaveBlock();
    }

    private void For()
    {
        EnterBlock(true);
        Position++;
        var names = new List<string> { Name() };
        var register = F.FreeRegister;
        var isNumeric = Accept("=");
        if (isNumeric)
        {
            ToNextRegister(Parse());
            Expect(",");
            ToNextRegister(Parse());
            ToNextRegister(Accept(",") ? Parse() : new Expression(Kind.Number) { Number = 1 });
        }
        else
        {
            while (Accept(","))
                names.Add(Name());
            Expect("in");
            var (count, last) = ExpressionList();
            Adjust(3, count, last);
        }
        string[] hidden = isNumeric ? ["(for index)", "(for limit)", "(for step)"]
            : ["(for generator)", "(for state)", "(for control)"];
        hidden.ToList().ForEach(NewLocal);
        MakeVisible(3);
        Expect("do");
        var entry = isNumeric ? Emit(HksFunction.EncodeJump(HksOp.ForPrep, register, NoJump)) : Jump();
        EnterBlock(false);
        names.ForEach(NewLocal);
        MakeVisible(names.Count);
        if (Options.LateLoopVariables)
        {
            foreach (var local in F.Locals.TakeLast(names.Count))
                F.Function.Locals[local] = F.Function.Locals[local] with { Start = F.Code.Count + 1 };
        }
        Reserve(names.Count);
        BlockOf();
        LeaveBlock();
        PatchToHere(entry);
        if (isNumeric)
        {
            var end = Emit(HksFunction.EncodeJump(HksOp.ForLoop, register, NoJump));
            PatchList(end, entry + 1);
        }
        else
        {
            Emit(HksOp.TForLoop, register, 0, names.Count);
            PatchList(Jump(), entry + 1);
        }
        Expect("end");
        LeaveBlock();
    }

    private void Local()
    {
        Position++;
        if (Accept("function"))
        {
            var name = Name();
            NewLocal(name);
            var local = new Expression(Kind.Local, F.FreeRegister);
            Reserve(1);
            MakeVisible(1);
            Store(local, Body(false, name));
            F.Function.Locals[F.Locals[^1]] = F.Function.Locals[F.Locals[^1]] with { Start = F.Code.Count };
            return;
        }
        do
            NewLocal(Name());
        while (Accept(","));
        var count = F.NewLocals.Count;
        var (valueCount, last) = Accept("=") ? ExpressionList() : (0, new Expression(Kind.Void));
        Adjust(count, valueCount, last);
        MakeVisible(count);
    }

    /// <summary>Puts the last of some values to a register, and nil to those that have no value.</summary>
    private void Adjust(int wanted, int count, Expression last)
    {
        var extra = wanted - count;
        if (last.HasMultipleResults)
        {
            extra = Math.Max(extra + 1, 0);
            SetResults(last, extra);
            if (extra > 1)
                Reserve(extra - 1);
            return;
        }
        if (last.Kind != Kind.Void)
            ToNextRegister(last);
        if (extra <= 0)
            return;
        var register = F.FreeRegister;
        Reserve(extra);
        EmitNil(register, extra);
    }

    private void Assignment(List<Expression> targets)
    {
        while (Accept(","))
        {
            var target = Primary();
            if (target.Kind == Kind.Local)
            {
                // The tables and indices of the targets before must not change
                var copy = F.FreeRegister;
                var isUsed = false;
                foreach (var other in targets.Where(t => t.Kind == Kind.Indexed))
                {
                    isUsed |= other.Info == target.Info || other.Index == target.Info;
                    other.Info = other.Info == target.Info ? copy : other.Info;
                    other.Index = other.Index == target.Info ? copy : other.Index;
                }
                if (isUsed)
                {
                    Emit(HksOp.Move, copy, target.Info, 0);
                    Reserve(1);
                }
            }
            targets.Add(target);
        }
        Expect("=");
        var (count, last) = ExpressionList();
        if (count == targets.Count)
        {
            Discharge(last);
            Store(targets[^1], last);
            targets.RemoveAt(targets.Count - 1);
        }
        else
        {
            Adjust(targets.Count, count, last);
            F.FreeRegister -= Math.Max(count - targets.Count, 0);
        }
        for (var i = targets.Count - 1; i >= 0; i--)
            Store(targets[i], new Expression(Kind.Fixed, F.FreeRegister - 1));
    }

    private void Return()
    {
        Position++;
        var (first, count) = (0, 0);
        if (!Is("end") && !Is("else") && !Is("elseif") && !Is("until") && !Is("") && !Is(";"))
        {
            (count, var last) = ExpressionList();
            first = F.Locals.Count;
            if (last.HasMultipleResults)
            {
                SetResults(last, MultipleResults);
                if (last.Kind == Kind.Call && count == 1)
                {
                    SetOp(last.Info, HksOp.TailCallI);
                    SetC(last.Info, 0);
                }
                count = MultipleResults;
            }
            else if (count == 1)
            {
                first = ToAnyRegister(last);
            }
            else
            {
                ToNextRegister(last);
            }
        }
        Emit(HksOp.Return, first, count + 1, 0);
    }
}

/// <summary>
/// Functions of random instructions of every kind that the C# knows, in orders that no compiler has. Most stay simple
/// enough for the decompiler.
/// </summary>
internal static class RandomInstructions
{
    private static readonly object[] Constants = ["x", "name", "f", "g", null, false, true, 0.0, 1.5, -3.0];

    private static readonly HksOp[] Calls = [HksOp.CallI, HksOp.Call, HksOp.CallIR1];

    public static byte[] File(Random random, int seed)
    {
        var isTame = seed % 4 != 0;
        var main = Function(random, isTame, seed % 3 != 0, 0);
        for (var i = 0; i < 3; i++)
            main.Functions.Add(Function(random, isTame, true, 1 + i));
        for (var at = 0; at < main.Code.Count; at++)
        {
            // The data moves the jumps after it by a few instructions, which is all right here
            if ((HksOp)(main.Code[at] >> 25) != HksOp.Closure)
                continue;
            var closure = main.Functions[(int)(main.Code[at] >> 8 & 0x1FFFF)];
            main.Code.InsertRange(at + 1, closure.UpValues.Select(_ => HksFunction.Encode(HksOp.Data, 1, 0, random.Next(6))));
        }
        return main.ToFile(false, true);
    }

    private static HksFunction Function(Random random, bool isTame, bool hasJumps, int id)
    {
        var f = new HksFunction { Name = $"Function{id}", ParameterCount = random.Next(3) };
        f.Constants.AddRange(Constants);
        for (var i = id == 0 ? 0 : random.Next(3); i > 0; i--)
            f.UpValues.Add($"up{i}");
        var registers = random.Next(3, 8);
        var code = f.Code;
        for (var i = 0; i < registers + (isTame ? 6 : 0); i++)
            code.Add(HksFunction.EncodeBx(i % 2 == 0 ? HksOp.LoadK : HksOp.GetGlobal, i, i % 3));
        var end = code.Count + new[] { 4, 8, 14, 25 }[random.Next(4)];
        while (code.Count < end)
            Add();
        for (var i = 0; i < registers; i += random.Next(1, 3))
            code.Add(HksFunction.EncodeBx(HksOp.SetGlobal, i, i % 3));
        code.Add(HksFunction.Encode(HksOp.Return, 0, 1, 0));
        for (var i = random.Next(8) - 3; i > 0; i--)
            f.Locals.Add(($"local{i}", random.Next(code.Count), code.Count));
        return f;

        int Register() => random.Next(registers);
        int Constant() => random.Next(Constants.Length);
        int Operand() => random.Next(2) == 0 ? Register() : 0x100 | Constant();
        int Count() => random.Next(isTame ? 1 : 0, 4);
        void Emit(HksOp op, int a, int b, int c) => code.Add(HksFunction.Encode(op, a, b, c));
        HksOp OneOf(params HksOp[] ops) => ops[random.Next(ops.Length)];

        void Jump(HksOp op = HksOp.Jmp, int a = 0)
        {
            var target = random.Next(7) == 0 ? random.Next(end + 1) : Math.Clamp(code.Count + random.Next(-3, 9), 0, end);
            code.Add(HksFunction.EncodeJump(op, a, target - code.Count - 1));
        }

        void Add()
        {
            var (x, y, operand, flag) = (Register(), Register(), Operand(), random.Next(2));
            switch (random.Next(hasJumps ? 0 : 6, 32))
            {
                case 0:
                    Emit(OneOf(HksOp.Eq, HksOp.Lt, HksOp.Le), flag, x, operand);
                    Jump();
                    break;
                case 1:
                    Emit(OneOf(HksOp.LtBk, HksOp.LeBk), flag, Constant(), y);
                    Jump();
                    break;
                case 2:
                    Emit(OneOf(HksOp.Test, HksOp.TestR1), x, 0, flag);
                    Jump();
                    break;
                case 3:
                    Jump();
                    break;
                case 4 when random.Next(3) == 0:
                    Jump(OneOf(HksOp.ForPrep, HksOp.ForLoop), x);
                    break;
                case 5 when random.Next(3) == 0:
                    Emit(HksOp.TForLoop, x, 0, random.Next(4));
                    Jump();
                    break;
                case 6 or 7:
                    Emit(Calls[random.Next(3)], x, Count(), Count());
                    break;
                case 8:
                    // f(g()) or return g()
                    Emit(Calls[random.Next(3)], x + 1, random.Next(1, 4), 0);
                    if (random.Next(4) > 0)
                        Emit(Calls[random.Next(3)], x, 0, random.Next(1, 4));
                    else
                        Emit(HksOp.Return, x + 1, 0, 0);
                    break;
                case 9:
                    Emit(HksOp.Self, x, y, operand);
                    break;
                case 10 when random.Next(4) == 0:
                    Emit(HksOp.Return, x, Count(), 0);
                    break;
                case 11:
                    Emit(OneOf(HksOp.GetTableS, HksOp.GetTable), x, y, operand);
                    break;
                case 12:
                    Emit(OneOf(HksOp.GetField, HksOp.GetFieldR1), x, y, Constant());
                    break;
                case 13:
                    Emit(HksOp.LoadBool, x, flag, hasJumps ? random.Next(4) / 3 : 0);
                    break;
                case 14:
                    Emit(OneOf(HksOp.SetField, HksOp.SetFieldR1), x, Constant(), operand);
                    break;
                case 15:
                    Emit(OneOf(HksOp.SetTableS, HksOp.SetTable), x, y, operand);
                    break;
                case 16:
                    Emit(HksOp.SetTableSBk, x, Constant(), operand);
                    break;
                case 17 when random.Next(4) == 0:
                    Emit(OneOf(HksOp.TailCallI, HksOp.TailCallIR1), x, random.Next(4), 0);
                    Emit(HksOp.Return, x, 0, 0);
                    break;
                case 18:
                    code.Add(HksFunction.EncodeBx(OneOf(HksOp.LoadK, HksOp.SetGlobal), x, Constant()));
                    break;
                case 19:
                    Emit(HksOp.LoadNil, x, x + random.Next(3), 0);
                    break;
                case 20 when f.UpValues.Count > 0:
                    Emit(OneOf(HksOp.GetUpVal, HksOp.SetUpVal, HksOp.SetUpValR1), x, random.Next(f.UpValues.Count), 0);
                    break;
                case 21 or 22:
                    Emit(HksOp.Add + 2 * random.Next(6), x, y, operand);
                    break;
                case 23:
                    Emit(HksOp.AddBk + 2 * random.Next(6), x, Constant(), y);
                    break;
                case 24:
                    Emit(HksOp.NewTable, x, 0, 0);
                    var count = random.Next(4);
                    if (count == 0)
                        Emit(HksOp.VarArg, x + 1, 0, 0);
                    for (var i = 1; i <= count; i++)
                        code.Add(HksFunction.EncodeBx(HksOp.LoadK, x + i, Constant()));
                    Emit(HksOp.SetList, x, count, random.Next(8) == 0 ? 2 : 1);
                    break;
                case 25:
                    Emit(OneOf(HksOp.Unm, HksOp.Not, HksOp.Len, HksOp.Move), x, y, 0);
                    break;
                case 26:
                    Emit(HksOp.Concat, x, x, x + random.Next(1, 3));
                    break;
                case 27 when id == 0:
                    code.Add(HksFunction.EncodeBx(HksOp.Closure, x, random.Next(3)));
                    break;
                case 28 when random.Next(2) == 0:
                    Emit(HksOp.VarArg, x, Count(), 0);
                    break;
                case 29:
                    code.Add(HksFunction.EncodeBx(HksOp.GetGlobalMem, x, Constant()));
                    Emit(HksOp.Data, 0, 0, 0);
                    break;
                default:
                    code.Add(HksFunction.EncodeBx(HksOp.SetGlobal, x, Constant()));
                    break;
            }
        }
    }
}

/// <summary>
/// Small functions around each instruction, with operands of every kind, around each pair of those that belong together,
/// and around a few longer sequences. The Rust test makes the same functions, so the fixture only has a hash for each.
/// </summary>
internal static class Instructions
{
    private const int RegisterCount = 6;

    private static readonly (int A, int B, int C)[] Operands =
    [
        (0, 1, 2), (1, 0, 0x100), (2, 2, 0x101), (3, 1, 1), (0, 0, 0), (1, 3, 0x103), (4, 5, 3), (2, 4, 0x104)
    ];

    /// <summary>Opcode, A, B, C</summary>
    private static readonly (HksOp Op, int A, int B, int C)[] Paired =
    [
        (HksOp.LoadBool, 1, 0, 0), (HksOp.LoadBool, 1, 1, 0), (HksOp.LoadNil, 2, 3, 0), (HksOp.LoadNil, 1, 1, 0),
        (HksOp.Data, 0, 0, 0), (HksOp.CallI, 1, 1, 0), (HksOp.CallI, 0, 0, 2), (HksOp.Return, 1, 0, 0),
        (HksOp.TailCallI, 0, 2, 0), (HksOp.VarArg, 2, 0, 0), (HksOp.SetList, 1, 0, 1), (HksOp.SetList, 1, 2, 2),
        (HksOp.NewTable, 1, 0, 0), (HksOp.SetField, 1, 0, 0x102), (HksOp.Self, 1, 0, 0x100), (HksOp.Move, 1, 0, 0)
    ];

    private static uint Bx(HksOp op, int a, int bx) => HksFunction.EncodeBx(op, a, bx);

    private static uint Jump(HksOp op, int a, int offset) => HksFunction.EncodeJump(op, a, offset);

    /// <summary>What only shows with several instructions, and the count of parameters in the file</summary>
    private static readonly (int ParameterCount, uint[] Code)[] Sequences =
    [
        // A jump to a closure that has an up-value
        (1, [
            Bx(HksOp.GetGlobal, 1, 0), HksFunction.Encode(HksOp.Test, 0, 0, 0), Jump(HksOp.Jmp, 0, 1),
            Bx(HksOp.SetGlobal, 0, 0), Bx(HksOp.Closure, 2, 1), Bx(HksOp.Data, 1, 1), Bx(HksOp.SetGlobal, 2, 2)
        ]),
        // for … in and for, then other variables in the registers of the loop's
        (1, [
            Bx(HksOp.GetGlobal, 1, 0), Bx(HksOp.GetGlobal, 2, 0), Bx(HksOp.GetGlobal, 3, 0), Jump(HksOp.Jmp, 0, 4),
            Bx(HksOp.GetGlobal, 6, 2), HksFunction.Encode(HksOp.Move, 7, 4, 0), HksFunction.Encode(HksOp.Move, 8, 5, 0),
            HksFunction.Encode(HksOp.CallI, 6, 3, 1), HksFunction.Encode(HksOp.TForLoop, 1, 0, 2), Jump(HksOp.Jmp, 0, -6),
            .. Reuse(5)
        ]),
        (1, [
            Bx(HksOp.LoadK, 1, 3), Bx(HksOp.GetGlobal, 4, 0), Bx(HksOp.SetGlobal, 4, 0), Bx(HksOp.SetGlobal, 4, 2),
            Bx(HksOp.LoadK, 2, 3), Bx(HksOp.LoadK, 3, 3), Jump(HksOp.ForPrep, 1, 3),
            Bx(HksOp.GetGlobal, 5, 2), HksFunction.Encode(HksOp.Move, 6, 4, 0), HksFunction.Encode(HksOp.CallI, 5, 2, 1),
            Jump(HksOp.ForLoop, 1, -4), .. Reuse(4)
        ]),
        // A value of false for several registers keeps them all in the block's range of registers
        (1, [
            Bx(HksOp.GetGlobal, 1, 0), Bx(HksOp.SetGlobal, 1, 2), HksFunction.Encode(HksOp.Test, 0, 0, 0), Jump(HksOp.Jmp, 0, 4),
            HksFunction.Encode(HksOp.LoadBool, 3, 0, 0), HksFunction.Encode(HksOp.LoadNil, 4, 5, 0), Bx(HksOp.GetGlobal, 1, 2),
            Bx(HksOp.SetGlobal, 1, 0)
        ]),
        // Comparisons turn around by the numbers of their constants, which the name after GETFIELD has none of
        (1, [
            HksFunction.Encode(HksOp.NewTable, 1, 0, 0), HksFunction.Encode(HksOp.SetField, 1, 0, 0x103),
            HksFunction.Encode(HksOp.Lt, 0, 1, 0x102), Jump(HksOp.Jmp, 0, 1), Bx(HksOp.SetGlobal, 0, 0)
        ]),
        (1, [
            Bx(HksOp.GetGlobal, 1, 2), HksFunction.Encode(HksOp.GetField, 1, 1, 0), HksFunction.Encode(HksOp.Lt, 0, 1, 0x101),
            Jump(HksOp.Jmp, 0, 1), Bx(HksOp.SetGlobal, 0, 0)
        ]),
        // A SELF and a loop whose own registers are parameters, which only a damaged file has
        (1, [HksFunction.Encode(HksOp.Self, 0, 0, 0x100), Bx(HksOp.GetGlobal, 3, 0), Bx(HksOp.SetGlobal, 3, 2)]),
        (3, [Jump(HksOp.ForPrep, 0, 2), Bx(HksOp.GetGlobal, 5, 0), Bx(HksOp.SetGlobal, 5, 2), Jump(HksOp.ForLoop, 0, -3)])
    ];

    private static uint[] Reuse(int last) =>
    [
        .. Enumerable.Range(1, last).Select(i => Bx(HksOp.GetGlobal, i, 0)),
        .. Enumerable.Range(1, last).SelectMany(i => new[] { Bx(HksOp.SetGlobal, i, 0), Bx(HksOp.SetGlobal, i, 2) })
    ];

    public static IEnumerable<byte[]> All()
    {
        for (var op = 0; op < 92; op++)
        {
            foreach (var (a, b, c) in Operands)
            {
                uint[] code = (HksOp)op switch
                {
                    // Followed by a jump over the next instruction
                    HksOp.Test or HksOp.TestR1 or HksOp.Eq or HksOp.Lt or HksOp.LtBk or HksOp.Le or HksOp.LeBk or HksOp.TForLoop =>
                        [HksFunction.Encode((HksOp)op, a, b, c), HksFunction.EncodeJump(HksOp.Jmp, 0, 1)],
                    // Also jumps back by more than 32767 instructions, which the C# takes for jumps ahead
                    HksOp.Jmp or HksOp.ForPrep or HksOp.ForLoop =>
                        [c < 0x100 ? HksFunction.EncodeJump((HksOp)op, a, b) : HksFunction.EncodeBx((HksOp)op, a, b)],
                    HksOp.GetGlobal or HksOp.GetGlobalMem or HksOp.SetGlobal or HksOp.LoadK =>
                        [HksFunction.EncodeBx((HksOp)op, a, b)],
                    // The second function has an up-value, and the other operands name none
                    HksOp.Closure when b == 1 =>
                        [HksFunction.EncodeBx(HksOp.Closure, a, 1), HksFunction.EncodeBx(HksOp.Data, 1, c)],
                    HksOp.Closure => [HksFunction.EncodeBx(HksOp.Closure, a, b)],
                    _ => [HksFunction.Encode((HksOp)op, a, b, c)]
                };
                for (var form = 0; form < 4; form++)
                    yield return File(form % 2 != 0, form < 2, a, code);
            }
        }
        foreach (var first in Paired)
        {
            foreach (var second in Paired)
            {
                uint[] code =
                [
                    HksFunction.Encode(first.Op, first.A, first.B, first.C),
                    HksFunction.Encode(second.Op, second.A, second.B, second.C)
                ];
                yield return File(false, true, 0, code);
                yield return File(true, true, 0, code);
            }
        }
        foreach (var (parameterCount, code) in Sequences)
        {
            yield return File(false, false, 0, code, parameterCount);
            yield return File(true, false, 0, code, parameterCount);
        }

        // Functions that end without a RETURN: a single DATA, and a LOADBOOL and LOADNIL, which stay as they are at the end
        var function = new HksFunction();
        function.Code.Add(HksFunction.Encode(HksOp.Data, 0, 0, 0));
        yield return function.ToFile(false, true);
        function.Code[0] = HksFunction.Encode(HksOp.LoadBool, 0, 0, 0);
        function.Code.Add(HksFunction.Encode(HksOp.LoadNil, 1, 2, 0));
        yield return function.ToFile(false, true);
        // With a local for the LOADBOOL only
        function.Code.Add(HksFunction.Encode(HksOp.Return, 0, 1, 0));
        function.Locals.Add(("a", 1, 3));
        yield return function.ToFile(false, true);
        // Any size of numbers but 8 is taken for 4
        function = new HksFunction();
        function.Constants.AddRange([1.5, "x"]);
        function.Code.AddRange([Bx(HksOp.LoadK, 0, 0), Bx(HksOp.SetGlobal, 0, 1), HksFunction.Encode(HksOp.Return, 0, 1, 0)]);
        var file = function.ToFile(false, true);
        file[10] = 9;
        yield return file;
    }

    /// <summary>
    /// A file whose function "x" has the instructions. If not all registers are set before, the first one that the
    /// instructions set shows how many parameters there are. With locals, one starts at each instruction.
    /// </summary>
    private static byte[] File(bool hasLocals, bool areSet, int register, uint[] instructions, int parameterCount = 1)
    {
        var f = new HksFunction { ParameterCount = parameterCount };
        f.Constants.AddRange(["x", DBNull.Value, "f", 1.5, true, null]);
        f.UpValues.AddRange(["up", "up"]);
        for (var i = 0; i < 2; i++)
        {
            var closure = new HksFunction();
            if (i > 0)
                closure.UpValues.Add("up");
            closure.Code.Add(HksFunction.Encode(HksOp.Return, 0, 1, 0));
            f.Functions.Add(closure);
        }
        for (var i = 0; areSet && i < RegisterCount; i++)
            f.Code.Add(HksFunction.EncodeBx(HksOp.GetGlobal, i, i % 2 * 2));
        f.Code.AddRange(instructions);
        for (var i = areSet ? 0 : register; i < (areSet ? RegisterCount : register + 1); i++)
            f.Code.Add(HksFunction.EncodeBx(HksOp.SetGlobal, i, i % 2 * 2));
        f.Code.Add(HksFunction.Encode(HksOp.Return, 0, 1, 0));
        for (var i = 0; hasLocals && i < f.Code.Count; i++)
        {
            f.Locals.Add(($"a{i}", i, f.Code.Count));
            f.Locals.Add(($"b{i}", i, f.Code.Count));
        }

        var main = new HksFunction();
        main.Constants.Add("x");
        main.Code.AddRange(
        [
            HksFunction.EncodeBx(HksOp.GetGlobal, 0, 0), HksFunction.EncodeBx(HksOp.GetGlobal, 1, 0),
            HksFunction.EncodeBx(HksOp.Closure, 2, 0), HksFunction.EncodeBx(HksOp.Data, 1, 0),
            HksFunction.EncodeBx(HksOp.Data, 1, 1), HksFunction.EncodeBx(HksOp.SetGlobal, 2, 0),
            HksFunction.Encode(HksOp.Return, 0, 1, 0)
        ]);
        main.Functions.Add(f);
        return main.ToFile(false, true);
    }
}
