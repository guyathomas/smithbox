using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: navigation files from before Havok AI (NVM, MCG, MCP, NGP).</summary>
public sealed class GameReadOldNav : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "old-nav");
        Names(group);
        Navmesh(group);
        NodeGraph(group);
        Rooms(group);
        foreach (var game in new[] { Game.DS2S, Game.DS2 }) Graph(group, game);

        foreach (var kind in new[] { "nvm", "mcg", "mcp" })
        {
            group.Fuzz<OldNavmeshGameReader>(Game.DS1R, $"a.{kind}", $"sb-gameread/old-nav/le.{kind}", 30);
            group.Fuzz<OldNavmeshGameReader>(Game.DS1R, $"a.{kind}", $"sb-nav/{kind}/le.bin", 15);
        }
        group.Fuzz<OldNavmeshGameReader>(Game.DS2S, "a.ngp", "sb-gameread/old-nav/DS2S.ngp", 30);
        group.Fuzz<OldNavmeshGameReader>(Game.DS2S, "a.ngp", "sb-nav/ngp/Scholar_le.bin", 15);
        group.Fuzz<OldNavmeshGameReader>(Game.DS2, "a.ngp", "sb-gameread/old-nav/DS2.ngp", 30);
        group.Fuzz<OldNavmeshGameReader>(Game.DS2, "a.ngp", "sb-nav/ngp/Vanilla_le.bin", 15);
        group.Save();
    }

    private static void Put(byte[] d, int at, params int[] values)
    {
        foreach (var (i, value) in values.Index()) BinaryPrimitives.WriteInt32LittleEndian(d.AsSpan(at + i * 4), value);
    }
    private static void Short(byte[] d, int at, params int[] values)
    {
        foreach (var (i, value) in values.Index()) BinaryPrimitives.WriteUInt16LittleEndian(d.AsSpan(at + i * 2), (ushort)value);
    }
    private static byte[] Ints(params int[] values) => values.SelectMany(BitConverter.GetBytes).ToArray();
    private static byte[] Shorts(params int[] values) => values.SelectMany(v => BitConverter.GetBytes((ushort)v)).ToArray();

    private static void Names(GameReadFixtures group)
    {
        foreach (var name in new[] { "a.nvm", "a.mcg", "a.mcp", "a.ngp" })
            group.Add<OldNavmeshGameReader>($"too short for {name}", name == "a.ngp" ? Game.DS2S : Game.DS1R, name, "sb-nav/nvm/le.bin", d => d[..3]);
        foreach (var name in new[] { "a.nvm", "a.ngp" })
            group.Add<OldNavmeshGameReader>($"{name} in a game that has another kind", name == "a.ngp" ? Game.DS1R : Game.DS2S, name, "sb-nav/nvm/be.bin");
        foreach (var name in new[] { "A.NVM", "nvm", "a.nvm.bak" }) group.Add<OldNavmeshGameReader>($"saved as {name}", Game.DS1R, name, "sb-nav/nvm/le.bin", d => d[..0x80]);
    }

    private static void Navmesh(GameReadFixtures group)
    {
        const int vertices = 0x80, triangles = 0xB0, root = 0xE8, left = 0x128, right = 0x168, entity = 0x1A8, lists = 0x1B8;
        var data = new byte[0x1C8];
        Put(data, 0, 1, 4, vertices, 2, triangles, root, 0, 1, entity);
        Put(data, triangles, 0, 1, 2, -1, 1, -1, 0, 1, 2, 3, -1, -1, 0);
        Put(data, root + 0x20, left, right);
        Put(data, left + 0xC, 1);
        Put(data, left + 0x1C, lists);
        Put(data, right + 0xC, 1);
        Put(data, right + 0x1C, lists + 4);
        Put(data, entity, 1100, lists + 8, 2);
        Put(data, lists, 0, 1, 0, 1);
        var path = group.File("le.nvm", data);

        void Add(string name, Action<byte[]> edit = null) => group.Add<OldNavmeshGameReader>(name, Game.DS1R, "n0.nvm", path, edit ?? (_ => { }));
        Add("two triangles");
        group.Add<OldNavmeshGameReader>("shorter than its header", Game.DS1R, "a.nvm", path, d => d[..0x7F]);
        group.Add<OldNavmeshGameReader>("a console file", Game.DS1R, "a.nvm", "sb-nav/nvm/be.bin");
        group.Add<OldNavmeshGameReader>("a console file that is known to be one", Game.DS1R, "n1200B0A99.nvm", "sb-nav/nvm/be.bin");
        Add("another version", d => Put(d, 0, 2));
        Add("vertices past the end", d => Put(d, 8, 0x1A0));
        Add("far too many triangles", d => Put(d, 0xC, -1));
        Add("triangles a byte past the end", d => Put(d, 0x10, d.Length - 2 * 0x1C + 1));
        Add("vertices that are not there", d => { Put(d, triangles, 4); Put(d, triangles + 0x24, -1); });
        Add("neighbours that are not there", d => { Put(d, triangles + 0xC, 2); Put(d, triangles + 0x30, -2); });
        Add("no boxes", d => Put(d, 0x14, 0));
        Add("a box a byte past the end", d => { Put(d, 0x14, d.Length - 0x3F); d.AsSpan(d.Length - 0x3F).Clear(); });
        Add("a box inside itself", d => Put(d, left + 0x2C, root));
        Add("a box in two others", d => Put(d, left + 0x20, right));
        Add("a triangle that a box can't have", d => Put(d, lists + 4, 2, 9));
        Add("triangles of a box past the end", d => Put(d, left + 0x1C, 0x1C5));
        Add("entities past the end", d => Put(d, 0x20, 0x1B9));
        Add("a triangle that an entity can't have", d => Put(d, lists + 12, -1));
        Add("triangles of an entity past the end", d => Put(d, entity + 8, 3));
        Add("nothing in it", d => { Put(d, 4, 0, -1, 0, -1, 0, 0, 0, -1); });
    }

    private static void NodeGraph(GameReadFixtures group)
    {
        const int nodes = 0x20, edge = 0x60, lists = 0x84;
        var data = new byte[0xA0];
        Put(data, 0, 1, 0, 2, nodes, 1, edge);
        Put(data, nodes, 1, 0, 0, 0, lists, lists + 4);
        Put(data, nodes + 0x20, 1, 0, 0, 0, lists + 8, lists + 12);
        Put(data, edge, 0, 2, lists + 16, 1, 1, lists + 24);
        Put(data, lists, 1, 0, 0, 0, 500, 600, 700);
        var path = group.File("le.mcg", data);

        void Add(string name, Action<byte[]> edit = null) => group.Add<OldNavmeshGameReader>(name, Game.DS1R, "m10.mcg", path, edit ?? (_ => { }));
        Add("two nodes");
        group.Add<OldNavmeshGameReader>("a console file", Game.DS1R, "a.mcg", "sb-nav/mcg/be.bin");
        Add("nodes past the end", d => Put(d, 0xC, 0x61));
        Add("edges past the end", d => Put(d, 0x14, 0x7D));
        Add("a node that is not there", d => Put(d, lists, 2));
        Add("an edge that is not there", d => Put(d, lists + 4, -1));
        Add("lists of a node past the end", d => Put(d, nodes + 0x10, 0x9D, 0xA0));
        Add("an edge from a node that is not there", d => Put(d, edge, 2));
        foreach (var node in new[] { 2, -1 }) Add($"an edge to node {node}, which is not there", d => Put(d, edge + 0xC, node));
        Add("triangles of an edge past the end", d => { Put(d, edge + 4, 4); Put(d, edge + 0x10, -1); });
    }

    private static void Rooms(GameReadFixtures group)
    {
        const int rooms = 0x10, lists = 0x60;
        var data = new byte[0x68];
        Put(data, 0, 2, 0, 2, rooms);
        Put(data, rooms, 0, 0, 1, lists);
        Put(data, rooms + 0x28, 0, 1, 1, lists + 4);
        Put(data, lists, 1, 0);
        var path = group.File("le.mcp", data);

        void Add(string name, Action<byte[]> edit = null) => group.Add<OldNavmeshGameReader>(name, Game.DS1R, "m10.mcp", path, edit ?? (_ => { }));
        Add("two rooms");
        group.Add<OldNavmeshGameReader>("a console file", Game.DS1R, "a.mcp", "sb-nav/mcp/be.bin");
        Add("rooms past the end", d => Put(d, 0xC, 0x19));
        Add("a room that is not there", d => Put(d, lists + 4, 2));
        Add("rooms next to a room past the end", d => Put(d, rooms + 8, 3));
    }

    /// <summary>A mesh of two faces with two gates. The offsets have 64 bits in Scholar of the First Sin and 32 in the original.</summary>
    private static void Graph(GameReadFixtures group, Game game)
    {
        var wide = game == Game.DS2S;
        var size = wide ? 8 : 4;
        List<byte> all = [.. new byte[0x20 + 5 * size]];
        void Offset(int at, long value)
        {
            var bytes = BitConverter.GetBytes(value);
            for (var i = 0; i < size; i++) all[at + i] = bytes[i];
        }
        int Part(int offset, byte[] data)
        {
            Offset(offset, all.Count);
            all.AddRange(data);
            return all.Count - data.Length;
        }

        // Of a gate: the numbers of its edges in two lists, how many links it has and the first of them
        byte[] Gate(int edge, int other, int link) => [.. new byte[0x10], .. Ints(1), .. Shorts(edge, other), .. new byte[8], .. Shorts(1, link)];
        var gates = Part(0x20, [.. Gate(0, 1, 0), .. Gate(1, 0, 1)]);
        var links = Part(0x20 + size, Ints(0, 1, 0, 0, 0, 0));
        Part(0x20 + 2 * size, Ints(0, 0));
        var order = Part(0x20 + 3 * size, Shorts(0, 1));

        var header = new byte[wide ? 0x70 : 0x4C];
        Put(header, wide ? 0x28 : 0x24, 4);
        Short(header, wide ? 0x2C : 0x28, 2, 5, 2, 0);
        var mesh = Part(0x20 + 4 * size, header);
        var parts = mesh + (wide ? 0x40 : 0x34);
        var counts = mesh + (wide ? 0x28 : 0x24);
        Part(parts, new byte[4 * 0xC]);
        Part(parts + size, Ints(0, 0));
        const int none = 0x7FFF;
        var faces = Part(parts + 2 * size, Shorts(0, 1, 2, 0, 2, 4, 1, 2, 3, 3, 6, 8));
        var edges = Part(parts + 3 * size, Shorts(
            0, 1, 2, 4, none, none, 0, none, 1, 2, 0, 5, 6, 8, 0, 1, 2, 0, 0, 2, none, none, 0, none,
            2, 3, 2, 8, none, none, 1, none, 3, 1, 3, 6, none, none, 1, none));
        var tree = Part(parts + 4 * size, Shorts(0, 0, 1, 2, 0, 0, 0, 0, -1, -1, 1, 0, 0, 0, -1, -1, 1, 1));
        var list = Part(parts + 5 * size, Shorts(0, 1));
        byte[] data = [.. all];
        "NVG2"u8.CopyTo(data);
        Short(data, 4, wide ? 2 : 1);
        Put(data, 8, 1, 2, 2, 2, 2);
        var path = group.File($"{game}.ngp", data);

        void Add(string name, Action<byte[]> edit = null) => group.Add<OldNavmeshGameReader>(name, game, "m10.ngp", path, edit ?? (_ => { }));
        Add("a mesh with two gates");
        Add("the version of the other release", d => Short(d, 4, wide ? 1 : 2));
        if (wide) Add("another file", d => d[3] = 0);
        group.Add<OldNavmeshGameReader>("shorter than its header", game, "a.ngp", path, d => d[..(0x1F + 4 * size)]);
        foreach (var (what, at, length) in new[]
        {
            ("gates", 0x20, 2 * 0x24), ("links", 0x20 + size, 2 * 0xC), ("gate edges", 0x20 + 2 * size, 2 * 4), ("gate numbers", 0x20 + 3 * size, 2 * 2),
            ("the values of a mesh", 0x20 + 4 * size, header.Length), ("vertices", parts, 4 * 0xC), ("flags", parts + size, 2 * 4), ("faces", parts + 2 * size, 2 * 0xC),
            ("edges", parts + 3 * size, 5 * 0x10),
        })
            if (wide || what is "gates" or "the values of a mesh" or "faces") Add($"{what} a byte past the end", d => Put(d, at, d.Length - length + 1));
        if (wide) Add("offsets that no file has", d => { Put(d, parts + 4 * size, -8, int.MaxValue); Put(d, 0x20 + 4 * size + 4, -1); });
        if (wide) Add("a search tree that no file has", d => Put(d, parts + 4 * size, -8, int.MaxValue));
        if (!wide) return;

        foreach (var (i, what) in new[] { "meshes", "gates" }.Index()) Add($"negative {what}", d => Put(d, 8 + i * 4, -1));
        Add("edges that a gate can't have", d => { Short(d, gates + 0x14, 2); Short(d, gates + 0x24 + 0x16, 0x7FFF); });
        Add("one edge more than there is for a gate", d => Short(d, gates + 0x16, 2));
        Add("a gate with edges from a negative number", d => Short(d, gates + 0x14, -1));
        Add("links that a gate can't have", d => { Short(d, gates + 0x20, 2, 1); Short(d, gates + 0x24 + 0x22, -1); });
        Add("no links, from a number that is not there", d => Short(d, gates + 0x20, 0, -1));
        Add("links to gates that are not there", d => { Put(d, links + 4, -1); Put(d, links + 0x10, 2); });
        Add("gates of meshes that are not there", d => Short(d, order, 2, -1));

        foreach (var (at, what) in new[] { (counts, "vertices"), (counts + 4, "faces"), (counts + 6, "edges"), (counts + 8, "gates"), (counts + 10, "gates in front") })
            Add($"negative {what} in a mesh", d => { if (at == counts) Put(d, at, -1); else Short(d, at, -1); });
        Add("far too many gates in a mesh", d => Short(d, counts + 8, 0x7FFF));
        Add("no faces and no tree", d => { Short(d, counts + 4, 0, 0); Put(d, parts + 4 * size, -1, -1); });
        Add("a face with a vertex that is not there", d => Short(d, faces + 2, 4));
        Add("a face with an edge that is not there", d => Short(d, faces + 0xC + 10, 10));
        foreach (var field in new[] { 0, 2, 5, 7 }) Add($"an edge with a wrong number {field}", d => Short(d, edges + field * 2, field < 2 ? 4 : field < 6 ? 10 : 2));

        Add("a node of the search tree under itself", d => Short(d, tree + 6, 0));
        Add("a node of the search tree that is not there", d => Short(d, tree + 4, 0x7FFF));
        Add("nothing in the search tree", d => Short(d, tree + 4, -1, -1));
        Add("a list in the search tree with a negative length", d => Short(d, tree + 0x18 + 8, -1));
        foreach (var first in new[] { 2, 0x8000 }) Add($"a list in the search tree from number {first}, past the end", d => Short(d, tree + 0x18 + 8, 1, first));
        foreach (var face in new[] { 2, -1 }) Add($"face {face} in the search tree, which is not there", d => Short(d, list, face));
    }
}
