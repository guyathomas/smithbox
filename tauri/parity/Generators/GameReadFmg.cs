using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The game file check: text files.</summary>
public sealed class GameReadFmg : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    private GameReadFixtures _group;

    public void Generate(Fixtures fixtures)
    {
        _group = new GameReadFixtures(fixtures, "fmg");
        var wide = Texts("wide", FMG.FMGVersion.DarkSouls3);
        var narrow = Texts("narrow", FMG.FMGVersion.DarkSouls1);

        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3, Game.DS2S, Game.DS2, Game.DS1R })
        {
            _group.Add<FmgGameReader>("64-bit offsets", game, "item.fmg", wide, _ => { });
            _group.Add<FmgGameReader>("32-bit offsets", game, "item.fmg", narrow, _ => { });
        }
        Problems(Game.ER, wide, 0x18, 0x28, 0x10, 8);
        Problems(Game.DS1R, narrow, 0x14, 0x1C, 0xC, 4);

        void Add(string what, Action<byte[]> edit) => _group.Add<FmgGameReader>(what, Game.ER, "item.fmg", wide, edit);
        Add("an offset of the texts that wraps around", d => { I64(d, 0x18, long.MaxValue - 7); I32(d, 0x28 + 0x10, 1); });
        Add("a negative offset of a text", d => I64(d, Texts(d), -2));

        const string files = "sb-scripts/fmg";
        foreach (var name in new[] { "DarkSouls3_le_sjis", "DarkSouls3_le_utf16", "DarkSouls3_le_utf16_empty", "DarkSouls3_be_utf16", "DemonsSouls_le_utf16" })
            _group.Add<FmgGameReader>(name, Game.ER, "item.fmg", $"{files}/{name}.bin", _ => { });
        foreach (var name in new[] { "DarkSouls1_le_utf16", "DarkSouls1_le_utf16_empty", "DarkSouls1_be_sjis" })
            _group.Add<FmgGameReader>(name, Game.DS2, "item.fmg", $"{files}/{name}.bin", _ => { });

        _group.Fuzz<FmgGameReader>(Game.ER, "item.fmg", wide, 500);
        _group.Fuzz<FmgGameReader>(Game.DS2, "item.fmg", narrow, 500);
        _group.Fuzz<FmgGameReader>(Game.NR, "item.fmg", $"{files}/DarkSouls3_le_utf16.bin", 200);
        _group.Fuzz<FmgGameReader>(Game.DS1R, "item.fmg", $"{files}/DarkSouls1_le_utf16.bin", 200);
        _group.Save();
    }

    /// <summary>Groups of 4, 1 and 3 texts, the second of them without text.</summary>
    private string Texts(string name, FMG.FMGVersion version)
    {
        var fmg = new FMG(version) { Unicode = true };
        foreach (var id in new[] { 10, 11, 12, 13, 100, 1000, 1001, 1002 })
            fmg.Entries.Add(new FMG.Entry(fmg, id, id == 11 ? null : $"Text {id}"));
        return _group.File($"{name}.fmg", fmg.Write());
    }

    private static void I32(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at), value);
    private static void I64(byte[] d, int at, long value) => BinaryPrimitives.WriteInt64LittleEndian(d.AsSpan(at), value);
    private static int Texts(byte[] d) => (int)BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(0x18));

    private void Problems(Game game, string path, int table, int groups, int stride, int size)
    {
        void Add(string what, Action<byte[]> edit) => _group.Add<FmgGameReader>(what, game, "item.fmg", path, edit);
        int List(byte[] d) => (int)BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(table));

        _group.Add<FmgGameReader>("another file", game, "item.fmg.bak", path, _ => { });
        _group.Add<FmgGameReader>("shorter than its header", game, "ITEM.FMG", path, d => d[..(groups - 1)]);
        Add("console byte order", d => d[1] = 1);
        Add("an unknown version", d => d[2] = 3);
        Add("not in UTF-16", d => d[8] = 0);
        Add("no groups", d => { I32(d, 0xC, 0); I32(d, table, 0); });
        Add("more groups than fit", d => I32(d, 0xC, uint.MaxValue));
        Add("no list of texts", d => I32(d, table, 0));
        Add("a list of texts outside the file", d => I32(d, table, (uint)d.Length - 0x1F));
        Add("groups out of order", d => I32(d, groups + stride + 4, 13));
        Add("a group that ends before it starts", d => I32(d, groups + 8, 9));
        Add("a group with very many texts", d => I32(d, groups + stride * 2 + 8, 0xFFFFFFFE));
        Add("a group with a negative place in the list", d => I32(d, groups, uint.MaxValue));
        Add("texts outside the file", d => { I32(d, List(d), (uint)d.Length); I32(d, List(d) + size, (uint)d.Length - 1); });
        Add("a text without an end", d => { d[^2] = 1; });
    }
}
