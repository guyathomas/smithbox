using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: navigation files with sections (NVA, NVC, NVVA, NVVE).</summary>
public sealed class GameReadNav : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    /// <summary>What a game's NVA has: its version, and those of its navmeshes and gates. Then what else to try: the ends of what the game takes, and what is beside them.</summary>
    private sealed record Layout(Game Game, uint Version, uint Navmeshes, uint[] Versions, uint[] NavmeshVersions, uint Gates = 1, int NavmeshSize = 0x90);

    private static readonly Layout[] Games =
    [
        new(Game.ER, 8, 4, [6, 7], [1, 5]), new(Game.NR, 8, 4, [7, 9], [3]), new(Game.AC6, 7, 3, [4, 5, 8], [4]),
        new(Game.SDT, 5, 4, [3, 4, 6], [2, 5], 2, 0x60), new(Game.DS3, 4, 3, [2, 3, 5], [1, 4]),
    ];

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "nav");
        foreach (var layout in Games) Nva(group, layout);
        NvaOfOneGame(group);
        Nvc(group);
        Flying(group);
        Other(group);
        Damaged(group);
        group.Save();
    }

    private static uint U32(byte[] d, int at) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(at));
    private static void Put(byte[] d, int at, params uint[] values)
    {
        foreach (var (i, value) in values.Index()) BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at + i * 4), value);
    }
    private static void Short(byte[] d, int at, params int[] values)
    {
        foreach (var (i, value) in values.Index()) BinaryPrimitives.WriteUInt16LittleEndian(d.AsSpan(at + i * 2), (ushort)value);
    }

    private readonly record struct Section(uint Type, uint Version, uint Count, byte[] Data);

    private static Section Records(uint type, uint version, int size, params Action<byte[]>[] records)
    {
        var all = new byte[records.Length * size];
        foreach (var (i, fill) in records.Index())
        {
            var record = new byte[size];
            fill(record);
            record.CopyTo(all, i * size);
        }
        return new(type, version, (uint)records.Length, all);
    }

    private static byte[] Join(string magic, uint version, params Section[] sections)
    {
        var data = new List<byte>(System.Text.Encoding.ASCII.GetBytes(magic));
        void Add(params uint[] values) { foreach (var v in values) data.AddRange(BitConverter.GetBytes(v)); }
        Add(version, 0, (uint)sections.Length);
        foreach (var s in sections)
        {
            Add(s.Type, s.Version, (uint)s.Data.Length, s.Count);
            data.AddRange(s.Data);
        }
        return [.. data];
    }

    /// <summary>Where the header of a section is</summary>
    private static int Find(byte[] d, uint type)
    {
        for (var at = 0x10; at < d.Length; at += 0x10 + (int)U32(d, at + 8))
            if (U32(d, at) == type) return at;
        throw new ArgumentException($"no section {type}");
    }

    /// <summary>Three navmeshes with a gate each, and two connectors</summary>
    private static byte[] Navmeshes(Layout layout)
    {
        Action<byte[]> Navmesh(uint name, int gate) => d =>
        {
            Put(d, 0x30, name);
            Short(d, 0x48, gate, 1);
        };
        Action<byte[]> Connector(uint from, uint to, uint first) => d => Put(d, 0, from, to, 1, 1, first, 0, first);
        List<Section> sections =
        [
            Records(0, layout.Navmeshes, layout.NavmeshSize, Navmesh(100, 0), Navmesh(200, 1), Navmesh(300, 2)),
            Records(1, 1, 8, _ => { }), Records(2, 1, 0x210), Records(3, 1, 0x80),
            Records(4, 1, 0x20, Connector(100, 200, 0), Connector(300, 100, 1)),
            Records(5, 1, 0x10, _ => { }, _ => { }), Records(6, 1, 8, _ => { }, _ => { }), Records(7, 1, 0x20, _ => { }),
            Records(8, layout.Gates, layout.Gates == 2 ? 0x20 : 0x30, d => Short(d, 0xC, 1), d => Short(d, 0xC, 2), d => Short(d, 0xC, -1)),
        ];
        // One that no game's reader looks at
        if (layout.Game is Game.ER or Game.NR) sections.Add(new(12, 1, 3, new byte[0x20]));
        return Join("NVMA", layout.Version, [.. sections]);
    }

    private static void Nva(GameReadFixtures group, Layout layout)
    {
        var (game, inOrder) = (layout.Game, layout.Game is Game.SDT or Game.DS3);
        var data = Navmeshes(layout);
        var path = group.File($"{game}.nva", data);
        void Add(string name, Action<byte[]> edit = null) => group.Add<NavmeshGameReader>(name, game, "m10.nva", path, edit ?? (_ => { }));
        void Changed(string name, Func<byte[], byte[]> edit) => group.Add<NavmeshGameReader>(name, game, "m10.nva", path, edit);
        int At(uint type, int record = 0, int size = 0) => Find(data, type) + 0x10 + record * size;

        Add("three navmeshes");
        foreach (var version in layout.Versions) Add($"version {version}", d => Put(d, 4, version));
        foreach (var version in layout.NavmeshVersions) Add($"navmeshes of version {version}", d => Put(d, Find(d, 0) + 4, version));
        if (game is Game.ER || inOrder) Add($"gates of version {3 - layout.Gates}", d => Put(d, Find(d, 8) + 4, 3 - layout.Gates));
        if (game is Game.ER or Game.AC6) Add("section 12 in place of 7", d => Put(d, Find(d, 7), 12));
        Add("more gates than fit, not all of them in the file", d => Short(d, At(0) + 0x48, 0, 17));

        // The rest is the same in all games that find sections in the same way
        if (game is not (Game.ER or Game.SDT)) return;
        Add("edges of an unknown version", d => Put(d, Find(d, 5) + 4, 7));
        Add("section 14 in place of 7", d => Put(d, Find(d, 7), 14));
        Changed("a section missing", d => d[..Find(d, 7)]);
        Add("more records than there are", d => Put(d, Find(d, 4) + 0xC, 3));
        Add("an empty section of an unknown version", d => Put(d, Find(d, 2) + 4, 7));
        Add("two sections of navmeshes", d => Put(d, Find(d, 7), 0, layout.Navmeshes, 0x20, 0));
        Changed("a section cut off in its data", d => d[..(Find(d, 7) + 0x20)]);

        if (inOrder) return;
        Add("two sections changed places", d => { Put(d, Find(d, 1), 77); Put(d, Find(d, 0), 1); Put(d, Find(d, 77), 0); });
        Add("a length past the end", d => Put(d, Find(d, 0) + 8, 0xFFFFFFF8));
        Add("another file", d => d[0] = 0);
        Changed("shorter than the header", d => d[..0xF]);
        Changed("a section cut off in its header", d => d[..(Find(d, 7) + 0xF)]);
        Add("no sections", d => Put(d, 0xC, 0));
        Add("two navmeshes of the same name", d => Put(d, At(0, 2, layout.NavmeshSize) + 0x30, 100));
        Add("sixteen gates", d => Short(d, At(0) + 0x48, 0, 16));
        Add("gates that are not in the file", d => Short(d, At(0, 1, layout.NavmeshSize) + 0x48, 2, 2));
        Add("no gates, from a number that is not in the file", d => Short(d, At(0) + 0x48, 0xFFFF, 0));
        Add("a gate to a navmesh that is not in the file", d => Short(d, At(8) + 0xC, 3));
        Add("a connector of another navmesh", d => Put(d, At(4), 101));
        Add("a connector with edges and nodes past the end", d => Put(d, At(4, 1, 0x20) + 8, 2, 0xFFFFFFFF));
        Add("a connector with edges from past the end", d => Put(d, At(4, 1, 0x20) + 0x10, 2));
        Add("a connector with nodes from past the end", d => Put(d, At(4, 1, 0x20) + 0x18, 0xFFFFFFFF));
        Add("a connector without edges or nodes", d => Put(d, At(4, 1, 0x20) + 8, 0, 0, 0xFFFFFFFF, 0, 0xFFFFFFFF));

        // Whether what is after a section that the game doesn't know is lost
        var unknown = group.File("unknown.nva", Join("NVMA", layout.Version,
            new(99, 1, 1, new byte[0x10]), Records(4, 1, 0x20, d => Put(d, 0, 5)), Records(5, 1, 0x10), new(9, 1, 1, new byte[0x20]),
            Records(0, layout.Navmeshes, layout.NavmeshSize, _ => { }), new(0, 9, 2, [])));
        group.Add<NavmeshGameReader>("the unknown section before the others", game, "m10.nva", unknown);
        group.Add<NavmeshGameReader>("an unknown section with a wrong length", game, "m10.nva", unknown, d => Put(d, Find(d, 9) + 8, 0xFFFFFFF0));
    }

    private static void NvaOfOneGame(GameReadFixtures group)
    {
        // Only Sekiro has lists elsewhere: of the navmeshes connected to one, and of what a gate costs
        const string sekiro = "sb-gameread/nav/SDT.nva";
        var length = (uint)group.Load(sekiro).Length;
        const int navmesh = 0x20, connected = navmesh + 0x44;
        void Add(string name, Action<byte[]> edit) => group.Add<NavmeshGameReader>(name, Game.SDT, "m11_00_00_00.nva", sekiro, edit);
        Add("connected navmeshes at the end", d => { Put(d, connected, 2); Put(d, navmesh + 0x50, length - 8); });
        Add("connected navmeshes past the end", d => { Put(d, connected, 2); Put(d, navmesh + 0x50, length - 4); });
        Add("far too many connected navmeshes", d => Put(d, connected, 0xFFFFFFFF));
        Add("costs of a gate at the end", d => { var gate = Find(d, 8) + 0x10; Put(d, gate + 0x10, 2); Put(d, gate + 0x18, length - 4); });
        Add("costs of a gate past the end", d => { var gate = Find(d, 8) + 0x30; Put(d, gate + 0x10, 3); Put(d, gate + 0x18, length - 4); });
        Add("navmeshes of version 4 that are cut off", d => Put(d, 0x1C, 4));

        // Dark Souls III before it had gates of its own
        group.Add<NavmeshGameReader>("version 3 without gates", Game.DS3, "m30.nva", "sb-gameread/nav/DS3.nva", d => { Put(d, 4, 3); return d[..Find(d, 8)]; });

        // Gates to a navmesh that is not there, and records of the kinds that the other files don't have
        var many = group.File("many.nva", Join("NVMA", 8, Records(1, 1, 8, _ => { }), Records(2, 1, 0x210, _ => { }), Records(3, 1, 0x80, _ => { }), Records(11, 1, 0x10, _ => { }),
            Records(8, 1, 0x30, Enumerable.Repeat<Action<byte[]>>(_ => { }, 22).ToArray())));
        group.Add<NavmeshGameReader>("more broken than is shown", Game.ER, "m10.nva", many);
        foreach (var type in new uint[] { 1, 2, 3, 11 })
            group.Add<NavmeshGameReader>($"section {type} a byte too short for its record", Game.ER, "m10.nva", many, d => { var at = Find(d, type) + 8; Put(d, at, U32(d, at) - 1); });
    }

    private static void Nvc(GameReadFixtures group)
    {
        var data = Join("NVMC", 3,
            Records(0, 1, 0x20, d => Put(d, 0, 1, 2, 1, 1), d => Put(d, 0, 3, 4, 1, 1, 1, 0, 1)),
            Records(1, 1, 0x10, _ => { }, _ => { }), Records(2, 1, 8, _ => { }, _ => { }), Records(3, 1, 0x10, _ => { }), new(4, 1, 7, []));
        var path = group.File("connections.nvc", data);

        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3 })
        {
            void Add(string name, Action<byte[]> edit = null) => group.Add<NavmeshGameReader>(name, game, "m60.nvc", path, edit ?? (_ => { }));
            Add("connections between maps");
            if (game != Game.ER) continue;

            foreach (var version in new uint[] { 0, 4 }) Add($"version {version}", d => Put(d, 4, version));
            Add("another file", d => d[3] = (byte)'A');
            Add("a section of an unknown version", d => Put(d, 0x14, 2));
            foreach (var type in new uint[] { 4, 5 }) Add($"a section of type {type} in front", d => Put(d, 0x10, type));
            foreach (var type in new uint[] { 0, 2 }) Add($"section {type} a byte too short for its records", d => { var at = Find(d, type) + 8; Put(d, at, U32(d, at) - 1); });
            Add("more sections than there are", d => Put(d, 0xC, 7));
            Add("edges past the end", d => Put(d, 0x48, 2));
            Add("nodes from past the end", d => Put(d, 0x58, 2));
        }
    }

    private static void Flying(GameReadFixtures group)
    {
        var volumes = group.File("flying.nvva", Join("NVVA", 1,
            Records(0, 3, 0x90, d => Put(d, 0x30, 1), d => Put(d, 0x30, 2)), Records(4, 1, 0x20, d => Put(d, 0, 1, 2, 1, 1)),
            Records(5, 1, 0x10, _ => { }), Records(6, 1, 8, _ => { }), Records(8, 1, 0x30, d => Short(d, 0xC, 99)), new(9, 1, 1, new byte[0x20])));
        var edges = group.File("flying.nvve", Join("NVVE", 2, Records(0, 2, 0x10, _ => { }), Records(1, 1, 0x10, _ => { })));

        foreach (var game in new[] { Game.AC6, Game.ER })
        {
            void Nvva(string name, Action<byte[]> edit = null) => group.Add<NavmeshGameReader>(name, game, "m01.nvva", volumes, edit ?? (_ => { }));
            void Nvve(string name, Action<byte[]> edit = null) => group.Add<NavmeshGameReader>(name, game, "m01.nvve", edges, edit ?? (_ => { }));
            Nvva("volumes to fly in");
            Nvve("their edges");
            if (game != Game.AC6) continue;

            Nvva("another file", d => d[0] = 0);
            Nvva("version 2", d => Put(d, 4, 2));
            Nvva("navmeshes of version 2", d => Put(d, 0x14, 2));
            Nvva("a section of an unknown type in front", d => Put(d, 0x10, 12));
            Nvva("more records than there are", d => Put(d, 0x1C, 3));
            Nvva("two of the same name", d => Put(d, 0x20 + 0x30, 2));
            Nvva("many gates, which are not looked at", d => Short(d, 0x20 + 0x48, 9, 99));
            Nvva("a connector past the end", d => Put(d, Find(d, 4) + 0x18, 2, 2));
            Nvva("a connector of another one", d => Put(d, Find(d, 4) + 0x10, 9));

            Nvve("another file", d => d[0] = 0);
            foreach (var version in new uint[] { 1, 3 }) Nvve($"version {version}", d => Put(d, 4, version));
            Nvve("a section of an unknown version", d => Put(d, 0x14, 1));
            Nvve("a section of an unknown type in front", d => Put(d, 0x10, 2));
            Nvve("more records than there are", d => Put(d, 0x1C, 2));
            Nvve("more sections than there are", d => Put(d, 0xC, 3));
        }
    }

    private static void Other(GameReadFixtures group)
    {
        const string elden = "sb-gameread/nav/ER.nva";
        foreach (var game in new[] { Game.DS1R, Game.DS2S }) group.Add<NavmeshGameReader>("a game without these files", game, "m10.nva", elden);
        group.Add<NavmeshGameReader>("version 0 in a game without these files", Game.DS2S, "m10.nva", elden, d => Put(d, 4, 0));
        foreach (var name in new[] { "nva", "M10.NvA" })
            group.Add<NavmeshGameReader>($"saved as {name}", Game.AC6, name, elden);
    }

    private static void Damaged(GameReadFixtures group)
    {
        const string own = "sb-gameread/nav", nav = "sb-nav";
        foreach (var layout in Games) group.Fuzz<NavmeshGameReader>(layout.Game, "a.nva", $"{own}/{layout.Game}.nva", 25);
        group.Fuzz<NavmeshGameReader>(Game.ER, "a.nva", $"{nav}/nva/er.bin", 15);
        group.Fuzz<NavmeshGameReader>(Game.NR, "a.nva", $"{nav}/nva/EldenRing_4.bin", 15);
        group.Fuzz<NavmeshGameReader>(Game.AC6, "a.nva", $"{nav}/nva/ac6.bin", 15);
        group.Fuzz<NavmeshGameReader>(Game.SDT, "a.nva", $"{nav}/nva/Sekiro_4.bin", 15);
        group.Fuzz<NavmeshGameReader>(Game.DS3, "a.nva", $"{nav}/nva/ds3.bin", 15);
        foreach (var game in new[] { Game.ER, Game.AC6 }) group.Fuzz<NavmeshGameReader>(game, "a.nvc", $"{own}/connections.nvc", 15);
        group.Fuzz<NavmeshGameReader>(Game.NR, "a.nvc", $"{nav}/nvc/3.bin", 15);
        group.Fuzz<NavmeshGameReader>(Game.AC6, "a.nvva", $"{own}/flying.nvva", 15);
        group.Fuzz<NavmeshGameReader>(Game.AC6, "a.nvve", $"{own}/flying.nvve", 15);
    }
}
