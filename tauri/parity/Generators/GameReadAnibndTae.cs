using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The game file check: the time acts of a whole ANIBND.</summary>
public sealed class GameReadAnibndTae : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    private const Binder.Format Full = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression;
    private const int Motion = 1_000_000_000, Tae = 3_000_000, NewTae = 5_000_000, Marker = 9_999_999;

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "anibnd-tae");
        Files(group);
        Imports(group);
        FirstGeneration(group);
        group.Save();
    }

    /// <param name="Import">The animation this one imports, or -1</param>
    private readonly record struct Anim(uint Id, int Import = -1, bool Events = false);

    private readonly record struct Inner(int Id, string Name, byte[] Data);

    private static uint U32(byte[] d, int at) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(at));
    private static void Put(byte[] d, int at, long value, int size = 4)
    {
        for (var i = 0; i < size; i++) d[at + i] = (byte)(value >> 8 * i);
    }

    // Where the parts of a time act are, after its header of 0x40 bytes
    private const int Block = 0x40, Groups = 0x70, Ranges = 0x80;
    private const int EntrySize = 0x10, BodySize = 0x28 + 0x10 + 0x10;
    private static int Entry(int count, int i) => Ranges + count * 0x10 + i * EntrySize;
    private static int Body(int count, int i) => Entry(count, count) + i * BodySize;

    /// <summary>A time act with only what this check reads. Each animation has a range of its own.</summary>
    private static byte[] Act(params Anim[] anims)
    {
        var d = new byte[Body(anims.Length, anims.Length)];
        Put(d, 0x18, 1);
        Put(d, 0x20, Block, 8);
        Put(d, Block + 4, anims.Length);
        Put(d, Block + 0x10, Groups, 8);
        Put(d, Groups, anims.Length);
        Put(d, Groups + 8, Ranges, 8);
        foreach (var (i, anim) in anims.Index())
        {
            var (range, entry, body) = (Ranges + i * 0x10, Entry(anims.Length, i), Body(anims.Length, i));
            Put(d, range, anim.Id);
            Put(d, range + 4, anim.Id);
            Put(d, range + 8, entry, 8);
            Put(d, entry, anim.Id);
            Put(d, entry + 8, body, 8);
            Put(d, body + 0x18, body + 0x28, 8);
            if (anim.Events) { Put(d, body + 0x20, 1); Put(d, body + 0x24, 2); }
            Put(d, body + 0x28, anim.Import < 0 ? 0 : 1);
            Put(d, body + 0x30, body + 0x38, 8);
            Put(d, body + 0x40, anim.Import);
        }
        return d;
    }

    /// <summary>The same for the first generation. Its parts are 0x20, 8, 0xC, 8, 0x1C, 8 and 0xC bytes long.</summary>
    private static byte[] OldAct(params Anim[] anims)
    {
        int count = anims.Length, entries = 0x68 + count * 0xC, bodies = entries + count * 8;
        var d = new byte[bodies + count * 0x30];
        Put(d, 0x14, 1);
        Put(d, 0x18, 0x40);
        Put(d, 0x44, count);
        Put(d, 0x4C, 0x60);
        Put(d, 0x60, count);
        Put(d, 0x64, 0x68);
        foreach (var (i, anim) in anims.Index())
        {
            var (range, entry, body) = (0x68 + i * 0xC, entries + i * 8, bodies + i * 0x30);
            Put(d, range, anim.Id);
            Put(d, range + 4, anim.Id);
            Put(d, range + 8, entry);
            Put(d, entry, anim.Id);
            Put(d, entry + 4, body);
            Put(d, body + 0x18, body + 0x1C);
            Put(d, body + 0x20, body + 0x24);
            d[body + 0x29] = (byte)(anim.Import < 0 ? 0 : 1);
            Put(d, body + 0x2C, anim.Import);
        }
        return d;
    }

    private static List<BinderFile> Contents(Inner[] files) => files.Select(f => new BinderFile(Binder.FileFlags.Flag1, f.Id, $@"N:\{f.Name}", f.Data)).ToList();
    private static byte[] Bnd4(params Inner[] files) => new BND4 { Version = "07D7R6", Format = Full, Unicode = true, Files = Contents(files) }.Write();
    private static byte[] Bnd3(params Inner[] files) => new BND3 { Version = "07D7R6", Format = Full, Files = Contents(files) }.Write();

    /// <summary>Where a BND4 has the ID of a file</summary>
    private static int IdAt(int file) => 0x40 + file * 0x24 + 0x1C;

    /// <summary>Two motions, three time acts and one file of another kind</summary>
    private static readonly Inner[] Usual =
    [
        new(Motion, "a00.hkx", [1]), new(Motion + 1_000_100, "a01.hkx", [2]), new(1, "ver_0001.txt", [3]),
        new(Tae, "a00.tae", Act(new(0), new(100, 1_000_100), new(7_000_000, 1_000_300))), new(Tae + 1, "a01.tae", Act(new(100, -1, true), new(300, 100))),
        new(Tae + 7, "a07.TAE", Act(new(5, 0), new(6))),
    ];

    private const string Path = "sb-gameread/anibnd-tae/usual.anibnd";

    private static void Files(GameReadFixtures group)
    {
        var usual = Bnd4(Usual);
        group.File("usual.anibnd", usual);
        void Add(string name, Action<byte[]> edit = null, Game game = Game.ER, string saveAs = "c1000.anibnd") => group.Add<AnibndTaeReader>(name, game, saveAs, Path, edit ?? (_ => { }));

        foreach (var game in new[] { Game.ER, Game.SDT, Game.DS2S }) Add("a usual archive", game: game);
        foreach (var name in new[] { "C1000.ANIBND.dcx", "c1000.objbnd" }) Add($"saved as {name}", saveAs: name);
        Add("another file", d => d[0] = 0);
        Add("an archive of another format", d => d[0x31] = 0x54);
        group.Add<AnibndTaeReader>("cut off in its header", Game.ER, "c1000.anibnd", Path, d => d[..0x3F]);
        group.Add<AnibndTaeReader>("cut off in its entries", Game.ER, "c1000.anibnd", Path, d => d[..0x100]);
        Add("a name outside the archive", d => Put(d, IdAt(4) + 4, d.Length));
        Add("a name without an end", d => { Put(d, IdAt(4) + 4, d.Length - 2); Put(d, d.Length - 2, 0x4141, 2); });

        // As many places as each game has for time acts, and how many IDs belong to them
        foreach (var game in new[] { Game.ER, Game.SDT })
        {
            var slots = GameReadProfile.For(game).TaeSlots;
            Add("the first ID without a place", d => Put(d, IdAt(4), Tae + slots), game);
            Add("the last ID with a place", d => Put(d, IdAt(4), Tae + slots - 1), game);
        }
        foreach (var id in new[] { Tae - 1, 3_999_999, 4_000_000, int.MinValue, Marker }) Add($"a time act with ID {id}", d => Put(d, IdAt(4), id));
        Add("a marker for new IDs", d => Put(d, IdAt(2), Marker));
        Add("a marker and new IDs", d => { Put(d, IdAt(2), Marker); for (var i = 3; i < 6; i++) Put(d, IdAt(i), U32(d, IdAt(i)) + NewTae - Tae); });
        Add("two time acts with the same ID", d => Put(d, IdAt(4), Tae));
        Add("a time act outside the archive", d => Put(d, IdAt(4) - 4, d.Length));
        Add("a time act that is too short", d => Put(d, IdAt(4) - 0x14, 0x37));
        Add("a time act with an odd extension", d => d[U32(d, IdAt(4) + 4) + 2 * 6] = (byte)'x');

        // Whatever the time act itself has wrong is left to its own reader
        int In(byte[] d, int at) => (int)U32(d, IdAt(3) - 4) + at;
        Add("no animations", d => Put(d, In(d, 0x18), 0));
        Add("fewer animations than there are", d => Put(d, In(d, Block + 4), 1));
        Add("ranges outside the file", d => Put(d, In(d, Groups), 0x1000));
        Add("a range the wrong way round", d => Put(d, In(d, Ranges), 1));
        Add("ranges with the same animation", d => { Put(d, In(d, Ranges + 0x10), 0); Put(d, In(d, Ranges + 0x14), 1); });
        Add("animations outside the file", d => Put(d, In(d, Ranges + 0x18), int.MaxValue));
        Add("an animation in another time act", d => d[In(d, Entry(3, 1) + 4)] = 1);
        Add("an animation outside the file", d => Put(d, In(d, Entry(3, 1) + 8), -1, 8));
        Add("an import outside the file", d => Put(d, In(d, Body(3, 1) + 0x30), int.MaxValue));
        Add("something else than an import", d => Put(d, In(d, Body(3, 1) + 0x28), 2));

        foreach (var game in new[] { Game.ER, Game.SDT }) group.Fuzz<AnibndTaeReader>(game, "c1000.anibnd", Path, 150);
    }

    private static void Imports(GameReadFixtures group)
    {
        // The same places in all of them: three animations in the first time act, one in another
        static byte[] Archive(Anim[] first, Anim other, int slot = 1) => Bnd4(new(Motion + 9, "m.hkx", [0]),
            new(Tae, "a00.tae", Act([.. first, .. Enumerable.Range(50, 3 - first.Length).Select(i => new Anim((uint)i))])), new(Tae + slot, "a01.tae", Act(other)));
        var path = group.File("imports.anibnd", Archive([], new(5)));
        void Add(string name, params Anim[] first) => AddTo(Game.ER, name, new(5), 1, first);
        void AddTo(Game game, string name, Anim other, int slot, params Anim[] first) =>
            group.Add<AnibndTaeReader>(name, game, "c0000.anibnd", path, _ => Archive(first, other, slot));

        Add("an import of nothing, with a motion", new Anim(1, 9));
        Add("an import of nothing, with events", new Anim(1, 8, true));
        Add("an import with events of its own", new(1, 2, true), new(2));
        Add("an import of a motion with events of its own", new Anim(1, 9, true));
        Add("an import of itself", new Anim(1, 1));
        Add("two imports of each other", new(1, 2), new(2, 1), new(3, 2));
        Add("an import of an import of nothing", new(1, 2), new(2, 3));
        AddTo(Game.ER, "an ID over a million in the second time act", new(1_000_000), 1, new(1_000_000), new(1_999_999), new(uint.MaxValue, 1_999_999));
        AddTo(Game.ER, "IDs over a million that another time act has", new(5, 9), 1, new(1_000_005), new(1_000_006, 1_000_005));
        foreach (var game in new[] { Game.NR, Game.ER }) AddTo(game, "a mistake in Nightreign's own files", new(34_091, 30_091), 23, new Anim(1, 30_091));
        foreach (var game in new[] { Game.DS3, Game.SDT }) AddTo(game, "a mistake in Dark Souls III's own files", new(5), 1, new Anim(1, 8));

        var chain = group.File("chain.anibnd", Bnd4(new Inner(Tae, "a00.tae", Act([.. Enumerable.Range(0, 33).Select(i => new Anim((uint)i, i + 1)), new(33)]))));
        group.Add<AnibndTaeReader>("33 imports in a row", Game.ER, "c0000.anibnd", chain);
    }

    private static void FirstGeneration(GameReadFixtures group)
    {
        const string name = "c1000.anibnd";
        Inner[] files =
        [
            new(100, "a00_0100.hkx", [1]), new(10_005, "a01_0005.hkx", [2]), new(Tae, "a00.tae", OldAct(new(100, 100), new(101, 10_005), new(20_000))),
            new(Tae + 1, "a01.tae", OldAct(new(5, 102), new(6))), new(4_000_000, "skeleton.hkx", [3]),
        ];
        var path = group.File("usual.bnd3", Bnd3(files));
        void Add(string what, Func<Inner[], Inner[]> edit = null, string saveAs = name) => group.Add<AnibndTaeReader>(what, Game.DS1R, saveAs, path, _ => Bnd3(edit?.Invoke([.. files]) ?? files));
        Func<Inner[], Inner[]> Id(int file, int id) => f => { f[file] = f[file] with { Id = id }; return f; };

        Add("a usual archive");
        group.Add<AnibndTaeReader>("an archive of a newer game", Game.DS1R, name, Path);
        group.Add<AnibndTaeReader>("an archive of an older game", Game.ER, name, path);
        Add("a player", saveAs: "C0000_a00.anibnd");
        Add("the game's own mistake", saveAs: "c5290.anibnd");
        Add("motions in other archives", Id(4, 6_000_000));
        Add("almost motions in other archives", Id(4, 5_999_999));
        Add("a marker at the end", Id(4, Marker));
        Add("a marker and new IDs", f => [.. f.Select(i => i with { Id = i.Id is Tae or Tae + 1 ? i.Id + NewTae - Tae : i.Id == 4_000_000 ? Marker : i.Id })]);
        foreach (var id in new[] { Tae + 299, Tae + 300, Tae - 1, Motion + 5 }) Add($"a time act with ID {id}", Id(3, id));
        Add("an ID over 9999 in the second time act", f => { f[3] = f[3] with { Data = OldAct(new(10_000), new(6)) }; return f; });
        Add("an ID over 9999 that another time act has", f => { f[2] = f[2] with { Data = OldAct(new(100, 100), new(101, 10_005), new(10_005)) }; return f; });

        group.Add<AnibndTaeReader>("no flag for the import", Game.DS1R, name, path, d => d[U32(d, 0x20 + 3 * 0x18 + 8) + 0x68 + 2 * 0xC + 2 * 8 + 0x29] = 0);
        group.Add<AnibndTaeReader>("another format", Game.DS1R, name, path, d => d[0xC] = 0x44);
        group.Add<AnibndTaeReader>("a console file", Game.DS1R, name, path, d => d[0xD] = 1);

        group.Fuzz<AnibndTaeReader>(Game.DS1R, name, path, 250);
    }
}
