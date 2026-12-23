using System.Buffers.Binary;
using System.Globalization;
using System.Text;
using System.Text.Json;
using LuaDecompilerCore;
using LuaDecompilerCore.LanguageDecompilers;
using LuaDecompilerCore.Utilities;

namespace Smithbox.Parity.ScriptLuadecPasses;

/// <summary>
/// The Lua 5.0 decompiler: .NET's hash collections, bytecode files, and the text and intermediate representation (IR) of
/// programs. The programs are an input: luadec_passes/programs.json has their bytecode, made with the application's
/// lua502.dll, because that only runs on Windows. Most of those in edge_programs.json were changed afterwards into what the
/// compiler doesn't make. Each is the smallest of many whose result depends on one certain condition of a pass.
/// </summary>
public sealed class ScriptLuadecPasses : IFixtureGenerator
{
    /// <summary>The C# decompiler doesn't end for these programs.</summary>
    private static readonly HashSet<string> EndlessPrograms = ["follow_circle", "repeat_until"];

    /// <summary>And for these of the damaged files.</summary>
    private static readonly HashSet<int> EndlessDamaged =
        [95, 99, 207, 233, 234, 323, 391, 540, 589, 688, 1015, 1052, 1169, 1640, 1885, 1933];

    /// <summary>The programs whose IR is kept in full. For all of them there is a hash after each pass.</summary>
    private static readonly string[] FullIr = ["numeric_for", "values"];

    private const int DamagedCount = 2000;

    public string Crate => "sb-lua";

    private sealed record Program(string Name, string Source, byte[] Bytecode);

    public void Generate(Fixtures fixtures)
    {
        // As the application does at its start
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var programs = Programs("programs.json");
        fixtures.Json("luadec_core/collections.json", Collections());
        fixtures.Json("luadec_core/lua_files.json", LuaFiles(programs));
        fixtures.Json("luadec_passes/expected.json", programs.Select(Decompile));
        fixtures.Json("luadec_passes/edge_expected.json", Programs("edge_programs.json").Select(Decompile));
        fixtures.Json("luadec_passes/ir.json", programs.Where(p => FullIr.Contains(p.Name)).ToDictionary(p => p.Name, p =>
            Decompile(Read(p.Bytecode), true).IrResults.ToDictionary(r => r.Pass, r => r.Ir)));
        fixtures.Json("luadec_passes/damaged.json", Damaged(programs));

        Program[] Programs(string name) => JsonSerializer.Deserialize<Program[]>(
            File.ReadAllText(Path.Join(fixtures.Directory, "luadec_passes", name)));
    }

    // Collections

    /// <summary>
    /// Random operations on sets and dictionaries, and the order of the items afterwards. An operation is a letter (a
    /// add, r remove, c clear, n go on with a copy) with its number.
    /// </summary>
    private static List<object> Collections()
    {
        var random = new Random(1);
        var cases = new List<object>();
        for (var i = 0; i < 40; i++)
        {
            var capacity = i % 3 == 0 ? random.Next(20) : 0;
            var range = random.Next(2, 60);
            var set = new HashSet<int>(capacity);
            var dictionary = new Dictionary<int, int>(capacity);
            var operations = new List<string>();
            var states = new List<string>();
            for (var n = random.Next(5, 80); n > 0; n--)
            {
                var item = random.Next(range);
                switch (random.Next(40))
                {
                    case 0:
                        operations.Add("c");
                        set.Clear();
                        dictionary.Clear();
                        break;
                    case 1:
                        operations.Add("n");
                        set = new HashSet<int>(set);
                        dictionary = new Dictionary<int, int>(dictionary);
                        break;
                    case < 20 when n % 30 < 15:
                        operations.Add($"r{item}");
                        set.Remove(item);
                        dictionary.Remove(item);
                        break;
                    default:
                        operations.Add($"a{item}");
                        set.Add(item);
                        dictionary[item] = n;
                        break;
                }
                if (n % 8 == 1)
                    states.Add($"{string.Join(' ', set)} | {string.Join(' ', dictionary.Select(e => $"{e.Key}:{e.Value}"))}");
            }
            cases.Add(new { Capacity = capacity, Operations = string.Join(' ', operations), States = states });
        }
        return cases;
    }

    // Files

    private static List<object> LuaFiles(Program[] programs)
    {
        var files = new List<object>();
        foreach (var program in programs.Where(p => p.Name is "text" or "closures"))
            files.Add(Describe(program.Name, program.Bytecode, true));
        // Other type codes of constants than the compiler's
        var random = new Random(2);
        for (var i = 0; i < 4; i++)
            files.Add(Describe($"lua50_{i}", RandomLua50(random), false));
        for (var i = 0; i < 6; i++)
            files.Add(Describe($"hks_{i}", RandomHks(random, i % 2 == 0), false));
        files.Add(Describe("odd_names", OddNames(), false));
        return files;
    }

    private static object Describe(string name, byte[] data, bool isProgram)
    {
        var file = Read(data);
        var h = file.LuaHeader;
        var functions = new List<object>();
        Walk(file.MainFunction);
        return new
        {
            Name = name,
            Data = isProgram ? null : Convert.ToBase64String(data),
            Version = file.Version,
            Header = string.Join(' ', new int[]
            {
                h.Version, h.Endianess, h.IntSize, h.LongSize, h.InstructionSize, h.OpSize, h.ASize, h.BSize, h.CSize,
                h.LuaNumberSize
            }),
            Functions = functions
        };

        void Walk(LuaFile.Function f)
        {
            functions.Add(new
            {
                Id = f.FunctionId,
                f.Name,
                f.Path,
                Numbers = string.Join(' ', new long[]
                {
                    f.LineDefined, f.NumUpValues, f.NumParams, f.NumSlots, f.IsVarArg, f.MaxStackSize, f.UpValuesCount
                }),
                Constants = f.Constants.Select(c => $"{c.Type} {(c.Type == LuaFile.Constant.ConstantType.TypeInt ? c.IntValue.ToString() : c.ToString())}"),
                Locals = f.Locals.Select(l => $"{l.Name} {l.Start} {l.End}"),
                LocalsAt = f.LocalMap.OrderBy(l => l.Key).Select(l => $"{l.Key}: {string.Join(' ', l.Value.Select(v => v.Name))}"),
                UpValueNames = f.UpValueNames.Select(u => u.Name),
                Children = string.Join(' ', f.ChildFunctions.Select(c => c.FunctionId)),
                Bytecode = Hash(f.Bytecode)
            });
            foreach (var child in f.ChildFunctions)
                Walk(child);
        }
    }

    /// <summary>A file whose functions can be read, but not run.</summary>
    private static byte[] RandomLua50(Random random)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        var shiftJis = Encoding.GetEncoding(932);
        var w = new BinaryWriter(new MemoryStream());
        w.Write([0x1B, (byte)'L', (byte)'u', (byte)'a', 0x50, 1, 4, 8, 4, 6, 8, 9, 9, 8]);
        w.Write(3.14159265358979E7);
        Function(0);
        return ((MemoryStream)w.BaseStream).ToArray();

        void Function(int depth)
        {
            Text(random.Next(3) == 0 ? null : "@前進.lua");
            w.Write(random.Next(100));
            w.Write((byte)random.Next(5));
            w.Write((byte)random.Next(5));
            w.Write((byte)random.Next(2));
            w.Write((byte)random.Next(50));
            List(6, () => w.Write(random.Next()));
            List(6, () =>
            {
                Text(new[] { "x", "(for index)", "変数", null }[random.Next(4)]);
                w.Write(random.Next(4));
                w.Write(random.Next(9));
            });
            List(3, () => Text("up"));
            List(9, () =>
            {
                var type = new byte[] { 0, 1, 3, 4, 0x13, 0x14, 7 }[random.Next(7)];
                w.Write(type);
                if (type == 1)
                    w.Write(random.Next(2) == 1);
                if (type == 3)
                    w.Write(random.NextDouble() * 1000);
                if (type is 4 or 0x14)
                    Text(random.Next(3) == 0 ? null : "ソ\n");
                if (type == 0x13)
                    w.Write(random.NextInt64());
            });
            List(depth < 3 ? 4 : 1, () => Function(depth + 1));
            List(5, () => w.Write(random.Next()));
        }

        void Text(string text)
        {
            if (text == null)
            {
                w.Write(0L);
                return;
            }
            var bytes = shiftJis.GetBytes(text);
            w.Write(bytes.Length + 1L);
            w.Write(bytes);
            w.Write((byte)0);
        }

        void List(int max, Action item)
        {
            var count = random.Next(max);
            w.Write(count);
            for (var i = 0; i < count; i++)
                item();
        }
    }

    /// <summary>
    /// A function of locals whose names have an odd character before or after a parenthesis. The names of the compiler's own
    /// variables begin with one, and LuaFile compares by the rules of a language.
    /// </summary>
    private static byte[] OddNames()
    {
        var w = new BinaryWriter(new MemoryStream());
        w.Write([0x1B, (byte)'L', (byte)'u', (byte)'a', 0x50, 1, 4, 8, 4, 6, 8, 9, 9, 8]);
        w.Write(3.14159265358979E7);
        w.Write(new byte[8 + 4 + 4 + 4]); // Name, line, numbers of a byte each, line numbers
        byte[] odd = [0x01, 0x09, 0x0B, 0x1F, 0x20, 0x7F, 0x80, 0xA0, 0xA1, 0xDE, 0xDF, 0xFF];
        byte[][] names =
        [
            .. odd.Select(b => new[] { b, (byte)'(', (byte)'x' }),
            .. odd.Select(b => new[] { (byte)'(', b, (byte)'x' })
        ];
        w.Write(names.Length);
        for (var i = 0; i < names.Length; i++)
        {
            w.Write(names[i].Length + 1L);
            w.Write([.. names[i], 0]);
            w.Write(i);
            w.Write(i + 1);
        }
        w.Write(new byte[4 * 4]); // Names of upvalues, constants, functions, instructions
        return ((MemoryStream)w.BaseStream).ToArray();
    }

    /// <summary>A Havok Script file, which is big endian. The functions start at 0xEE.</summary>
    private static byte[] RandomHks(Random random, bool isDouble)
    {
        var bytes = new List<byte>
        {
            0x1B, (byte)'L', (byte)'u', (byte)'a', 0x51, 0x0E, 0, 4, 8, 4, (byte)(isDouble ? 8 : 4), 0
        };
        while (bytes.Count < 0xEE)
            bytes.Add((byte)random.Next(256));
        Function(0);
        return bytes.ToArray();

        void Function(int depth)
        {
            Int(random.Next());
            Int(random.Next(5));
            bytes.Add((byte)random.Next(5));
            Int(random.Next(50));
            Int(random.Next());
            var code = random.Next(6);
            Int(code);
            while (bytes.Count % 4 != 0)
                bytes.Add(0);
            for (var i = 0; i < code; i++)
                Int(random.Next());
            List(random.Next(9), true, () =>
            {
                var type = new byte[] { 0, 1, 3, 4 }[random.Next(4)];
                bytes.Add(type);
                if (type == 1)
                    bytes.Add((byte)random.Next(2));
                if (type == 3 && isDouble)
                    Long(BitConverter.DoubleToInt64Bits(random.NextDouble() * 1000));
                else if (type == 3)
                    Int(BitConverter.SingleToInt32Bits(random.NextSingle() * 1000));
                if (type == 4)
                    Text(random.Next(4) == 0 ? null : "ソ\n");
            });
            Int(random.Next());
            Int(random.Next());
            var locals = random.Next(5);
            var upValues = random.Next(4);
            Int(locals);
            Int(upValues);
            Int(random.Next());
            Int(random.Next());
            Text(random.Next(2) == 0 ? null : "C:\\前進.hks");
            Text(random.Next(2) == 0 ? null : "Update");
            List(code, false, () => Int(random.Next()));
            List(locals, false, () =>
            {
                Text(new[] { "x", "(for index)", "変数", null }[random.Next(4)]);
                Int(random.Next(4));
                Int(random.Next(9));
            });
            List(upValues, false, () => Text("up"));
            List(random.Next(depth < 3 ? 4 : 1), true, () => Function(depth + 1));
        }

        void Int(int value)
        {
            var span = new byte[4];
            BinaryPrimitives.WriteInt32BigEndian(span, value);
            bytes.AddRange(span);
        }

        void Long(long value)
        {
            var span = new byte[8];
            BinaryPrimitives.WriteInt64BigEndian(span, value);
            bytes.AddRange(span);
        }

        void Text(string text)
        {
            var encoded = text == null ? [] : Encoding.UTF8.GetBytes(text);
            Long(text == null ? 0 : encoded.Length + 1);
            bytes.AddRange(encoded);
            if (text != null)
                bytes.Add(0);
        }

        void List(int count, bool hasCount, Action item)
        {
            if (hasCount)
                Int(count);
            for (var i = 0; i < count; i++)
                item();
        }
    }

    // Decompiling

    private static LuaFile Read(byte[] data) => new(new BinaryReaderEx(false, new MemoryStream(data)));

    /// <summary>As LuaDecompile.ToText does it, without the readable names</summary>
    private static DecompilationResult Decompile(LuaFile file, bool dumpIr)
    {
        var options = new DecompilationOptions { CatchPassExceptions = true };
        if (dumpIr)
            options.DumpIrPasses = new HashSet<string> { "all" };
        var main = new LuaDecompilerCore.IR.Function(file.MainFunction.FunctionId);
        return new LuaDecompiler(options).DecompileLuaFunction(new Lua50Decompiler(), main, file.MainFunction);
    }

    private static object Decompile(Program program)
    {
        if (EndlessPrograms.Contains(program.Name))
            return new { program.Name, Text = (string)null, Error = (string)null, IrHashes = "" };
        var result = Decompile(Read(program.Bytecode), true);
        return new
        {
            program.Name,
            Text = result.DecompiledSource?.Replace("\r\n", "\n"),
            Error = ErrorOf(result),
            IrHashes = string.Join(' ', result.IrResults.Select(r => Hash(Encoding.UTF8.GetBytes($"{r.Pass}\n{r.Ir}"))))
        };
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
    private static List<string> Damaged(Program[] programs)
    {
        var random = new Lcg { State = 1 };
        programs = programs.Where(p => p.Bytecode.Length < 3000).ToArray();
        var results = new List<string>();
        for (var i = 0; i < DamagedCount; i++)
        {
            var data = programs[random.Below(programs.Length)].Bytecode.ToArray();
            if (random.Below(40) == 0)
                data = data[..random.Below(data.Length)];
            for (var n = random.Below(3); n >= 0 && data.Length > 0; n--)
            {
                var at = random.Below(data.Length);
                data[at] = random.Below(3) == 0 ? (byte)random.Below(256) : (byte)(data[at] ^ 1 << random.Below(8));
            }
            results.Add(EndlessDamaged.Contains(i) ? "endless" : ResultOf(data));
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
        if (file.Version != LuaFile.LuaVersion.Lua50)
            return "version";
        try
        {
            var result = Decompile(file, false);
            return result.DecompiledSource != null
                ? $"text {Hash(Encoding.UTF8.GetBytes(result.DecompiledSource.Replace("\r\n", "\n")))}"
                : $"error {Hash(Encoding.UTF8.GetBytes(ErrorOf(result)))}";
        }
        catch
        {
            return "print";
        }
    }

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
    private static string Hash(byte[] data)
    {
        var hash = 2166136261;
        foreach (var b in data)
            hash = (hash ^ b) * 16777619;
        return hash.ToString("x8");
    }
}
