using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The game file check of models (FLVER2).</summary>
public sealed class GameReadFlver : IFixtureGenerator
{
    private const string Fixtures = "sb-assets/flver2";

    /// <summary>The games, with the version of model that is checked for them. The first of each kind of loader comes first.</summary>
    private static readonly (Game Game, int Version)[] Games =
    [
        (Game.ER, 0x2001A), (Game.DS1R, 0x2000C), (Game.DS2, 0x20010), (Game.NR, 0x20021), (Game.AC6, 0x2001B), (Game.SDT, 0x2001A),
        (Game.DS3, 0x20014), (Game.DS2S, 0x20010),
    ];

    /// <summary>One for each way through the reader. What sets the others apart from them is in the test of the profiles.</summary>
    private static readonly Game[] Kinds = [Game.ER, Game.NR, Game.DS1R, Game.DS2];

    private enum Part { Dummies, Materials, Nodes, Meshes, FaceSets, Buffers, Layouts, Textures, Edges, BoneRanges, Skeletons }

    public string Crate => "sb-gameread";

    private GameReadFixtures _group;

    public void Generate(Fixtures fixtures)
    {
        _group = new GameReadFixtures(fixtures, "flver");
        foreach (var version in Games.Select(g => g.Version).Distinct()) _group.File($"{version:X}.flver", Clean(version));

        Own();
        Header();
        Nodes();
        Materials();
        Layouts();
        FaceSets();
        Buffers();
        Meshes();

        foreach (var (game, version) in Games) _group.Fuzz<FlverGameReader>(game, "a.flver", Path(version), 50);
        // Those of the format tests, with random values: other versions, no Unicode, 32-bit indices, uneven sizes, empty lists
        foreach (var (game, files) in new (Game, string[])[]
                 {
                     (Game.ER, ["20014_le", "20017_le", "indices32_20014", "uneven_2001A_le", "speedtree_le", "empty_mesh"]), (Game.NR, ["2001A_le", "20021_le"]),
                     (Game.DS1R, ["20009_le", "2000D_le", "indices32_2000D", "uneven_2000C_le", "larger", "edge"]), (Game.DS2, ["20009_le", "2000D_le", "indices32_2000D"]),
                     (Game.DS2S, ["20009_le", "smaller", "indices32_2000D"]),
                 })
            // The last one of an empty mesh would have more nodes than C# can make a list for. flver.rs has a test for that
            foreach (var file in files) _group.Fuzz<FlverGameReader>(game, "a.flver", $"{Fixtures}/{file}.bin", file == "empty_mesh" ? 9 : 10);
        foreach (var game in new[] { Game.ER, Game.DS2 })
            foreach (var first in new uint[] { 0, 0x18 })
                _group.Fuzz<FlverGameReader>(game, "a.flver", _group.File($"types_{game}_{first:X}.flver", Types(Games.First(g => g.Game == game).Version, first)), 10);
        _group.Save();
    }

    private static string Path(int version) => $"sb-gameread/flver/{version:X}.flver";

    /// <summary>A model without a problem: that of the format tests, whose random values the games wouldn't take.</summary>
    private byte[] Clean(int version)
    {
        var model = SoulsFile<FLVER2>.Read(_group.Load($"{Fixtures}/{version:X}_le.bin"));
        model.Header.Unicode = true;
        model.Header.Unk5D = 2;
        foreach (var dummy in model.Dummies) dummy.ParentBoneIndex = 1;
        foreach (var list in model.GXLists) list.TerminatorID = int.MaxValue;
        foreach (var vertex in model.Meshes.SelectMany(m => m.Vertices))
            for (var i = 0; i < 4; i++) vertex.BoneIndices[i] = i % 3;
        // Dark Souls II has no format for Byte4
        if (version == 0x20010) model.BufferLayouts[0][1] = new(FLVER.LayoutType.UByte4Norm, FLVER.LayoutSemantic.Normal, 0, 0);
        if (version >= 0x2001E)
            foreach (var set in model.Meshes.SelectMany(m => m.FaceSets)) set.TriangleStrip = false;
        return model.Write();
    }

    private void Add(string name, Game game, Action<byte[]> edit) =>
        _group.Add<FlverGameReader>(name, game, "a.flver", Path(Games.First(g => g.Game == game).Version), edit);

    private void Add(string name, Game[] games, Action<byte[]> edit)
    {
        foreach (var game in games) Add(name, game, edit);
    }

    /// <summary>For the usual loader and the plain one. What Dark Souls II does in its own way has the games written out.</summary>
    private void Add(string name, Action<byte[]> edit) => Add(name, [Game.ER, Game.DS1R], edit);

    private static int Get(byte[] d, int at) => BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(at));
    private static void Put(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at), value);
    private static void Put16(byte[] d, int at, int value) => BinaryPrimitives.WriteInt16LittleEndian(d.AsSpan(at), (short)value);

    /// <summary>Where an entry of a table is.</summary>
    private static int At(byte[] d, Part part, int index = 0)
    {
        var version = Get(d, 8);
        (int Count, int Size)[] tables =
        [
            (Get(d, 0x14), 0x40), (Get(d, 0x18), 0x20), (Get(d, 0x1C), 0x80), (Get(d, 0x20), 0x30), (Get(d, 0x50), 0x20), (Get(d, 0x24), 0x20),
            (Get(d, 0x54), 0x10), (Get(d, 0x58), 0x20), (version < 0x2001E ? Get(d, 0x60) : 0, 0x30),
            (version is < 0x2001B and > 0x2000D ? Get(d, 0x64) : 0, 4), (0, 0),
        ];
        return 0x80 + tables[..(int)part].Sum(t => t.Count * t.Size) + index * tables[(int)part].Size;
    }

    /// <summary>Where a member of a buffer layout is.</summary>
    private static int Member(byte[] d, int layout, int member) => Get(d, At(d, Part.Layouts, layout) + 0xC) + member * 0x14;

    private void Own()
    {
        foreach (var (game, _) in Games) Add("a model without a problem", game, _ => { });

        _group.Add<FlverGameReader>("shorter than its header", Game.ER, "a.flver", Path(0x2001A), d => d[..0x7F]);
        Add("another file", Game.ER, d => d[5] = (byte)'0');
    }

    private void Header()
    {
        Add("big endian", Game.ER, d => d[6] = (byte)'B');
        // Those around the ones that each game loads and knows
        foreach (var (game, versions) in new (Game, uint[])[]
                 {
                     (Game.ER, [0x1FFFF, 0x20000, 0x20013, 0x2001B, 0x2001C]), (Game.NR, [0x2001E, 0x20022]), (Game.AC6, [0x2001C, 0x2001E, 0x2001F, 0x20020]),
                     (Game.SDT, [0x2001B]), (Game.DS3, [0x20015]), (Game.DS1R, [0x1FFFF, 0x20008, 0x2000E, uint.MaxValue]), (Game.DS2, [0x20008, 0x20011]),
                 })
            foreach (var version in versions) Add($"version {version:X}", game, d => Put(d, 8, version));
        Add("neither Unicode nor bit 4 in Unk68", [.. Kinds, Game.AC6], d => { d[0x49] = 0; Put(d, 0x68, 0x101); });
        Add("extra tables", [Game.NR, Game.AC6, Game.ER], d => Put(d, 0x68, 0xC));
        Add("a geometry block past the end", d => Put(d, 0x10, 0x7FFFFFFF));
        Add("no indices in a geometry block that starts past the end", Game.DS1R, d => { Put(d, 0xC, 0xFFFFFF00); Put(d, At(d, Part.FaceSets) + 8, 0); });
        Add("a small geometry block", [Game.ER, Game.DS2], d => Put(d, 0x10, 0x10));
        // C# makes a list of the nodes first, which can't have the most that fits into 32 bits
        foreach (var (name, at, count) in new[] { ("nodes", 0x1C, 0x100_0000u), ("face sets", 0x50, uint.MaxValue), ("edges", 0x60, uint.MaxValue) })
            Add($"too many {name}", Game.ER, d => Put(d, at, count));
        // What follows is then somewhere else
        Add("one more bone range", [Game.ER, Game.AC6], d => Put(d, 0x64, 1));
        Add("one more edge", Game.AC6, d => Put(d, 0x60, 1));
        Add("one more buffer", Game.ER, d => Put(d, 0x24, 4));
        Add("no nodes", Game.ER, d => Put(d, 0x1C, 0));
        Add("nothing but a list of skeleton bones", Game.ER, d =>
        {
            foreach (var at in new[] { 0x14, 0x18, 0x1C, 0x20, 0x24, 0x50, 0x54, 0x58 }) Put(d, at, 0);
            Put16(d, At(d, Part.Skeletons) + 2, 5);
        });
    }

    private void Nodes()
    {
        static int Node(byte[] d, int node, int field = 0x1C) => At(d, Part.Nodes, node) + field;

        Add("a name past the end", Game.ER, d => Put(d, Node(d, 1, 0xC), 0x7FFFFFFF));
        Add("a name without an end", Game.ER, d => { Put(d, Node(d, 1, 0xC), (uint)d.Length - 8); d.AsSpan(^8).Fill(0x41); });
        Add("a parent that does not exist, and a node that is its own", [Game.ER, Game.DS1R], d => { Put16(d, Node(d, 2), 3); Put16(d, Node(d, 1), 1); });
        Add("a parent that comes later, in no loop", [Game.ER, Game.DS2], d => { Put16(d, Node(d, 1), 2); Put16(d, Node(d, 2), 0); });
        Add("nodes in a loop", d => Put16(d, Node(d, 0), 2));

        Add("a skeleton with too few bones", Game.ER, d => Put16(d, At(d, Part.Skeletons) + 2, 2));
        Add("a skeleton past the end", Game.ER, d => Put(d, At(d, Part.Skeletons) + 8, 0x7FFFFFFF));
        Add("skeleton bones for nodes that do not exist", [Game.ER, Game.NR], d =>
        {
            Put16(d, Get(d, At(d, Part.Skeletons) + 8) + 8, -1);
            Put16(d, Get(d, At(d, Part.Skeletons) + 8) + 0x18, 3);
        });

        foreach (var attached in new byte[] { 0, 1 })
            Add($"dummies at nodes that do not exist, with {attached} at 2E", attached == 0 ? [Game.ER] : [Game.ER, Game.DS1R], d =>
            {
                foreach (var (dummy, node) in new[] { -1, 3 }.Index())
                {
                    Put16(d, At(d, Part.Dummies, dummy) + 0x1E, node);
                    d[At(d, Part.Dummies, dummy) + 0x2E] = attached;
                }
            });
    }

    private void Materials()
    {
        static int Material(byte[] d, int material, int field) => At(d, Part.Materials, material) + field;
        static int Gx(byte[] d) => Get(d, Material(d, 0, 0x14));

        foreach (var (name, field) in new[] { ("material name", 0), ("shader", 4) }) Add($"a {name} past the end", Game.ER, d => Put(d, Material(d, 1, field), 0xFFFFFFFE));
        foreach (var (name, field) in new[] { ("texture path", 0), ("sampler name", 4) }) Add($"a {name} past the end", Game.ER, d => Put(d, At(d, Part.Textures, 1) + field, 0xFFFFFFFE));
        Add("textures that do not exist", Game.ER, d => { Put(d, Material(d, 2, 0xC), 3); Put(d, Material(d, 0, 8), uint.MaxValue); Put(d, Material(d, 0, 0xC), uint.MaxValue); });
        Add("no textures, from a place that does not exist", Game.ER, d => { Put(d, Material(d, 2, 8), 0); Put(d, Material(d, 2, 0xC), 77); });

        Add("a GX list past the end, and an item of size 0", d => { Put(d, Material(d, 1, 0x14), 0x7FFFFFFF); Put(d, Gx(d) + 8, 0); });
        Add("a GX item of a size below 0", Game.ER, d => Put(d, Gx(d) + 8, 0x80000000));
        Add("a GX list whose end is only a number", Game.ER, d => { Put(d, Material(d, 1, 0x14), (uint)d.Length - 4); Put(d, d.Length - 4, 0x7FFFFFFF); });
        Add("a GX item larger than the file", Game.ER, d => Put(d, Gx(d) + 8, 0x7FFFFFFF));
        Add("GX lists that end with 0 and -1", [Game.ER, Game.DS2], d =>
        {
            foreach (var (material, end) in new[] { (0, 0u), (2, uint.MaxValue) })
            {
                var at = Get(d, Material(d, material, 0x14));
                while (Get(d, at) != int.MaxValue) at += Get(d, at + 8);
                Put(d, at, end);
            }
        });
    }

    private void Layouts()
    {
        Add("a layout past the end", d => Put(d, At(d, Part.Layouts, 1) + 0xC, 0x7FFFFFFF));
        Add("a layout with too many members", [Game.ER, Game.DS1R], d => Put(d, At(d, Part.Layouts, 1), 0xFFFFFFFF));
        Add("types past the table", [Game.ER, Game.DS2], d => { Put(d, Member(d, 0, 0) + 8, 0x30); Put(d, Member(d, 0, 1) + 8, uint.MaxValue); });
        foreach (var game in Kinds)
        {
            var count = GameReadProfile.For(game).FlverSemantics;
            Add("the last semantic and one more", game, d => { Put(d, Member(d, 1, 0) + 0xC, count > 0 ? count - 1 : 0); Put(d, Member(d, 1, 1) + 0xC, count); });
        }
    }

    /// <summary>A model that has only a layout, with half of the types there are.</summary>
    private static byte[] Types(int version, uint first)
    {
        const int count = 0x18, members = 0x90;
        var d = new byte[members + count * 0x14];
        "FLVER\0L"u8.CopyTo(d);
        Put(d, 8, (uint)version);
        d[0x49] = 1;
        Put(d, 0x54, 1);
        Put(d, 0x68, 4);
        Put(d, 0x80, count);
        Put(d, 0x8C, members);
        for (var m = 0; m < count; m++) Put(d, members + m * 0x14 + 8, first + (uint)m);
        return d;
    }

    private void FaceSets()
    {
        static int Set(byte[] d, int set, int field) => At(d, Part.FaceSets, set) + field;

        foreach (var header in new byte[] { 0, 8, 16, 32 })
            Add($"index size {header} in the header, and every other in the face sets", header == 8 ? [Game.ER] : [Game.ER, Game.DS1R, Game.DS2], d =>
            {
                d[0x48] = header;
                foreach (var (set, own) in new byte[] { 16, 32, 7, 33 }.Index()) d[Set(d, set, 0x18)] = own;
            });
        Add("indices at an odd place", d => Put(d, Set(d, 1, 0xC), (uint)Get(d, Set(d, 1, 0xC)) + 1));
        Add("triangle strips and cull values", Kinds, d =>
        {
            foreach (var (set, (strip, cull)) in new (byte, byte)[] { (2, 2), (3, 0), (5, 1), (0, 3) }.Index()) (d[Set(d, set, 4)], d[Set(d, set, 5)]) = (strip, cull);
        });
        Add("indices past the end", d => { Put(d, Set(d, 1, 0xC), 0x7FFFFFF0); Put(d, Set(d, 3, 8), uint.MaxValue); });
        Add("a stored length that is too small", [Game.ER, Game.DS2], d => Put(d, Set(d, 3, 0x10), 10));
        Add("compressed indices, some past the end", d => { Put(d, Set(d, 1, 0), 0x40000000); Put(d, Set(d, 2, 0), 0x40000000); Put(d, Set(d, 2, 8), 0x7FFFFFFF); });
        Add("compressed indices that end with the block", Game.DS1R, d => { Put(d, Set(d, 1, 0), 0x40000000); Put(d, Set(d, 1, 0xC), (uint)(d.Length - Get(d, 0xC) - Get(d, Set(d, 1, 8)))); });
        Add("only restart markers", Game.ER, d => d.AsSpan(Get(d, 0xC) + Get(d, Set(d, 1, 0xC)), 6).Fill(0xFF));
        Add("32-bit indices with a restart marker, and some that start between two", Game.ER, d =>
        {
            d[0x48] = 0;
            foreach (var (set, at) in new uint[] { 0x20, 0x32 }.Index()) (d[Set(d, set, 0x18)], d[Set(d, set, 8)], d[Set(d, set, 0xC)]) = (32, 3, (byte)at);
            d.AsSpan(Get(d, 0xC) + 0x20, 4).Fill(0xFF);
            d.AsSpan(Get(d, 0xC) + 0x24, 0x1A).Clear();
        });
    }

    /// <summary>Gives the bone indices of the first layout another type, and one vertex another value.</summary>
    private static void Bone(byte[] d, uint type, byte bone)
    {
        var member = Member(d, 0, 3);
        Put(d, member + 8, type);
        d[Get(d, 0xC) + Get(d, At(d, Part.Buffers) + 0x1C) + Get(d, At(d, Part.Buffers) + 8) * 2 + Get(d, member + 4) + 1] = bone;
    }

    private void Buffers()
    {
        static int Buffer(byte[] d, int buffer, int field) => At(d, Part.Buffers, buffer) + field;

        Add("a layout that does not exist", d => Put(d, Buffer(d, 1, 4), 3));
        Add("shared buffers", Kinds, d =>
        {
            foreach (var (buffer, shared) in new uint[] { 1, 3 }.Index()) { Put(d, Buffer(d, buffer, 0), 0x10000000); Put(d, Buffer(d, buffer, 0x1C), shared); }
        });
        Add("buffers past the end", d => { Put(d, Buffer(d, 0, 0xC), 0x10000); Put(d, Buffer(d, 1, 0x1C), 0x7FFFFFFF); Put(d, Buffer(d, 2, 0x18), 0x7FFFFFFF); });
        Add("more vertices than the length", Game.ER, d => Put(d, Buffer(d, 1, 0x18), 0x10));
        Add("vertices whose size overflows", d => { Put(d, Buffer(d, 0, 8), uint.MaxValue); Put(d, Buffer(d, 0, 0xC), uint.MaxValue); });
        Add("vertices whose size nearly overflows", Game.ER, d => { Put(d, Buffer(d, 0, 8), 0x80000000); Put(d, Buffer(d, 0, 0xC), uint.MaxValue); });
        Add("no vertices", Game.ER, d => Put(d, Buffer(d, 0, 0xC), 0));
        foreach (var bone in new byte[] { 0, 200 })
            Add($"indices, and vertices with bone {bone}, that end with the block", bone == 0 ? [Game.ER, Game.DS1R] : [Game.ER], d =>
            {
                var (end, set, length) = (d.Length - Get(d, 0xC), At(d, Part.FaceSets, 3), Get(d, Buffer(d, 0, 0x18)));
                Put(d, set + 0xC, (uint)(end - Get(d, set + 8) * 2));
                Put(d, Buffer(d, 0, 0x1C), (uint)(end - length));
                d.AsSpan(^length).Clear();
                Bone(d, 0x11, bone);
            });
    }

    private void Meshes()
    {
        static int Mesh(byte[] d, int mesh, int field) => At(d, Part.Meshes, mesh) + field;

        Add("materials that do not exist", Game.ER, d => { Put(d, Mesh(d, 0, 4), 4); Put(d, Mesh(d, 1, 4), 0x10001); });
        foreach (var (name, field) in new[] { ("bones", 0x14), ("face sets", 0x20), ("buffers", 0x28) })
            Add($"too many {name} for 16 bits", Game.ER, d => Put(d, Mesh(d, 0, field), (uint)Get(d, Mesh(d, 0, field)) + 0x10000));
        foreach (var (name, field) in new[] { ("bones", 0x1C), ("face sets", 0x24), ("buffers", 0x2C) })
            Add($"a list of {name} past the end", Game.ER, d => Put(d, Mesh(d, 0, field), 0x7FFFFFFF));
        Add("bone ranges", Game.ER, d => { Put(d, 0x64, 1); Put(d, 0x5C, 0); Put(d, 0x18, 0); Put(d, 0x1C, 0); Put(d, 0x14, 0); Put(d, 0x20, 0); });
        // Dark Souls Remastered has none
        Add("bone ranges, and meshes with a bone past the last and too many for 16 bits", [Game.ER, Game.DS1R], d => { Put(d, 0x64, 1); Bone(d, 0x11, 200); Put(d, Mesh(d, 1, 0x14), 0x10000); });

        foreach (var kind in new byte[] { 0, 1, 2, 3 }) Add($"a bounding box of kind {kind} at the end", Game.ER, d => { d[0x5D] = kind; Put(d, Mesh(d, 0, 0x18), (uint)d.Length - 0x18); });
        Add("a bounding box past the end", [Game.ER, Game.DS2], d => { d[0x5D] = 1; Put(d, Mesh(d, 0, 0x18), (uint)d.Length - 0x17); });
        Add("no bounding box", Game.ER, d => Put(d, Mesh(d, 0, 0x18), 0));

        Add("a buffer and a face set that do not exist", Game.ER, d => { Put(d, Get(d, Mesh(d, 0, 0x2C)), 3); Put(d, Get(d, Mesh(d, 0, 0x24)) + 4, 4); });
        Add("no buffers", Game.ER, d => Put(d, Mesh(d, 0, 0x28), 0));
        // From where the header has only 0
        foreach (var (game, buffers) in new[] { (Game.ER, 5u), (Game.DS1R, 4u), (Game.DS1R, 0x10005u) })
            Add($"{buffers} buffers", game, d => { Put(d, Mesh(d, 0, 0x28), buffers); Put(d, Mesh(d, 0, 0x2C), 0x6C); });
        Add("a vertex that does not exist", Game.ER, d => Put16(d, Get(d, 0xC) + Get(d, At(d, Part.FaceSets, 3) + 0xC), 3));
        Add("a buffer with fewer vertices", Game.ER, d => Put(d, At(d, Part.Buffers, 1) + 0xC, 5));

        foreach (var type in new uint[] { 0x11, 0x2F, 0x18, 0x10 }) Add($"a bone past the last in type {type:X}", Game.ER, d => Bone(d, type, 200));
        Add("a mesh without bones", Game.ER, d => { Put(d, Mesh(d, 0, 0x14), 0); Bone(d, 0x11, 3); });
        Add("bone indices past the end of a vertex", Game.ER, d => { Put(d, Member(d, 0, 3) + 4, (uint)Get(d, At(d, Part.Buffers) + 8) - 3); Bone(d, 0x11, 200); });
        Add("bone indices of each type at the end of a vertex, and one past it", Game.ER, d =>
        {
            var stride = Get(d, At(d, Part.Buffers) + 8);
            foreach (var (member, (type, room)) in new (uint, int)[] { (0x11, 4), (0x2F, 4), (0x18, 8), (0x18, 4) }.Index())
            {
                Put(d, Member(d, 0, member) + 4, (uint)(stride - room));
                Put(d, Member(d, 0, member) + 8, type);
                Put(d, Member(d, 0, member) + 0xC, 2);
            }
            d.AsSpan(Get(d, 0xC) + Get(d, At(d, Part.Buffers) + 0x1C) + stride - 8, 8).Fill(200);
        });
        // Only Dark Souls Remastered stops after 38
        foreach (var (game, bone, bones) in new (Game, byte, uint)[] { (Game.DS1R, 38, 38), (Game.DS1R, 37, 39), (Game.DS1R, 38, 39), (Game.ER, 38, 39) })
            Add($"bone {bone} of {bones}", game, d => { Put(d, Mesh(d, 0, 0x14), bones); Put(d, Mesh(d, 0, 0x1C), 0); Bone(d, 0x11, bone); });
    }
}
