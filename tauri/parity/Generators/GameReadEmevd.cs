using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The game file check: event files, with 64-bit offsets, and with 32-bit ones as in Dark Souls Remastered.</summary>
public sealed class GameReadEmevd : IFixtureGenerator
{
    private const string Name = "m10_00_00_00.emevd";

    public string Crate => "sb-gameread";

    /// <summary>An event file, with where its parts are</summary>
    private readonly struct Events(byte[] data, bool wide)
    {
        public int Length => data.Length;
        public int Size => wide ? 8 : 4;
        public long Get(int at) => wide ? BinaryPrimitives.ReadInt64LittleEndian(data.AsSpan(at)) : BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(at));

        /// <summary>Changes an offset, or another number that is as large</summary>
        public void Set(int at, long value)
        {
            if (wide) BinaryPrimitives.WriteInt64LittleEndian(data.AsSpan(at), value);
            else BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), (uint)value);
        }

        public void Write(int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), value);

        public int Header(int i) => 0x10 + i * Size;
        private int Start(int i) => (int)Get(Header(i));
        public int Event(int i) => Start(1) + i * (wide ? 0x30 : 0x1C);
        public int Instruction(int i) => Start(3) + i * (wide ? 0x20 : 0x18);
        public int Arguments(int instruction) => Instruction(instruction) + (wide ? 0x10 : 0xC);
        public int Parameter(int i) => Start(9) + i * (wide ? 0x20 : 0x14);
        public int Link(int i) => Start(11) + i * Size;
    }

    /// <summary>The first event has instructions with 8, 6 and no bytes of arguments, and two parameters. The second has one of each.</summary>
    private static readonly (string Name, Action<Events> Edit)[] Edits =
    [
        ("no event file", e => e.Write(0, 0)),
        ("another byte order", e => e.Write(4, 1)),
        ("a header with another size", e => e.Write(0xC, 0x20)),
        ("more events than fit", e => e.Write(0x10, 0x1000)),
        ("more linked files than fit", e => e.Write(e.Header(10), 0x1000)),
        ("a linked file with its name outside", e => e.Set(e.Link(1), 0x1000)),
        ("a linked file with a name that has no end", e => e.Set(e.Link(1), 13)),
        ("two events with one ID", e => e.Write(e.Event(1), 50)),
        ("an event with instructions outside", e => e.Set(e.Event(0) + 2 * e.Size, 0x7FFFFFF0)),
        ("an event with one instruction", e => e.Write(e.Event(0) + e.Size, 1)),
        ("an instruction with arguments outside", e => e.Write(e.Arguments(1), 0x7FFFFFF0)),
        ("an event with parameters outside", e => e.Set(e.Event(0) + 4 * e.Size, 0x7FFFFFF0)),
        ("a parameter for no instruction", e => e.Write(e.Parameter(0), 3)),
        ("a parameter for an instruction without arguments", e => e.Write(e.Parameter(0), 2)),
        ("a parameter over what is after the arguments", e => e.Set(e.Parameter(1) + e.Size, 4)),
        ("a parameter over other arguments", e => e.Set(e.Parameter(1) + e.Size, 13)),
        ("a parameter over what is before the arguments", e => e.Set(e.Parameter(0) + e.Size, -4)),
        ("a parameter that is too long", e => e.Write(e.Parameter(0) + 3 * e.Size, 0x11)),
    ];

    /// <summary>The same rules, broken in another way</summary>
    private static readonly (string Name, Action<Events> Edit)[] MoreEdits =
    [
        ("a header with a size that is off by a few bytes", e => e.Write(0xC, (uint)e.Length + 1)),
        ("events outside", e => e.Set(e.Header(1), 0x7FFFFFF0)),
        ("no events", e => e.Write(0x10, 0)),
        ("linked files outside", e => e.Set(e.Header(11), 0x7FFFFFF0)),
        ("an event with instructions before the others", e => e.Set(e.Event(0) + 2 * e.Size, -0x20)),
        ("an event with too many instructions", e => e.Write(e.Event(0) + e.Size, 0x1000)),
        ("an instruction with arguments before the others", e => e.Set(e.Arguments(1), -1)),
        ("an instruction with too many arguments", e => e.Write(e.Instruction(1) + 8, 0x1000)),
        ("an event with parameters before the others", e => e.Set(e.Event(0) + 4 * e.Size, -0x20)),
        ("an event with too many parameters", e => e.Write(e.Event(0) + 3 * e.Size, 0x1000)),
        ("a parameter so far away that its end overflows", e => e.Set(e.Parameter(0) + e.Size, long.MaxValue)),
        ("a parameter up to the end of 16 bytes of arguments", e => { e.Write(e.Instruction(3) + 8, 16); e.Set(e.Parameter(2) + e.Size, 12); }),
    ];

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "emevd");
        var wide = group.File("wide.emevd", NewEmevd(EMEVD.Game.Sekiro));
        var narrow = group.File("narrow.emevd", NewEmevd(EMEVD.Game.DarkSouls1));

        void Edit(Game game, string path, string name, Action<Events> edit) =>
            group.Add<EmevdGameReader>(name, game, Name, path, d => edit(new Events(d, path == wide)));

        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3, Game.DS1R, Game.DS2S, Game.DS2 })
            Edit(game, game is Game.DS1R or Game.DS2 ? narrow : wide, "no problem", _ => { });
        Edit(Game.ER, narrow, "32-bit offsets", _ => { });
        Edit(Game.DS1R, wide, "64-bit offsets", _ => { });
        foreach (var (name, edit) in Edits)
        {
            Edit(Game.ER, wide, name, edit);
            Edit(Game.DS1R, narrow, name, edit);
        }
        foreach (var (name, edit) in MoreEdits) Edit(Game.ER, wide, name, edit);
        group.Add<EmevdGameReader>("a linked file whose empty name ends the file", Game.ER, Name, wide, d =>
        {
            d = d[..^3];
            var e = new Events(d, true);
            e.Set(e.Link(1), 10);
            e.Write(0xC, (uint)d.Length);
            return d;
        });
        group.Add<EmevdGameReader>("shorter than its header", Game.ER, Name, wide, d => d[..0x8F]);
        group.Add<EmevdGameReader>("shorter than its header", Game.DS1R, Name, narrow, d => d[..0x4F]);
        group.Add<EmevdGameReader>("an empty file", Game.ER, Name, wide, _ => []);
        group.Add<EmevdGameReader>("an empty file with another name", Game.ER, "a.bin", wide, _ => []);
        group.Add<EmevdGameReader>("another name", Game.ER, "a.bin", wide);
        group.Add<EmevdGameReader>("another name and other content", Game.ER, "a.bin", wide, d => { d[0] = 0; });

        const string scripts = "sb-scripts/emevd";
        foreach (var (game, path, count) in new[]
        {
            (Game.ER, wide, 350), (Game.DS1R, narrow, 350), (Game.SDT, $"{scripts}/Sekiro_wide.bin", 100), (Game.DS3, $"{scripts}/DarkSouls3.bin", 50),
            (Game.DS1R, $"{scripts}/DarkSouls1.bin", 100),
        })
            group.Fuzz<EmevdGameReader>(game, Name, path, count);
        group.Save();
    }

    private static byte[] NewEmevd(EMEVD.Game format)
    {
        // Two names, and one character after them that isn't ended
        var file = new EMEVD(format) { StringData = [0x61, 0, 0x62, 0, 0, 0, 0x63, 0, 0x64, 0, 0, 0, 0x65, 0x66, 0x67], LinkedFileOffsets = [0, 6] };
        var first = new EMEVD.Event(50);
        first.Instructions.AddRange([new(2000, 0, new byte[8]), new(3, 24, new byte[6]), new(1000, 4, Array.Empty<byte>())]);
        first.Parameters.AddRange([new(0, 4, 0, 4), new(1, 2, 4, 4)]);
        var second = new EMEVD.Event(11002000, EMEVD.Event.RestBehaviorType.Restart);
        second.Instructions.Add(new(2003, 66, 1u, new byte[12]));
        second.Parameters.Add(new(0, 8, 0, 4));
        file.Events.AddRange([first, second]);
        return file.Write();
    }
}
