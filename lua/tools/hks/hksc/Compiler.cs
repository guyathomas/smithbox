using System.Globalization;
using System.Text;
using LuaDecompilerCore;
using LuaDecompilerCore.LanguageDecompilers;
using LuaDecompilerCore.Utilities;

namespace Smithbox.Parity.ScriptLuadecHks;

/// <summary>The instructions of Havok Script that the compiler below emits, or that stand for a group of others</summary>
internal enum HksOp
{
    GetField = 0, Test = 1, CallI = 2, CallC = 3, Eq = 4, EqBk = 5, GetGlobal = 6, Move = 7, Self = 8, Return = 9,
    GetTableS = 10, GetTable = 12, LoadBool = 13, TForLoop = 14, SetField = 15, SetTableS = 16, SetTableSBk = 17,
    SetTable = 20, SetTableBk = 21, TailCallI = 22, TailCallC = 23, LoadK = 25, LoadNil = 26, SetGlobal = 27, Jmp = 28,
    Call = 30, GetUpVal = 38, SetUpVal = 39, Add = 40, AddBk = 41, Sub = 42, Mul = 44, Div = 46, Mod = 48, Pow = 50,
    PowBk = 51, NewTable = 52, Unm = 53, Not = 54, Len = 55, Lt = 56, LtBk = 57, Le = 58, LeBk = 59, Concat = 60,
    TestSet = 61, ForPrep = 62, ForLoop = 63, SetList = 64, Close = 65, Closure = 66, VarArg = 67, TailCallIR1 = 68,
    CallIR1 = 69, SetUpValR1 = 70, TestR1 = 71, NotR1 = 72, GetFieldR1 = 73, SetFieldR1 = 74, NewStruct = 75, Data = 76,
    GetGlobalMem = 91, Last = 91
}

/// <summary>A compiled function, and how a file stores it</summary>
internal sealed class HksFunction
{
    public string Name;
    public int ParameterCount;
    public bool IsVarArg;
    public readonly List<uint> Code = [];
    /// <summary>null, bool, double, or string with a byte in each char</summary>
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
        bytes.AddRange(new byte[0xEE - bytes.Count]);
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
            Unknown = Chance(3), HasClose = Chance(15), Plain = Chance(15), CountsUsedParameters = Chance(50), LateLoopVariables = Chance(50),
            ExactVarArg = Chance(30), NilAtStart = Chance(70)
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
                while (i < s.Length && (char.IsAsciiLetterOrDigit(s[i]) || s[i] == '.' || (s[i] is '-' or '+' && s[i - 1] == 'e')))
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
                        text.Append(s[i] switch { 'n' => '\n', 't' => '\t', 'r' => '\r', 'v' => '\v', 'f' => '\f', var other => other });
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
            throw new FormatException($"'{symbol}' expected near {string.Join(' ', Tokens.Skip(Position - 3).Take(6).Select(t => t.Text))}");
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
        // There is no TESTSET, so a value of "and" or "or" has to be where it was tested
        if (!Options.Unknown && e.HasJumps && register != F.FreeRegister && register != F.FreeRegister - 1)
        {
            ToNextRegister(e);
            Free(e);
        }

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
