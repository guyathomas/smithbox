using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The game file check: state machines, with 64-bit numbers, and with 32-bit ones as in the first release of Dark Souls II.</summary>
public sealed class GameReadEsd : IFixtureGenerator
{
    private const string Name = "t000001000.esd";
    private const int Start = 0x6C;

    public string Crate => "sb-gameread";

    /// <summary>A file with state machines, with where its parts are</summary>
    private readonly struct Machines(byte[] data, bool wide)
    {
        public int Size => wide ? 8 : 4;
        private int[] Sizes => wide ? [0x20, 0x48, 0x38, 0x18, 0x10] : [0x10, 0x24, 0x1C, 0x10, 8];

        /// <summary>Changes a number or an offset, which are all as large</summary>
        public void Set(int at, long value)
        {
            if (wide) BinaryPrimitives.WriteInt64LittleEndian(data.AsSpan(at), value);
            else BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(at), (int)value);
        }

        public long Get(int at) => wide ? BinaryPrimitives.ReadInt64LittleEndian(data.AsSpan(at)) : Int(at);
        public int Int(int at) => BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(at));
        public void Int(int at, int value) => BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(at), value);
        public void Bytes(int at, params byte[] bytes) => bytes.CopyTo(data, at);

        private int Record(int list, int i)
        {
            var at = Start + Int(0x1C) * Int(0x20);
            for (var before = 0; before < list; before++) at += Int(0x28 + before * 8) * Sizes[before];
            return at + i * Sizes[Math.Min(list, 4)];
        }

        public int Machine(int i) => Record(0, i);
        public int State(int i) => Record(1, i);
        public int Condition(int i) => Record(2, i);
        public int Command(int i) => Record(3, i);
        public int Argument(int i) => Record(4, i);
        public int Link(int i) => Record(5, 0) + i * Size;

        /// <summary>Where an argument's expression is</summary>
        public int Expression(int argument) => Start + (int)Get(Argument(argument));
    }

    private static readonly (string Name, Action<Machines> Edit)[] Edits =
    [
        ("another first number", m => m.Int(4, 2)),
        ("another version", m => m.Int(8, 9)),
        ("a header of another size", m => m.Int(0x10, 0x50)),
        ("more data than there is", m => m.Int(0x14, 0x7FFFFFFF)),
        ("more in the first part than there is", m => m.Int(0x20, -1)),
        ("machines of another size", m => m.Int(0x24, 1)),
        ("more commands than fit", m => m.Int(0x40, 0x1000)),
        ("links in another place", m => m.Int(0x4C, 0)),
        ("two machines with one ID", m => m.Set(m.Machine(1), m.Get(m.Machine(0)))),
        ("a machine without states", m => m.Set(m.Machine(0) + m.Size * 2, 0)),
        ("a machine with states between others", m => m.Set(m.Machine(0) + m.Size, m.Get(m.Machine(0) + m.Size) + 4)),
        ("a machine with its first state outside", m => m.Set(m.Machine(1) + m.Size * 3, 0x7FFFFFF0)),
        ("a state with conditions outside", m => m.Set(m.State(0) + m.Size, 0)),
        ("a state with commands outside", m => m.Set(m.State(0) + m.Size * 3, 0)),
        ("a link to no condition", m => m.Set(m.Link(0), 3)),
        ("a condition inside itself", m => m.Set((int)m.Get(m.Condition(0) + m.Size * 3) + Start, m.Condition(0) - Start)),
        ("a condition to no state", m => m.Set(m.Condition(0), 5)),
        ("a condition without an expression", m => m.Set(m.Condition(0) + m.Size * 5, -1)),
        ("a condition with an expression outside", m => m.Set(m.Condition(0) + m.Size * 5, 0x7FFFFFF0)),
        ("a command in bank 0", m => m.Int(m.Command(0), 0)),
        ("a command in bank 4 with one argument", m => { m.Int(m.Command(0), 4); m.Set(m.Command(0) + 8 + m.Size, 1); }),
        ("a command with arguments outside", m => m.Set(m.Command(0) + 8, 1)),
        ("a call of a missing machine", m => { m.Int(m.Command(0), 6); m.Int(m.Command(0) + 4, 77); }),
        ("a call of a missing machine with a negative ID", m => { m.Int(m.Command(0), 6); m.Int(m.Command(0) + 4, -5); }),
        ("an expression without an end", m => m.Bytes(m.Expression(0) + 1, 0x41)),
        ("an operation no game has", m => m.Bytes(m.Expression(0), 0xBB)),
        ("another operation no game has", m => m.Bytes(m.Expression(0), 0xBC)),
        ("an operation with too few values", m => m.Bytes(m.Expression(0), 0x8D)),
    ];

    /// <summary>The same rules, broken in another way</summary>
    private static readonly (string Name, Action<Machines> Edit)[] MoreEdits =
    [
        ("so much in the first part that its size overflows", m => { m.Int(0x1C, -1); m.Int(0x20, -1); m.Int(0x50, 0); }),
        ("states of another size", m => m.Int(0x2C, 1)),
        ("fewer conditions than none", m => m.Int(0x38, -1)),
        ("more arguments than fit", m => m.Int(0x48, 0x1000)),
        ("fewer links than none", m => m.Int(0x50, -1)),
        ("a machine with more states than there are", m => m.Set(m.Machine(0) + m.Size * 2, 100)),
        // The second state is only in the list of all states then, and has conditions outside
        ("a machine that starts in a state that isn't its own", m =>
        {
            m.Set(m.Machine(0) + m.Size * 2, 1);
            m.Set(m.Machine(0) + m.Size * 3, m.State(1) - Start);
            m.Set(m.State(1) + m.Size, 5);
        }),
        // The call that is already in the file finds its machine
        ("more calls of a missing machine than a report keeps", m =>
        {
            var commands = m.Int(0x40);
            for (var i = 0; i < commands; i++)
                if (m.Int(m.Command(i)) != 6) { m.Int(m.Command(i), 6); m.Int(m.Command(i) + 4, 77); }
            for (var i = 0; i < 6; i++)
            {
                var list = m.State(i / 3) + m.Size * (3 + i % 3 * 2);
                m.Set(list, m.Command(0) - Start);
                m.Set(list + m.Size, commands);
            }
        }),
        ("a state with too many conditions", m => m.Set(m.State(0) + m.Size * 2, 100)),
        ("a condition with commands outside", m => m.Set(m.Condition(0) + m.Size, 5)),
        ("a command in bank 5 without arguments", m => { m.Int(m.Command(0), 5); m.Set(m.Command(0) + 8 + m.Size, 0); }),
        ("a command with fewer arguments than none", m => m.Set(m.Command(0) + 8 + m.Size, -1)),
    ];

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "esd");
        var wide = group.File("wide.esd", NewEsd(true, 3));
        var narrow = group.File("narrow.esd", NewEsd(false, 2));
        byte[][] full = [.. Enumerable.Repeat(One, 62)];
        var wideArguments = group.File("wide_arguments.esd", NewEsd(true, 3, full));
        var narrowArguments = group.File("narrow_arguments.esd", NewEsd(false, 2, full[..32]));

        void Edit(Game game, string path, string name, Action<Machines> edit) =>
            group.Add<EsdGameReader>(name, game, Name, path, d => edit(new Machines(d, path != narrow && path != narrowArguments)));

        (Game Game, int Version)[] games = [(Game.ER, 3), (Game.NR, 3), (Game.AC6, 3), (Game.SDT, 3), (Game.DS3, 3), (Game.DS1R, 1), (Game.DS2S, 2), (Game.DS2, 2)];
        foreach (var (game, version) in games)
        {
            void Version(Machines m) { m.Int(8, version); m.Int(0xC, version); }
            Edit(game, game == Game.DS2 ? narrow : wide, "no problem", Version);
            if (version != 3) Edit(game, wide, "the version of another game", _ => { });
            if (version == 2) Edit(game, game == Game.DS2 ? wide : narrow, "the numbers of the other release", Version);

            // The most arguments a game has room for, and one more
            var most = GameReadProfile.For(game).EsdMaxArguments;
            (int Bank, int Count)[] counts = [(1, most + 1), (1, most), (5, most + 1), (5, most + 2), (7, most + 1)];
            foreach (var (bank, count) in game is Game.ER or Game.DS2 ? counts : counts[..1])
                Edit(game, game == Game.DS2 ? narrowArguments : wideArguments, $"{count} arguments in bank {bank}", m =>
                {
                    Version(m);
                    m.Int(m.Command(0), bank);
                    m.Set(m.Command(0) + 8 + m.Size, count);
                });
        }
        foreach (var (name, edit) in Edits)
        {
            Edit(Game.ER, wide, name, edit);
            Edit(Game.DS2, narrow, name, edit);
        }
        foreach (var (name, edit) in MoreEdits) Edit(Game.ER, wide, name, edit);

        group.Add<EsdGameReader>("shorter than its header", Game.ER, Name, wide, d => d[..0x6B]);
        group.Add<EsdGameReader>("another name", Game.ER, "t000001000.bin", wide);
        group.Add<EsdGameReader>("a name in capitals", Game.ER, "T000001000.ESD", wide);
        group.Add<EsdGameReader>("a file of text, which the game has", Game.DS3, "dummy.esd", wide, _ => "dummy"u8.ToArray());
        group.Add<EsdGameReader>("an old version, which the game has", Game.DS3, "t200701.esd", wide, d => { d[8] = d[0xC] = 1; });

        void Expressions(string name, string file, params byte[][] expressions) =>
            group.Add<EsdGameReader>(name, Game.ER, Name, group.File($"{file}.esd", NewEsd(true, 3, expressions)));
        byte[] Times(int count, byte value) => [.. Enumerable.Repeat(value, count)];
        Expressions("as many values as there is room for", "values_64", [.. Times(64, 0x40), .. Times(63, 0x8C), 0xA1]);
        Expressions("one value too many", "values_65", [.. Times(65, 0x40), .. Times(64, 0x8C), 0xA1]);
        Expressions("a text", "texts", [0xA5, 0x41, 0, 0xA1, 0, 0, 0, 0xA1], [0xA5, 0, 0, 0xA1], [0xA5, 0x41, 0x41, 0x41, 0xA1], [0xA5, 0x41, 0xA1]);
        // Each operation with this many values before it. The bytes that belong to it would themselves need two values
        byte[] Operation(int op, int values) =>
            [.. Times(values, 0x41), (byte)op, .. op switch { 0x80 or 0x82 => Times(4, 0x8C), 0x81 => Times(8, 0x8C), 0xA5 => [0x8C, 0x8C, 0, 0], _ => [] }, 0xA1];
        byte[][] Operations(int from, int to, int values) => [.. Enumerable.Range(from, to - from).Select(op => Operation(op, values))];
        Expressions("operations on nothing", "operations_0a", Operations(0x7F, 0x96, 0));
        Expressions("more operations on nothing", "operations_0b", Operations(0x96, 0xBD, 0));
        Expressions("operations on one value", "operations_1", Operations(0x7F, 0xBD, 1));
        Expressions("functions with one argument too few", "functions_few", [.. Enumerable.Range(0, 8).Select(arguments => Operation(0x84 + arguments, arguments))]);
        Expressions("functions with enough arguments", "functions", [.. Enumerable.Range(0, 8).Select(arguments => Operation(0x84 + arguments, arguments + 1))]);

        const string scripts = "sb-scripts/esd";
        group.Add<EsdGameReader>("no machines", Game.ER, Name, $"{scripts}/long_3_empty.bin");
        foreach (var (game, path, count) in new[]
        {
            (Game.ER, wide, 300), (Game.DS2, narrow, 300), (Game.DS3, $"{scripts}/long_3_0.bin", 100), (Game.NR, $"{scripts}/long_3_1.bin", 100),
            (Game.DS1R, $"{scripts}/long_1_2.bin", 50), (Game.DS2S, $"{scripts}/long_2_0.bin", 100), (Game.DS2, $"{scripts}/short_2_1.bin", 100),
        })
            group.Fuzz<EsdGameReader>(game, Name, path, count);
        group.Save();
    }

    private static readonly byte[] One = [0x41, 0xA1];

    /// <summary>Two machines, one with conditions inside others. The arguments are those of the first command.</summary>
    private static byte[] NewEsd(bool isLong, int version, params byte[][] arguments)
    {
        if (arguments.Length == 0) arguments = [One, [0x82, 1, 0, 0, 0, 0xA1]];
        ESD.CommandCall Command(int bank, int id, params byte[][] arguments) => new(bank, id, arguments);

        var last = new ESD.Condition { TargetState = 0, Evaluator = [0x41, 0x84, 0x41, 0x95, 0xA1] };
        var inner = new ESD.Condition { TargetState = 1, Evaluator = [0x41, 0x42, 0x8C, 0xA1], PassCommands = [Command(1, 11, One)], Subconditions = [last] };
        var outer = new ESD.Condition { Evaluator = One, Subconditions = [inner, last] };
        var esd = new ESD(isLong, version) { Name = "t000001000" };
        esd.StateGroups[1] = new()
        {
            [0] = new() { Conditions = [outer], EntryCommands = [Command(1, 10, arguments), Command(5, 20, One)] },
            [1] = new() { Conditions = [last], ExitCommands = [Command(4, 30, One, One)], WhileCommands = [Command(6, int.MinValue + 2, One)] },
        };
        esd.StateGroups[int.MinValue + 2] = new() { [0] = new() { Conditions = [new() { Evaluator = One }] } };
        return esd.Write();
    }
}
