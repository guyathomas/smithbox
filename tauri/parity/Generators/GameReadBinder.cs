using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The game file check: archives, of both generations.</summary>
public sealed class GameReadBinder : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    private const Binder.Format Full = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression;
    private const string Folder = @"N:\GR\data\INTERROOT_win64\";

    /// <summary>One game for each set of rules that differs for archives, but the first generation.</summary>
    private static readonly Game[] Newer = [Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3], DarkSouls2 = [Game.DS2S, Game.DS2];

    private GameReadFixtures _group;

    public void Generate(Fixtures fixtures)
    {
        _group = new GameReadFixtures(fixtures, "binder");
        Bnd4Files();
        Bnd4Ids();
        DarkSouls2Files();
        Bhf4Files();
        FirstGeneration();
        _group.Save();
    }

    #region Files

    private static List<BinderFile> Files(IEnumerable<(int Id, string Name)> files) =>
        files.Select((f, i) => new BinderFile(Binder.FileFlags.Flag1, f.Id, f.Name, new byte[4 + 4 * (i % 3)])).ToList();

    private string Bnd4(string name, Binder.Format format, byte extended, params (int, string)[] files) =>
        _group.File($"{name}.bnd4", new BND4 { Version = "07D7R6", Format = format, Extended = extended, Files = Files(files) }.Write());

    private string Bhf4(string name, byte extended, params (int, string)[] files)
    {
        new BXF4 { Version = "07D7R6", Format = Full, Extended = extended, Unicode = true, Files = Files(files) }.Write(out var bhd, out byte[] _);
        return _group.File($"{name}.bhf4", bhd);
    }

    private string Bnd3(string name, Binder.Format format, params (int, string)[] files) =>
        _group.File($"{name}.bnd3", new BND3 { Version = "07D7R6", Format = format, Files = Files(files) }.Write());

    private string Bhf3(string name, params (int, string)[] files)
    {
        new BXF3 { Version = "07D7R6", Format = Full, Files = Files(files) }.Write(out var bhd, out byte[] _);
        return _group.File($"{name}.bhf3", bhd);
    }

    private static void I32(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at), value);
    private static void I64(byte[] d, int at, long value) => BinaryPrimitives.WriteInt64LittleEndian(d.AsSpan(at), value);

    private void Add<T>(string name, Game[] games, string saveAs, string path, Action<byte[]> edit = null) where T : IGameFileReader, new()
    {
        foreach (var game in games) _group.Add<T>(name, game, saveAs, path, edit ?? (_ => { }));
    }

    #endregion

    private static readonly (int, string)[] Character =
        [(200, Folder + @"chr\c1000\c1000.flver"), (300, Folder + @"chr\c1000\c1000.hkxpwv"), (400, Folder + @"chr\c1000\C1000.HKX"), (1000, Folder + @"chr\c1000\c1000.clm2")];

    private static readonly (int, string)[] Four =
        [(10000, Folder + "n00_00_00_00.hkx"), (20001, Folder + "n01.hkx"), (43999, "/n02.hkx"), (44000, "n03.hkx")];

    private void Bnd4Files()
    {
        const string name = "c1000.chrbnd";
        var full = Bnd4("full", Full, 4, Character);
        var one = Bnd4("one", Full, 0, Character[0]);
        void Edit(string what, Action<byte[]> edit, string path = null, Game[] games = null) => Add<Bnd4GameReader>(what, games ?? [Game.ER], name, path ?? full, edit);
        // Where the lists of the name lookup table are
        int Slots(byte[] d) => (int)BinaryPrimitives.ReadInt64LittleEndian(d.AsSpan((int)BinaryPrimitives.ReadInt64LittleEndian(d.AsSpan(0x38))));
        int Table(byte[] d) => (int)BinaryPrimitives.ReadInt64LittleEndian(d.AsSpan(0x38));

        Add<Bnd4GameReader>("nothing wrong", [.. Newer, .. DarkSouls2, Game.DS1R], name, full);
        Add<Bnd4GameReader>("one file, without a name lookup table", [Game.ER], name, one);
        Add<Bnd4GameReader>("no files", [Game.ER, Game.DS2], name, Bnd4("empty", Full, 0));

        Add<Bnd4GameReader>("found by its content", [Game.ER], "c1000", full, d => d[0x30] = 0);
        Add<Bnd4GameReader>("a split archive's name", [Game.ER], "c1000.TPFBHD", full);
        Add<Bnd4GameReader>("another file", [Game.ER], "c1000.bin", full, d => d[0] = 0);
        Edit("not an archive, by its name", d => d[0] = 0);
        _group.Add<Bnd4GameReader>("shorter than its header", Game.ER, name, full, d => d[..0x3F]);
        _group.Add<Bnd4GameReader>("shorter than any archive", Game.ER, name, full, d => d[..3]);

        Edit("byte 4 is set", d => d[4] = 1);
        Edit("byte 5 is set", d => d[5] = 1);
        Edit("entries too small for the format", d => I64(d, 0x20, 0x20));
        Edit("entries of a negative size", d => I64(d, 0x20, -1));
        Edit("entries larger than the format needs", d => I64(d, 0x20, 0x28), one);
        Edit("more files than fit", d => I32(d, 0xC, uint.MaxValue));
        Edit("entries whose size wraps around", d => I64(d, 0x20, 1L << 62));
        Edit("entries whose size wraps around, more than a list can hold", d => { I64(d, 0x20, 1L << 33); I32(d, 0xC, 1U << 31); });
        Edit("another header size", d => I64(d, 0x10, 0x30));
        Edit("big endian", d => d[9] = 1);
        Edit("names of another kind", d => d[0x30] = 0, games: [Game.ER, Game.DS2S]);
        Edit("a file without a name", d => I32(d, 0x40 + 0x24 + 0x20, 0));
        Edit("a name outside the file", d => I32(d, 0x40 + 0x24 + 0x20, 0x10000));
        Edit("a name without an end", d => I32(d, 0x40 + 0x20, (uint)d.Length - 2));

        Edit("no name lookup table where it should be", d => I64(d, 0x38, 0));
        Edit("a name lookup table outside the file", d => I64(d, 0x38, d.Length - 0xF));
        Edit("a name lookup table that starts in the header", d => I64(d, Table(d), 0x3F));
        Edit("a name lookup table with its list outside the file", d => I64(d, Table(d), d.Length - 0x1F));
        Edit("a name lookup table without groups", d => I32(d, Table(d) + 8, 0));
        Edit("a name lookup table with too many groups", d => I32(d, Table(d) + 8, 0x10000));
        Edit("groups that go past the end of the table", d => { for (var i = 0; i < d[Table(d) + 8]; i++) I32(d, Table(d) + d[Table(d) + 0xC] + 8 * i, 5); });
        Edit("a wrong number in the name lookup table", d => d[Slots(d)] ^= 1);
        Edit("a wrong file in the name lookup table", d => d[Slots(d) + 0x1C] ^= 4);

        Edit("files without data", d => { d[0x40] = 0; I32(d, 0x40 + 0x18, uint.MaxValue); }, games: [Game.ER, Game.DS2S]);
        Edit("compressed files", d => d[0x40] = d[0x64] = 0xC0, games: [Game.ER, Game.DS2S]);
        Edit("compressed files without data", d => d[0x40] = 0x80);
        Edit("a file outside the archive", d => I32(d, 0x40 + 0x18, (uint)d.Length));
        Edit("a file of a negative size", d => I64(d, 0x40 + 8, -2), games: [Game.ER, Game.DS2]);

        // The kinds of entries, with a file outside the archive to see how it is named in messages
        foreach (var (format, kind) in new[]
                 {
                     (Binder.Format.None, "nothing"), (Binder.Format.IDs, "ids"), (Binder.Format.Names1, "names"), (Binder.Format.LongOffsets, "long"),
                     (Full | Binder.Format.LongOffsets, "all"), (Binder.Format.IDs | Binder.Format.LongOffsets, "ids_long"),
                 })
        {
            var path = Bnd4(kind, format, 0, Character[0], Character[1]);
            var data = format.HasFlag(Binder.Format.Compression) ? 0x18 : 0x10;
            Add<Bnd4GameReader>($"entries with {format}", [Game.ER, Game.DS2S], name, path, d => d[0x40 + data + 1] = 0x77);
        }

        _group.Fuzz<Bnd4GameReader>(Game.ER, name, full, 500);
        _group.Fuzz<Bnd4GameReader>(Game.DS2S, "c1000.bnd", full, 200);
        _group.Fuzz<Bnd4GameReader>(Game.ER, name, _group.File("table.bnd4", new BND4
        {
            Version = "07D7R6", Format = Full | Binder.Format.LongOffsets, Files = Files(Enumerable.Range(0, 40).Select(i => (i, $"/m10/M10_{i * i}.tpf"))),
        }.Write()), 300);
    }

    private void Bnd4Ids()
    {
        var four = Bnd4("four", Full, 4, Four);
        foreach (var kind in new[] { "anibnd", "behbnd", "mapbnd", "geombnd", "nvmhktbnd", "NVMHKTBND", "objbnd" })
            Add<Bnd4GameReader>($"files out of order in a {kind}", [Game.ER], $"m10.{kind}", four, d => I32(d, 0x64 + 0x1C, 9999));
        Add<Bnd4GameReader>("IDs of navmeshes", [.. Newer], "m10.nvmhktbnd", four);
        Add<Bnd4GameReader>("IDs that are no navmeshes", [Game.NR], "m10.nvmhktbnd", four,
            d => { foreach (var (i, id) in new[] { 9999u, 30000u, 39999u, uint.MaxValue }.Index()) I32(d, 0x40 + 0x24 * i + 0x1C, id); });

        var models = Bnd4("models", Full, 4, Enumerable.Range(0, 6).Select(i => (i, i < 4 ? $@"parts\{i}.flver" : $@"parts\{i}.TPF")).ToArray());
        void Ids(string name, string kind, Game[] games, params uint[] ids) =>
            Add<Bnd4GameReader>(name, games, $"wp_a_0100.{kind}", models, d => { foreach (var (i, id) in ids.Index()) I32(d, 0x40 + 0x24 * i + 0x1C, id); });

        Ids("models and textures of a character", "chrbnd", [Game.ER, Game.AC6], 199, 200, 201, 203, 204, 100);
        Ids("other models of a character", "chrbnd", [Game.ER, Game.AC6], 204, uint.MaxValue, 0, 1100, 200, 200);
        Ids("models and textures of parts", "partsbnd", [Game.ER, Game.AC6], 200, 203, 204, 1103, 103, 104);
        Ids("other models and textures of parts", "partsbnd", [Game.ER], 199, 300, 1104, uint.MaxValue, 99, 200);
        Add<Bnd4GameReader>("models without names", [Game.ER], "wp.partsbnd", models, d => I32(d, 0x40 + 0x20, 0));
        Add<Bnd4GameReader>("the game's own mistake", [Game.SDT], "wp_a_9501.partsbnd", models);
        Add<Bnd4GameReader>("a file the game doesn't open", [Game.SDT], "wp_a_0100_m.partsbnd", models, d => d[0x40] = 0);

        // More than are kept for each rule
        Add<Bnd4GameReader>("many files out of order", [Game.ER], "m10.mapbnd",
            Bnd4("many", Full, 0, Enumerable.Range(0, 24).Select(i => (100 - i, $"{i}")).ToArray()));
        _group.Fuzz<Bnd4GameReader>(Game.AC6, "wp.partsbnd", models, 200);
    }

    private void DarkSouls2Files()
    {
        var model = Bnd4("model", Full, 0, (0, "o19_1001.FLV"), (1, "o19_1001.flv.txt"), (2, "o19_1010.tpf"));
        void Named(string what, string saveAs, Action<byte[]> edit = null) => Add<Bnd4GameReader>(what, DarkSouls2, saveAs, model, edit);

        Named("a model with the archive's name", "O19_1001.bnd");
        Named("a model with another name", "o19_1002.BND");
        Named("a model with another name, the game's own mistake", "o19_1010.bnd");
        Named("a model with another name, in another kind of archive", "o19_1002.mapbnd");
        Named("no model", "o19_1002.bnd", d => I32(d, 0x40 + 0x20, BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(0x64 + 0x20))));
        var folder = Bnd4("model_in_folder", Full, 0, (0, @"obj\o19_1001.flv"), (1, "o19_1003.flv"));
        Add<Bnd4GameReader>("a model in a folder", DarkSouls2, "o19_1001.bnd", folder);
        Add<Bnd4GameReader>("the second model has the archive's name", DarkSouls2, "o19_1003.bnd", folder);
    }

    private void Bhf4Files()
    {
        const string name = "m10_00.tpfbhd";
        var four = Bhf4("four", 4, Four);
        void Edit(string what, Action<byte[]> edit, params Game[] games) => Add<Bhf4GameReader>(what, games.Length > 0 ? games : [Game.ER], name, four, edit);

        Add<Bhf4GameReader>("nothing wrong", [.. Newer, .. DarkSouls2, Game.DS1R], name, four);
        Add<Bhf4GameReader>("no files", [Game.ER], name, Bhf4("empty", 0));
        Add<Bhf4GameReader>("found by its content", [Game.ER], "a", four);
        Add<Bhf4GameReader>("another file", [Game.ER], "m10.bhd", four, d => d[0] = 0);
        Edit("the header of a whole archive", d => "BND4"u8.CopyTo(d), Game.ER, Game.DS2, Game.DS2S);
        Edit("no archive", d => d[0] = 0, Game.ER, Game.DS2);
        _group.Add<Bhf4GameReader>("shorter than its header", Game.ER, name, four, d => d[..0x3F]);
        Edit("byte 4 is set", d => d[4] = 1);
        Edit("a wrong number in the name lookup table", d => d[(int)BinaryPrimitives.ReadInt64LittleEndian(d.AsSpan((int)BinaryPrimitives.ReadInt64LittleEndian(d.AsSpan(0x38))))] ^= 1, Game.ER, Game.DS2);

        void Ranges(string what, params (long Data, long Size)[] files) => Edit(what, d =>
        {
            foreach (var (i, (data, size)) in files.Index())
            {
                I64(d, 0x40 + 0x24 * i + 8, size);
                I32(d, 0x40 + 0x24 * i + 0x18, (uint)data);
            }
        });
        Ranges("files that start in the header of the data", (0x2F, 0x10), (0x30, 0x10), (0, 0), (0x10, -1));
        Ranges("files that overlap", (0x100, 0x100), (0x80, 0x81), (0x1FF, 1), (0x200, 1));
        Ranges("files that share their data", (0x100, 0x100), (0x100, 0x80), (0x180, 0x10), (0x200, 0x10));
        Ranges("a file that goes on for longer than there are numbers", (0x100, long.MaxValue), (0x180, 0x10), (0x200, 0x10), (0x208, 0x10));
        Edit("a file without a name in the header of the data", d => { I32(d, 0x40 + 0x18, 0); I32(d, 0x40 + 0x20, 0); });

        _group.Fuzz<Bhf4GameReader>(Game.ER, name, four, 300);
        _group.Fuzz<Bhf4GameReader>(Game.DS2, name, four, 100);
    }

    private void FirstGeneration()
    {
        Game[] game = [Game.DS1R];
        const string name = "c1000.chrbnd";
        var full = Bnd3("full", Full, Character);
        void Edit(string what, Action<byte[]> edit, string saveAs = name) => Add<Bnd4GameReader>(what, game, saveAs, full, edit);

        Add<Bnd4GameReader>("nothing wrong", [Game.DS1R, Game.ER], name, full);
        Add<Bnd4GameReader>("no files", game, name, Bnd3("empty", Full));
        Edit("not an archive", d => d[0] = 0);
        _group.Add<Bnd4GameReader>("shorter than its header", Game.DS1R, name, full, d => d[..0x1F]);
        Edit("big endian", d => d[0xD] = 1);
        Edit("big endian in another way", d => d[0xE] = 1);
        Edit("big endian, the game's own mistake", d => d[0xD] = 1, "m99_99_97_00.nvmbnd");
        Edit("more files than fit", d => I32(d, 0x10, uint.MaxValue));
        Edit("a file without a name", d => I32(d, 0x20 + 0x10, 0));
        Edit("a name outside the file", d => I32(d, 0x20 + 0x10, 0x10000));
        Edit("a file outside the archive", d => I32(d, 0x20 + 8, (uint)d.Length));
        Edit("a compressed file", d => d[0x20] = 0xC0);
        Edit("a file without data", d => d[0x20] = 0);
        Edit("a model with another ID", d => I32(d, 0x20 + 0xC, 201));
        Edit("files out of order", d => I32(d, 0x20 + 0xC, 401), "c1000.anibnd");
        foreach (var (format, kind) in new[]
                 {
                     (Binder.Format.None, "nothing"), (Binder.Format.IDs, "ids"), (Binder.Format.Names1, "names"), (Binder.Format.LongOffsets, "long"),
                     (Full | Binder.Format.LongOffsets, "all"), (Binder.Format.IDs | Binder.Format.LongOffsets, "ids_long"),
                 })
            Add<Bnd4GameReader>($"entries with {format}", game, name, Bnd3(kind, format, Character[0], Character[1]), d => d[0x20 + 8 + 1] = 0x77);

        const string split = "m10_00.tpfbhd";
        var four = Bhf3("four", Four);
        void EditSplit(string what, Action<byte[]> edit) => Add<Bhf4GameReader>(what, game, split, four, edit);
        Add<Bhf4GameReader>("nothing wrong", [Game.DS1R, Game.ER], split, four);
        Add<Bhf4GameReader>("found by its content", game, "a", four);
        EditSplit("no archive", d => d[0] = 0);
        _group.Add<Bhf4GameReader>("shorter than its header", Game.DS1R, split, four, d => d[..0x1F]);
        EditSplit("big endian", d => d[0xD] = 1);
        EditSplit("files that start in the header of the data, and overlap", d => { I32(d, 0x28, 0xF); I32(d, 0x40, 0x10); I32(d, 0x58, 0x12); });

        _group.Fuzz<Bnd4GameReader>(Game.DS1R, name, full, 400);
        _group.Fuzz<Bhf4GameReader>(Game.DS1R, split, four, 200);
    }
}
