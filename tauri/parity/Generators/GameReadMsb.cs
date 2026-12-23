using System.Buffers.Binary;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: maps, in the layout of each game.</summary>
public sealed class GameReadMsb : IFixtureGenerator
{
    private const string Models = "MODEL_PARAM_ST", Events = "EVENT_PARAM_ST", Regions = "POINT_PARAM_ST", Parts = "PARTS_PARAM_ST";

    private static readonly (Game Game, string Map)[] Games =
    [
        (Game.ER, "er/full.msb"), (Game.NR, "nr/full.msb"), (Game.AC6, "ac6/full.msb"), (Game.SDT, "sdt/full.msb"), (Game.DS3, "ds3/full.msb"),
        (Game.DS1R, "ds1/full.msb"), (Game.DS2S, "ds2/scholar/full.msb"), (Game.DS2, "ds2/le/full.msb"),
    ];

    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "msb");
        foreach (var (game, full) in Games)
        {
            var map = new SmallMap(GameReadProfile.For(game).Msb);
            var file = group.File($"{game.ToString().ToLowerInvariant()}.msb", map.Data);
            void Add(string name, Action<byte[]> edit) => group.Add<MsbGameReader>(name, game, "m10_00_00_00.msb", file, edit);

            Add("a whole map", _ => { });
            Entries(map, Add);
            Pointers(map, Add);
            if (game is Game.ER or Game.DS1R) Sections(map, Add);

            group.Fuzz<MsbGameReader>(game, "m10_00_00_00.msb", file, 160);
            group.Fuzz<MsbGameReader>(game, "m10_00_00_00.msb", $"sb-msb/{full}", 60);
        }

        group.Add<MsbGameReader>("no type and no entity ID in any", Game.ER, "m10_00_00_00.msb", "sb-gameread/msb/er.msb", d =>
        {
            var map = new SmallMap(GameReadProfile.ER.Msb);
            foreach (var section in map.Layout.Sections.Where(s => s.EntityIn != 0))
                foreach (var i in new[] { 0, 2 })
                {
                    Put(d, map.Entry(section.Name, i) + section.TypeAt, -1);
                    Put(d, map.Block(section.Name, i, section.EntityIn) + section.EntityAt, section.Name == Parts ? 0 : -1);
                }
        });
        group.Add<MsbGameReader>("a map with 32-bit offsets", Game.ER, "M10_00_00_00.MSB", "sb-gameread/msb/ds1r.msb");
        group.Add<MsbGameReader>("a map with 64-bit offsets", Game.DS1R, "m10_00_00_00.msb", "sb-gameread/msb/er.msb");
        group.Add<MsbGameReader>("a file of 15 bytes", Game.ER, "m10_00_00_00.msb", "sb-gameread/msb/er.msb", data => data[..15]);
        group.Add<MsbGameReader>("a file of 15 bytes", Game.DS2, "m10_00_00_00.msb", "sb-gameread/msb/ds2.msb", data => data[..15]);
        group.Add<MsbGameReader>("another name", Game.ER, "m10_00_00_00.msb.bak", "sb-gameread/msb/er.msb");
        group.Save();
    }

    /// <summary>What can be wrong with the fields of an entry.</summary>
    private static void Entries(SmallMap map, Action<string, Action<byte[]>> add)
    {
        var layout = map.Layout;
        add("values the game does not take", d =>
        {
            var part = map.Entry(Parts, 0) + layout.ModelAt;
            if (layout.Small) BinaryPrimitives.WriteInt16LittleEndian(d.AsSpan(part), -2);
            else Put(d, part, 3);
            Put(d, map.Entry(Parts, 1) + layout.Vectors.Part + 8 * 4, float.NaN);
            Put(d, map.Entry(Parts, 2) + layout.Vectors.Part, float.PositiveInfinity);
            Put(d, map.Entry(Regions, 0) + layout.Vectors.Region + 5 * 4, float.NegativeInfinity);
            if (layout.Small) return;

            Put(d, map.Entry(Regions, 1) + layout.Shape.Type, 1);
            Put(d, map.Block(Events, 0, layout.EventIn), 3);
            Put(d, map.Block(Events, 0, layout.EventIn) + 4, -2);
            Put(d, map.Block(Events, 0, layout.TreasureIn) + layout.TreasureAt, 7);
            Put(d, map.Block(Events, 2, layout.TreasureIn) + layout.TreasureAt, 7);     // not a treasure
            foreach (var section in layout.Sections) Put(d, map.Entry(section.Name, 2) + section.TypeAt, section.Types);
        });
        if (layout.Small) return;

        add("types that are apart, and entity IDs twice", d =>
        {
            foreach (var section in layout.Sections)
            {
                if (section.Types == 1) Put(d, map.Entry(section.Name, 1) + section.TypeAt, -1);
                foreach (var i in new[] { 0, 2 })
                {
                    Put(d, map.Entry(section.Name, i) + section.TypeAt, section.Types - 1);
                    if (section.EntityIn != 0) Put(d, map.Block(section.Name, i, section.EntityIn) + section.EntityAt, 4000);
                }
            }
        });
    }

    private static void Pointers(SmallMap map, Action<string, Action<byte[]>> add)
    {
        // Only so many issues of one rule are kept, so the pointers of the parts have a case of their own
        foreach (var parts in new[] { false, true })
            add(parts ? "pointers in the parts" : "pointers", d =>
            {
                foreach (var section in map.Layout.Sections.Where(s => s.Name == Parts == parts))
                {
                    foreach (var pointer in section.Pointers[1..]) map.PutOffset(d, map.Entry(section.Name, 0) + pointer, d.Length);
                    foreach (var pointer in section.Needed) map.PutOffset(d, map.Entry(section.Name, 1) + pointer, 0);
                }
            });
    }

    private static void Sections(SmallMap map, Action<string, Action<byte[]>> add)
    {
        var layout = map.Layout;
        void Rename(byte[] d, string name) => d[map.Title(name)]++;

        add("entries and names outside", d =>
        {
            foreach (var section in layout.Sections)
            {
                map.PutOffset(d, map.Entry(section.Name, 0), 1);
                map.PutOffset(d, map.Slot(section.Name, 1), section.Name == Models ? 0 : d.Length - section.Pointers.Max());
                map.PutOffset(d, map.Entry(section.Name, 2), d.Length);
            }
        });
        add("no models, regions and parts", d => { Rename(d, Models); Rename(d, Regions); Rename(d, Parts); });
        add("no events", d => Rename(d, Events));
        add("a list of sections that runs in a circle", d => map.PutOffset(d, map.Slot(Parts, 3), map.Section(Events)));
        add("a list of sections that leaves the file", d => map.PutOffset(d, map.Slot(Parts, 3), d.Length - (layout.Wide ? 0x17 : 0xF)));
        add("a section without the last offset", d => Put(d, map.Count(Regions), 0));
        add("more entries than the file has", d => Put(d, map.Count(Regions), int.MaxValue));
        add("the name of a section outside", d => map.PutOffset(d, map.TitleField(Events), d.Length));
        // The second is the one the game uses
        add("two sections with one name", d => map.PutOffset(d, map.TitleField(Events), map.Title(Models)));
    }

    private static void Put(byte[] data, int at, int value) => BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(at), value);
    private static void Put(byte[] data, int at, float value) => BinaryPrimitives.WriteSingleLittleEndian(data.AsSpan(at), value);

    /// <summary>A map with three entries in each section, that use every field the layout names. The second has only what every entry needs.</summary>
    private sealed class SmallMap
    {
        private readonly Dictionary<string, (int At, int[] Entries)> _sections = [];

        public MsbLayout Layout { get; }
        public byte[] Data { get; }

        private int Width => Layout.Wide ? 8 : 4;
        private int List => Layout.Wide ? 0x10 : 0xC;

        public int Section(string name) => _sections[name].At;
        public int Count(string name) => Section(name) + (Layout.Wide ? 4 : 8);
        public int TitleField(string name) => Section(name) + (Layout.Wide ? 8 : 4);
        public int Title(string name) => (int)Offset(TitleField(name));
        public int Slot(string name, int index) => Section(name) + List + index * Width;
        public int Entry(string name, int index) => _sections[name].Entries[index];
        public int Block(string name, int index, int pointer) => Entry(name, index) + (int)Offset(Entry(name, index) + pointer);

        public void PutOffset(byte[] data, int at, long value)
        {
            if (Layout.Wide) BinaryPrimitives.WriteInt64LittleEndian(data.AsSpan(at), value);
            else BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), (uint)value);
        }

        private long Offset(int at) => Layout.Wide ? BinaryPrimitives.ReadInt64LittleEndian(Data.AsSpan(at)) : BinaryPrimitives.ReadUInt32LittleEndian(Data.AsSpan(at));

        public SmallMap(MsbLayout layout)
        {
            Layout = layout;
            Data = new byte[0x4000];
            var end = 0;
            int Take(int size) { var at = end; end += size + 7 & ~7; return at; }
            int Text(string text)
            {
                var bytes = layout.Utf16 ? Encoding.Unicode.GetBytes(text + '\0') : [.. Encoding.Latin1.GetBytes(text), 0];
                var at = Take(bytes.Length);
                bytes.CopyTo(Data, at);
                return at;
            }

            if (layout.Wide)
            {
                Take(0x10);
                "MSB "u8.CopyTo(Data);
                Put(Data, 4, 1);
                Put(Data, 8, 0x10);
            }

            var last = 0;
            foreach (var section in layout.Sections)
            {
                var at = Take(List + 4 * Width);
                if (last != 0) PutOffset(Data, last, at);
                last = at + List + 3 * Width;
                _sections[section.Name] = (at, new int[3]);
                Put(Data, Count(section.Name), 4);
                PutOffset(Data, TitleField(section.Name), Text(section.Name));

                for (var i = 0; i < 3; i++)
                {
                    var entry = Take(Math.Max(section.Pointers.Max() + Width, 0x50));
                    _sections[section.Name].Entries[i] = entry;
                    PutOffset(Data, Slot(section.Name, i), entry);
                    PutOffset(Data, entry, Text($"é{section.Name[0]}{i}") - entry);
                    foreach (var pointer in i == 1 ? section.Needed : section.Pointers[1..]) PutOffset(Data, entry + pointer, Take(0x10) - entry);

                    var type = section.Name == Events && i < 2 ? Math.Max(layout.TreasureType, 0) : i;
                    if (layout.Small) Data[entry + section.TypeAt] = (byte)type;
                    else Put(Data, entry + section.TypeAt, Math.Min(type, section.Types - 1));
                    if (section.Needed.Contains(section.EntityIn) || i != 1 && section.EntityIn != 0) Put(Data, Block(section.Name, i, section.EntityIn) + section.EntityAt, 1000 + i);
                    Fields(section.Name, entry, i);
                }
            }
            Data = Data[..end];
        }

        private void Fields(string section, int entry, int index)
        {
            if (section == Parts)
            {
                Data[entry + Layout.ModelAt] = (byte)index;
                for (var i = 0; i < 9; i++) Put(Data, entry + Layout.Vectors.Part + i * 4, i * 1.5f);
            }
            else if (section == Regions)
            {
                for (var i = 0; i < 6; i++) Put(Data, entry + Layout.Vectors.Region + i * 4, -i * 1.5f);
                if (!Layout.Small) Put(Data, entry + Layout.Shape.Type, new[] { 5, 6, 1 }[index]);
            }
            else if (section == Events && Layout.EventIn != 0 && index != 1)
            {
                Put(Data, Block(section, index, Layout.EventIn), index - 1);
                Put(Data, Block(section, index, Layout.EventIn) + 4, 1 - index);
                Put(Data, Block(section, index, Layout.TreasureIn) + Layout.TreasureAt, 2);
            }
        }
    }
}
