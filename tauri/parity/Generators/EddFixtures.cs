using System.Text;
using SoulsFormats;
using Files = Smithbox.Parity.FormatFixtures<SoulsFormats.EDD>;

namespace Smithbox.Parity;

/// <summary>
/// ESD descriptions (EDD), which C# only reads: the files are made here, in the layout it reads. Both versions, with
/// 32-bit and 64-bit offsets.
/// </summary>
public sealed class EddFixtures : IFixtureGenerator
{
    public string Crate => "sb-scripts";

    public void Generate(Fixtures fixtures)
    {
        var files = new Files(fixtures, "edd", Values);
        foreach (var version in new[] { 1, 2 })
        {
            foreach (var isLong in new[] { false, true })
            {
                var name = $"v{version}_{(isLong ? "long" : "short")}";
                files.Save(name, Build(version, isLong, 5), canWrite: false);
                files.Save($"{name}_empty", Build(version, isLong, 0), canWrite: false);
            }
        }
        // An even number of commands needs no padding
        files.Save("v2_long_aligned", Build(2, true, 6), canWrite: false);
        files.SaveDamaged(new Random(2), 100, edd => Encoding.UTF8.GetBytes(Text(edd)));
    }

    private static readonly string[] Strings =
        ["Machine", "はじめ", "", "GetDistance", "SetFlag", "Param A", "パラメータ😀", "Wait", "End"];

    private static readonly string[] Names = ["function", "condition", "command spec", "command", "pass", "state", "machine"];

    /// <summary>
    /// Two machines, the first with two states, and as many commands as given, or a file with nothing in it for none.
    /// The parts are written twice: the second time with the offsets found the first time.
    /// </summary>
    private static byte[] Build(int version, bool isLong, int commandCount)
    {
        var offsets = Names.ToDictionary(n => n, _ => 0L);
        Build(version, isLong, commandCount, offsets);
        return Build(version, isLong, commandCount, offsets);
    }

    private static byte[] Build(int version, bool isLong, int commandCount, Dictionary<string, long> offsets)
    {
        bool full = commandCount > 0;
        int Either(int longValue, int shortValue) => isLong ? longValue : shortValue;
        int Count(int count) => full ? count : 0;
        int stringCount = Count(Strings.Length);

        var bw = new BinaryWriterEx(false) { VarintLong = isLong };
        bw.WriteASCII(isLong ? "fsSL" : "fSSL");
        bw.WriteInt32s([1, version, version, 0x7C]);
        bw.ReserveInt32("DataSize1");
        bw.WriteInt32s([11, Either(0x58, 0x34), 1, Either(0x10, 8), stringCount, 4, 0, 8, Count(2)]);
        bw.WriteInt32s([Either(0x10, 8), Count(3), Either(0x10, 8), 0, Either(0x18, 0x10), Count(2), 4, commandCount]);
        bw.WriteInt32s([Either(0x10, 8), Count(2), Either(0x78, 0x3C), Count(3), Either(0x48, 0x30), Count(2)]);
        bw.WriteInt32s([0x1234, 0, 0x1234, 77]);
        bw.ReserveInt32("DataSize2");
        bw.WriteInt32(0);
        bw.ReserveInt32("DataSize3");
        bw.WriteInt32(0);

        long start = bw.Position;
        void Start(string name) => offsets[name] = bw.Position - start;
        void Varints(params long[] values)
        {
            foreach (var value in values)
                bw.WriteVarint(value);
        }

        Varints(0, offsets["command spec"], Count(2), offsets["function"], Count(2), offsets["machine"]);
        bw.WriteInt32(Count(2));
        bw.WriteInt32s([5, 6, 7, 8]);
        if (isLong)
            bw.WriteInt32(0);
        Varints(Either(0x58, 0x34), stringCount);
        for (int i = 0; i < stringCount; i++)
        {
            bw.ReserveVarint($"String{i}");
            bw.WriteVarint(Strings[i].Length);
        }

        void Data()
        {
            Start("function");
            for (int i = 0; i < 2; i++)
            {
                bw.WriteInt32(100 + i);
                bw.WriteInt16((short)(3 + i));
                bw.WriteBytes([(byte)i, (byte)(9 - i)]);
            }
            Start("condition");
            for (int i = 0; i < 3; i++)
                Varints(-1, 0);
            Start("command spec");
            for (int i = 0; i < 2; i++)
            {
                Varints(isLong ? 0x500000000 + i : 5 + i, -1);
                bw.WriteInt32(0);
                bw.WriteInt16((short)(7 + i));
                bw.WriteInt16((short)(-i));
            }
            Start("command");
            for (int i = 0; i < commandCount; i++)
            {
                bw.WriteInt16((short)(i % Strings.Length));
                bw.WriteBytes([1, 0xFF]);
            }
            if (isLong)
                bw.PadRelative(start, 8);
            // One command and none
            Start("pass");
            Varints(offsets["command"] + 4 * 4, 1);
            Varints(0, 0);

            Start("state");
            long Command(int i) => offsets["command"] + i * 4;
            long Name(int i) => offsets["function"] + 4 + i * 8;
            // Entry, exit, while, pass and conditions. A state's name is an index anywhere in the data
            Varints(1, Name(0), 1, Command(0), 2, Command(2), 1, Command(3), 1, offsets["pass"], 2);
            Varints(offsets["condition"], 2, -1, 0);
            Varints(isLong ? -2 : 2, Name(1), 1, 0, 0, 0, 0, Command(5), commandCount - 5, 0, 0, 0, 0, -1, 0);
            Varints(9, Name(1), 1, 0, 0, 0, 0, 0, 0, 0, 0, offsets["condition"] + 2 * 2 * bw.VarintSize, 1, -1, 0);

            Start("machine");
            for (int i = 0; i < 2; i++)
            {
                bw.WriteInt32(1000 + i);
                bw.WriteInt16((short)i);
                bw.WriteInt16((short)(20 + i));
                if (version >= 2)
                {
                    // One index, or ten of which only the first 8 are read
                    bw.WriteVarint(i == 0 ? offsets["function"] + 4 : offsets["parameters"]);
                    bw.WriteVarint(i == 0 ? 1 : 10);
                }
                else
                {
                    bw.WriteInt16s([5, 6, -1, -1, (short)i, -1, -1, 2]);
                }
                Varints(-1, 0, -1, 0);
                int stateSize = 15 * bw.VarintSize;
                Varints(offsets["state"] + i * 2 * stateSize, 2 - i);
            }
            Start("parameters");
            bw.WriteInt16s([5, 6, -1, 5, 6, 5, 6, 5, 5000, 5000]);
        }

        offsets.TryAdd("parameters", 0);
        if (full)
            Data();
        for (int i = 0; i < stringCount; i++)
        {
            bw.FillVarint($"String{i}", bw.Position - start);
            bw.WriteUTF16(Strings[i], true);
        }
        for (int i = 1; i <= 3; i++)
            bw.FillInt32($"DataSize{i}", (int)(bw.Position - start));
        return bw.FinishBytes();
    }

    private static IEnumerable<object> Commands(IEnumerable<EDD.CommandDesc> commands) => commands.Select(c => new { name = c.Name });

    private static object Values(EDD edd) => new
    {
        long_format = edd.LongFormat,
        version = edd.Version,
        function_specs = edd.FunctionSpecs.Select(f => new { id = f.ID, name = f.Name, unk06 = f.Unk06, unk07 = f.Unk07 }),
        command_specs = edd.CommandSpecs.Select(c => new { id = c.ID, name = c.Name, unk0e = c.Unk0E }),
        machines = edd.Machines.Select(m => new
        {
            id = m.ID,
            name = m.Name,
            unk06 = m.Unk06,
            param_names = m.ParamNames,
            states = m.States.Select(s => new
            {
                id = s.ID,
                name = s.Name,
                entry_commands = Commands(s.EntryCommands),
                exit_commands = Commands(s.ExitCommands),
                while_commands = Commands(s.WhileCommands),
                pass_commands = s.PassCommands.Select(p => new { pass_commands = Commands(p.PassCommands) }),
                condition_count = s.Conditions.Count
            })
        }),
        unk80 = edd.Unk80,
        unk_b0 = edd.UnkB0
    };

    /// <summary>Everything in the file, as the test puts it together too.</summary>
    private static string Text(EDD edd)
    {
        string Join(IEnumerable<EDD.CommandDesc> commands) => string.Concat(commands.Select(c => c.Name + ","));
        var text = new StringBuilder();
        text.Append($"{edd.LongFormat} {edd.Version} {edd.Unk80} {string.Join(' ', edd.UnkB0)}\n");
        foreach (var f in edd.FunctionSpecs)
            text.Append($"{f.ID} {f.Name} {f.Unk06} {f.Unk07}\n");
        foreach (var c in edd.CommandSpecs)
            text.Append($"{c.ID} {c.Name} {c.Unk0E}\n");
        foreach (var m in edd.Machines)
        {
            text.Append($"{m.ID} {m.Name} {m.Unk06} {string.Join(',', m.ParamNames.Select(p => p ?? "-"))}\n");
            foreach (var s in m.States)
            {
                text.Append($"{s.ID} {s.Name} {Join(s.EntryCommands)}/{Join(s.ExitCommands)}/{Join(s.WhileCommands)}/");
                text.Append($"{string.Concat(s.PassCommands.Select(p => Join(p.PassCommands) + ";"))} {s.Conditions.Count}\n");
            }
        }
        return text.ToString();
    }
}
