using System.Buffers.Binary;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: the Havok files of an anibnd against the compendium in it.</summary>
public sealed class GameReadAnibndHkx : IFixtureGenerator
{
    private const int CompendiumId = 7_000_000, FirstAnimation = 1_000_000_000;

    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "anibnd-hkx");
        // The names have the folders of the game, or none
        var newer = group.File("bnd4.anibnd", Bnd4(
            (1_000_000, @"N:\GR\skeleton.hkx", Tagfile(0x1122334455667788)), (FirstAnimation, "a000_000000.hkx", Tagfile(5)),
            (FirstAnimation + 1, "a000_000001.hkx", Tagfile(null)), (CompendiumId, @"N:\GR\c0000.compendium", Compendium(5, 0x1122334455667788)),
            (5_000_000, "a00.tae", new byte[12])));
        var packfiles = group.File("packfiles.anibnd", Bnd4(
            (1_000_000, "skeleton.hkx", new byte[16]), (FirstAnimation, "a000_000000.hkx", [0x57, 0xE0, 0xE0, 0x57, 0, 0, 0, 0]),
            (-1, "a999_000000.hkx", [0x57, 0xE0, 0xE0, 0x57, 0, 0, 0, 0])));
        var older = group.File("bnd3.anibnd", Bnd3(
            (1_000_000, "skeleton.hkx", Tagfile(5)), (0, @"hkx\a00_0000.hkx", Tagfile(5)), (999_999, "a99_9999.hkx", Tagfile(null)), (CompendiumId, "c.compendium", Compendium(5))));

        void Add(string name, Game game, string path, Action<byte[]> edit = null, string saveAs = "c0000.anibnd") =>
            group.Add<AnibndHkxReader>(name, game, saveAs, path, edit ?? (_ => { }));
        void Er(string name, Action<byte[]> edit) => Add(name, Game.ER, newer, edit);

        Add("animations with a compendium", Game.ER, newer);
        foreach (var game in new[] { Game.DS3, Game.DS1R, Game.DS2S })
        {
            Add("tagfiles", game, newer);
            Add("packfiles", game, packfiles);
        }
        Add("packfiles", Game.ER, packfiles);
        Add("an older archive", Game.ER, older);
        Add("an older archive", Game.DS1R, older);
        foreach (var (game, path, count) in new[] { (Game.ER, newer, 300), (Game.DS1R, older, 300), (Game.DS3, packfiles, 100), (Game.DS2S, packfiles, 10) })
            group.Fuzz<AnibndHkxReader>(game, "c0000.anibnd", path, Seeds(count));

        Er("no compendium", d => Put(d, Entry(3) + 0x1C, CompendiumId + 1));
        Er("a compendium without one of the IDs", d => d[At(d, "TCID") + 4]++);
        Er("a compendium without the other ID", d => d[At(d, "TCID") + 12]++);
        Er("a compendium with half an ID", d => { d[At(d, "TCID") - 1] = 0x14; });
        Er("a compendium that is a normal file", d => "TAG0"u8.CopyTo(d.AsSpan(At(d, "TCM0"))));
        Er("a compendium without a list of IDs", d => "XXXX"u8.CopyTo(d.AsSpan(At(d, "TCID"))));
        Er("the first of two compendiums counts", d => { Put(d, Entry(1) + 0x1C, CompendiumId); "TCM0"u8.CopyTo(d.AsSpan(Data(d, 1) + 4)); "TCID"u8.CopyTo(d.AsSpan(At(d, "TCRF"))); });
        Er("the first of two compendiums has no IDs", d => Put(d, Entry(4) + 0x1C, CompendiumId));
        Er("an animation that isn't a tagfile", d => "XXXX"u8.CopyTo(d.AsSpan(Data(d, 2) + 4)));
        Er("an animation that is a compendium", d => "TCM0"u8.CopyTo(d.AsSpan(Data(d, 1) + 4)));
        Er("another file that isn't a tagfile", d => "XXXX"u8.CopyTo(d.AsSpan(Data(d, 0) + 4)));
        Er("a section with a size of 7", d => d[At(d, "SDKV") - 1] = 7);
        Er("a section past the end", d => d[At(d, "SDKV") - 2] = 9);
        Er("a short reference", d => d[At(d, "TCRF") - 1] = 15);
        Er("a file outside the archive", d => Put(d, Entry(3) + 0x18, 0x10000));
        Er("a file of 7 bytes", d => Put(d, Entry(3) + 0x10, 7));
        Er("a file with a negative size", d => Put(d, Entry(3) + 0x14, -1));
        Er("a file without a name", d => { Put(d, Entry(0) + 0x20, 0x10000); d[At(d, "TCID") + 12]++; });
        Er("a name without an end", d => Put(d, Entry(0) + 0x20, d.Length - 2));
        Er("more files than fit", d => Put(d, 0xC, 0x7FFFFFFF));
        foreach (var id in new[] { 999_999_999, FirstAnimation, -1 })
            Er($"no tagfile with the ID {id}", d => { "XXXX"u8.CopyTo(d.AsSpan(Data(d, 1) + 4)); Put(d, Entry(1) + 0x1C, id); });
        Er("an archive with other fields", d => d[0x31] = 0x54);
        Er("an archive with longer entries", d => d[0x20] = 0x28);
        Er("another file", d => d[3] = (byte)'5');
        Add("another name", Game.ER, newer, saveAs: "c0000.chrbnd");
        Add("a name in capitals", Game.ER, newer, d => Put(d, Entry(3) + 0x1C, 1), "C0000.ANIBND.DCX");
        group.Add<AnibndHkxReader>("less than a header", Game.ER, "c0000.anibnd", newer, d => d[..0x3F]);

        Add("no packfile", Game.DS3, packfiles, d => d[Data(d, 1)] = 0);
        Add("no packfile with the ID -1", Game.DS3, packfiles, d => d[Data(d, 2)] = 0);

        void Old(string name, Action<byte[]> edit) => Add(name, Game.DS1R, older, edit);
        Old("no compendium", d => Put(d, 0x20 + 3 * 0x18 + 0xC, 1_000_001));
        foreach (var id in new[] { 999_999, 1_000_000, -1 })
            Old($"no tagfile with the ID {id}", d => { "XXXX"u8.CopyTo(d.AsSpan(I32(d, 0x20 + 0x18 + 8) + 4)); Put(d, 0x20 + 0x18 + 0xC, id); });
        Old("entries without a second size", d => d[0xC] = 0x70);
        Old("entries without IDs", d => d[0xC] = 0x34);
        Old("another byte order", d => d[0xD] = 1);
        Old("a file without a name", d => { Put(d, 0x20 + 0x10, 0x10000); Put(d, 0x20 + 3 * 0x18 + 0xC, 1_000_001); });
        Old("more files than fit", d => Put(d, 0x10, -1));

        group.Save();
    }

    /// <summary>HKX_SEEDS multiplies how many damaged files there are, as for GameReadHkx.</summary>
    private static int Seeds(int count) => count * int.Parse(Environment.GetEnvironmentVariable("HKX_SEEDS") ?? "1");

    private static int I32(byte[] data, int at) => BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(at));

    private static void Put(byte[] data, int at, int value) => BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(at), value);

    private static int Entry(int index) => 0x40 + index * 0x24;

    private static int Data(byte[] archive, int index) => I32(archive, Entry(index) + 0x18);

    private static int At(byte[] data, string text) => data.AsSpan().IndexOf(Encoding.ASCII.GetBytes(text));

    #region Files

    private static byte[] Section(string id, params byte[][] content)
    {
        var data = content.SelectMany(c => c).ToArray();
        var header = new byte[8];
        BinaryPrimitives.WriteUInt32BigEndian(header, (uint)data.Length + 8 | 0x40000000);
        Encoding.ASCII.GetBytes(id).CopyTo(header, 4);
        return [.. header, .. data];
    }

    /// <summary>The start of a tagfile, with the ID of the compendium that has its types</summary>
    private static byte[] Tagfile(ulong? id) =>
        Section("TAG0", Section("SDKV", "20180100"u8.ToArray()), id is { } known ? Section("TCRF", BitConverter.GetBytes(known), new byte[16]) : Section("TYPE"));

    private static byte[] Compendium(params ulong[] ids) => Section("TCM0", Section("TCID", ids.SelectMany(BitConverter.GetBytes).ToArray()), Section("TYPE"));

    private static byte[] Bnd4(params (int Id, string Name, byte[] Data)[] files)
    {
        var entries = Entry(files.Length);
        var archive = new List<byte>(new byte[entries]);
        var header = new byte[entries];
        "BND4"u8.CopyTo(header);
        Put(header, 0xC, files.Length);
        (header[0x20], header[0x30], header[0x31]) = (0x24, 1, 0x74);
        foreach (var (index, (id, name, data)) in files.Index())
        {
            var entry = Entry(index);
            Put(header, entry + 0x20, archive.Count);
            archive.AddRange(Encoding.Unicode.GetBytes(name + "\0"));
            while (archive.Count % 8 != 0) archive.Add(0);
            (header[entry], header[entry + 4], header[entry + 5], header[entry + 6], header[entry + 7]) = (0x40, 0xFF, 0xFF, 0xFF, 0xFF);
            Put(header, entry + 8, data.Length);
            Put(header, entry + 0x10, data.Length);
            Put(header, entry + 0x18, archive.Count);
            Put(header, entry + 0x1C, id);
            archive.AddRange(data);
        }
        return [.. header, .. archive.Skip(entries)];
    }

    private static byte[] Bnd3(params (int Id, string Name, byte[] Data)[] files)
    {
        var entries = 0x20 + files.Length * 0x18;
        var archive = new List<byte>(new byte[entries]);
        var header = new byte[entries];
        "BND3"u8.CopyTo(header);
        header[0xC] = 0x74;
        Put(header, 0x10, files.Length);
        foreach (var (index, (id, name, data)) in files.Index())
        {
            var entry = 0x20 + index * 0x18;
            Put(header, entry + 0x10, archive.Count);
            archive.AddRange(Encoding.ASCII.GetBytes(name + "\0"));
            while (archive.Count % 8 != 0) archive.Add(0);
            header[entry] = 0x40;
            Put(header, entry + 4, data.Length);
            Put(header, entry + 8, archive.Count);
            Put(header, entry + 0xC, id);
            Put(header, entry + 0x14, data.Length);
            archive.AddRange(data);
        }
        return [.. header, .. archive.Skip(entries)];
    }

    #endregion
}
