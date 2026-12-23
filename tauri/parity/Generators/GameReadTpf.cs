using System.Buffers.Binary;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check of texture packs (TPF) and the DDS files in them.</summary>
public sealed class GameReadTpf : IFixtureGenerator
{
    /// <summary>One of each loader: from the DDS file, by the number in the pack, and through D3DX</summary>
    private static readonly Game[] Games = [Game.ER, Game.DS1R, Game.DS2];

    private const uint Letters = 4, Colours = 0x41, PlainColours = 0x40, Grey = 0x20000, Bumps = 0x80000, Alpha = 2;
    private const uint Cube = 0xFE00, Volume = 0x200000;

    /// <param name="Extra">Blocks after the entry, by the size they say they have</param>
    private sealed record Texture(string Name, byte Format, byte Type, byte[] Dds, params uint[] Extra);

    private sealed record Pixels(uint Flags, string Code = "", uint Bits = 0, uint Red = 0, uint Green = 0, uint Blue = 0, uint Alpha = 0);

    public string Crate => "sb-gameread";

    private GameReadFixtures _group;
    private string _new, _old;

    public void Generate(Fixtures fixtures)
    {
        _group = new GameReadFixtures(fixtures, "tpf");
        _new = _group.File("new.tpf", Pack(1,
            new("flat", 0, 0, Dds(8, 8, 4, new(Letters, "DXT1"), 56)),
            new("cube", 102, 1, Dds(4, 4, 1, new(Letters, "DX10"), 96, 98, Cube)),
            new("volume", 0, 2, Dds(4, 4, 3, new(Grey, Bits: 8, Red: 0xFF), 73, 0, Volume, 4), 4),
            new("Liste 表", 0, 3, Dds(4, 4, 1, new(Letters, "DX10"), 32, 77))));
        _old = _group.File("old.tpf", Pack(0,
            new("flat", 0, 0, Dds(8, 8, 4, new(Letters, "DXT1"), 56)),
            new("cube", 5, 1, Dds(4, 4, 1, new(Letters, "DXT5"), 96, 0, Cube)),
            new("colour", 9, 0, Dds(4, 2, 1, new(Colours, "", 32, 0xFF0000, 0xFF00, 0xFF, 0xFF000000), 32), 0, 12),
            new("packed", 9, 0, Dds(3, 2, 1, new(PlainColours, "", 24, 0xFF0000, 0xFF00, 0xFF), 24))));

        Packs();
        Names();
        Files();
        Kinds();
        Sizes();
        Formats();

        foreach (var (game, file) in new[]
                 {
                     (Game.ER, _new), (Game.NR, _new), (Game.DS3, _old), (Game.DS1R, _old), (Game.DS2, _old), (Game.DS2S, _new),
                     (Game.SDT, "sb-assets/tpf/PC_13.bin"), (Game.DS1R, "sb-assets/tpf/PC_12.bin"), (Game.DS2, "sb-assets/tpf/PC_21.bin"),
                     (Game.AC6, "sb-assets/tpf/cubemap.bin"),
                 })
            _group.Fuzz<TpfGameReader>(game, "a.tpf", file, 50);
        _group.Save();
    }

    private static byte[] Dds(int width, int height, int mips, Pixels pixels, int length, uint format = 0, uint caps2 = 0, int depth = 0, int kind = 3)
    {
        var data = new byte[(pixels.Code == "DX10" ? 0x94 : 0x80) + length];
        void Put(int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), value);

        "DDS "u8.CopyTo(data);
        Put(4, 0x7C);
        Put(0xC, (uint)height);
        Put(0x10, (uint)width);
        Put(0x18, (uint)depth);
        Put(0x1C, (uint)mips);
        Put(0x50, pixels.Flags);
        Encoding.Latin1.GetBytes(pixels.Code).CopyTo(data, 0x54);
        foreach (var (i, value) in new[] { pixels.Bits, pixels.Red, pixels.Green, pixels.Blue, pixels.Alpha }.Index()) Put(0x58 + i * 4, value);
        Put(0x70, caps2);
        if (pixels.Code != "DX10") return data;
        Put(0x80, format);
        Put(0x84, (uint)kind);
        Put(0x8C, (caps2 & Cube) != 0 ? 1u : 2);
        return data;
    }

    private static byte[] Pack(byte encoding, params Texture[] textures)
    {
        var text = encoding == 1 ? Encoding.Unicode : Encoding.ASCII;
        var data = new MemoryStream();
        var writer = new BinaryWriter(data);
        var names = 0x10 + textures.Sum(t => 0x14 + t.Extra.Sum(e => 8 + (int)e));
        var files = names + textures.Sum(t => text.GetByteCount(t.Name + "\0"));
        writer.Write("TPF\0"u8);
        writer.Write(textures.Sum(t => t.Dds.Length));
        writer.Write(textures.Length);
        writer.Write([0, 3, encoding, 0]);
        foreach (var texture in textures)
        {
            writer.Write(files);
            writer.Write(texture.Dds.Length);
            writer.Write([texture.Format, texture.Type, 0, 0]);
            writer.Write(names);
            writer.Write(texture.Extra.Length);
            foreach (var extra in texture.Extra)
            {
                writer.Write(0);
                writer.Write(extra);
                writer.Write(new byte[extra]);
            }
            names += text.GetByteCount(texture.Name + "\0");
            files += texture.Dds.Length;
        }
        foreach (var texture in textures) writer.Write(text.GetBytes(texture.Name + "\0"));
        foreach (var texture in textures) writer.Write(texture.Dds);
        return data.ToArray();
    }

    /// <summary>Changes the pack of the newer games for them, and that of the older ones for those.</summary>
    private void Add(string name, Game game, Action<byte[]> edit) =>
        _group.Add<TpfGameReader>(name, game, "a.tpf", game is Game.DS1R or Game.DS2 ? _old : _new, edit);

    private void Add(string name, Game[] games, Action<byte[]> edit)
    {
        foreach (var game in games) Add(name, game, edit);
    }

    private void Add(string name, Action<byte[]> edit) => Add(name, Games, edit);

    private static int Get(byte[] d, int at) => BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(at));
    private static void Put(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(at), value);

    private static int Entry(byte[] d, int texture)
    {
        var at = 0x10;
        for (; texture > 0; texture--)
        {
            var extra = Get(d, at + 0x10);
            at += 0x14;
            for (; extra > 0; extra--) at += 8 + Get(d, at + 4);
        }
        return at;
    }

    private static int File(byte[] d, int texture) => Get(d, Entry(d, texture));

    private void Packs()
    {
        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3, Game.DS2S, Game.DS1R, Game.DS2 }) Add("a pack without a problem", game, _ => { });
        foreach (var (game, file) in new[]
                 {
                     (Game.ER, "PC_13"), (Game.ER, "PS4_00"), (Game.ER, "PS3_00"), (Game.ER, "empty"), (Game.ER, "cubemap"), (Game.DS1R, "PC_12"), (Game.DS1R, "cubemap"),
                     (Game.DS2, "PC_21"), (Game.DS2, "cubemap"),
                 })
            _group.Add<TpfGameReader>($"{file} of the format tests", game, "a.tpf", $"sb-assets/tpf/{file}.bin", _ => { });

        _group.Add<TpfGameReader>("too short", Game.ER, "a.tpf", _new, d => d[..0xF]);
        _group.Add<TpfGameReader>("too short for its magic", Game.ER, "a.TPF", _new, d => d[..3]);
        _group.Add<TpfGameReader>("another file with another name", Game.ER, "a.bin", _new, d => { d[0] = 0; });
        _group.Add<TpfGameReader>("another name", Game.ER, "a.bin", _new, _ => { });

        Add("another bit than the one for the long header", Game.ER, d => d[0xF] = 2);
        Add("nothing right in the header", d => { d[0xC] = 1; d[0xD] = 0; Put(d, 4, 0); });
        Add("a header with two problems, for the newer games only", d => { d[0xD] = 2; Put(d, 4, 0); });
        Add("more textures than there are", Game.ER, d => Put(d, 8, uint.MaxValue));
        byte[] header = Pack(0, []), first = Pack(0, new Texture("a", 0, 0, Dds(4, 4, 1, new(Letters, "DXT1"), 8)));
        header[8] = header[0xF] = 1;
        Put(first, 0x10, (uint)Get(first, 0x10) + 0x20);
        Put(first, 0x1C, (uint)Get(first, 0x1C) + 0x20);
        header[4] = 1;
        _group.Add<TpfGameReader>("the long header", Game.ER, "a.tpf", _group.File("long.tpf", [.. header, .. new byte[0x20], .. first[0x10..]]), _ => { });
        // The size of the block wraps, so it is the same block again and again
        Add("blocks without an end", Game.ER, d => { Put(d, Entry(d, 3) + 0x10, 1000); Put(d, Entry(d, 3) + 0x18, 0xFFFFFFF8); });
        Add("many blocks", Game.ER, d => Put(d, Entry(d, 2) + 0x10, uint.MaxValue));
    }

    private void Names()
    {
        Add("no names", Game.ER, d => { for (var t = 0; t < 4; t++) Put(d, Entry(d, t) + 0xC, 0x5); });
        Add("a name past the end", Game.ER, d => Put(d, Entry(d, 1) + 0xC, 0x7FFFFFFF));
        Add("a name without an end", Game.ER, d => { Put(d, Entry(d, 1) + 0xC, (uint)d.Length - 2); d.AsSpan(^2).Fill(0x41); });
        foreach (var encoding in new byte[] { 0, 2 }) Add($"encoding {encoding}", Game.ER, d => d[0xE] = encoding);

        // Letters that have their other case far away, are alike in upper case only, or would become ASCII letters. The files are
        // compressed on their own, so nothing else is looked at
        var names = Pack(1, [.. new[] { "Ä", "ä", "ß", "ẞ", "SS", "ς", "Σ", "ı", "I", "i", "ſ", "s", "İ", "µ", "Μ", "ж", "Ж", "𐐨", "𐐀" }.Select(n => new Texture(n, 0, 0, []))]);
        for (var i = 0; i < names[8]; i++) names[0x10 + i * 0x14 + 0xB] = 2;
        _group.Add<TpfGameReader>("letters in two cases", Game.DS1R, "a.tpf", _group.File("names.tpf", names), _ => { });
    }

    private void Files()
    {
        Add("no DDS file", d => d[File(d, 1)] = 0);
        Add("a DDS file without the size of its header", d => Put(d, File(d, 1) + 4, 0));
        Add("a DDS file past the end", d => Put(d, Entry(d, 1), 0x7FFFFFFF));
        Add("DDS files of other sizes", d => { Put(d, Entry(d, 0) + 4, (uint)Get(d, Entry(d, 0) + 4) - 1); Put(d, Entry(d, 1) + 4, 0x7FFFFFFF); });
        Add("one compressed on its own, and one that only looks so", d => { d[Entry(d, 1) + 0xB] = 2; d[File(d, 1)] = 0; d[Entry(d, 2) + 0xB] = 1; d[File(d, 2)] = 0; });
        Add("a PNG, a BMP, a JPG and no known file", Game.DS2, d =>
        {
            foreach (var (t, magic) in new uint[] { 0x474E5089, 0x12344D42, 0xE0FFD8FF, 0x4D42FFFF }.Index()) Put(d, File(d, t), magic);
        });
        Add("a header for DX10 past the end", Game.ER, d => { Put(d, 8, 1); Put(d, Entry(d, 0), (uint)d.Length - 0x90); d.AsSpan(File(d, 1), 0x80).CopyTo(d.AsSpan(^0x90)); });
    }

    private void Kinds()
    {
        foreach (var type in new byte[] { 0, 1, 2, 3, 4 })
            Add($"all of type {type}", type < 3 ? Games : [Game.ER], d => { for (var t = 0; t < 4; t++) d[Entry(d, t) + 9] = type; });
        foreach (var layers in new uint[] { 0, 7, 12 })
            Add($"a cubemap of {layers} images", Game.ER, d => { Put(d, File(d, 1) + 0x70, 0); Put(d, File(d, 1) + 0x8C, layers); });
        Add("a list without images", Game.ER, d => Put(d, File(d, 3) + 0x8C, 0));
        Add("a 3D texture with the newer header", Game.ER, d => Put(d, File(d, 3) + 0x84, 4));
        Add("a cubemap that is a 3D texture too", Game.ER, d => Put(d, File(d, 1) + 0x70, Cube | Volume));
    }

    private void Sizes()
    {
        Add("no width, and no height", d => { Put(d, File(d, 0) + 0x10, 0); Put(d, File(d, 1) + 0xC, 0); });
        foreach (var (width, height) in new[] { (9u, 8u), (uint.MaxValue, uint.MaxValue) })
            Add($"{width} x {height} pixels", d => { Put(d, File(d, 0) + 0x10, width); Put(d, File(d, 0) + 0xC, height); });
        foreach (var mips in new uint[] { 0, 5, uint.MaxValue }) Add($"{mips} mip levels", mips == uint.MaxValue ? Games : [Game.ER], d => Put(d, File(d, 0) + 0x1C, mips));
        Add("a 3D texture whose depth is its largest side", Game.ER, d => { Put(d, File(d, 2) + 0x18, 16); Put(d, File(d, 2) + 0x1C, 5); });
        Add("the largest texture there is", Game.ER, d =>
        {
            foreach (var at in new[] { 0xC, 0x10, 0x18 }) Put(d, File(d, 2) + at, uint.MaxValue);
            Put(d, File(d, 2) + 0x1C, 32);
        });
        Add("rows that are filled up", Game.DS1R, d => { Put(d, File(d, 3) + 0x10, 5); Put(d, File(d, 3) + 0xC, 3); });
    }

    private void Formats()
    {
        Pixels[] pixels =
        [
            new(PlainColours, "", 32, 0xFF, 0xFF00, 0xFF0000), new(Colours, "", 32, 0xFF0000, 0xFF00, 0xFF, 0xFF000000), new(PlainColours, "", 32, 0xFF0000, 0xFF00, 0xFF),
            new(Colours, "", 32, 0x3FF, 0xFFC00, 0x3FF00000, 0xC0000000), new(PlainColours, "", 32, 0xFFFF, 0xFFFF0000), new(PlainColours, "", 32, 0xFFFFFFFF),
            new(PlainColours, "", 16, 0xF800, 0x7E0, 0x1F), new(Colours, "", 16, 0x7C00, 0x3E0, 0x1F, 0x8000), new(PlainColours, "", 16, 0x7C00, 0x3E0, 0x1F), new(PlainColours, "", 24, 0xFF0000, 0xFF00, 0xFF),
            new(Grey, "", 8, 0xFF), new(Grey, "", 16, 0xFFFF), new(Grey | 1, "", 16, 0xFF, 0, 0, 0xFF00), new(Bumps, "", 16, 0xFF, 0xFF00), new(Alpha, "", 8, 0, 0, 0, 0xFF),
            new(0, "DXT1"), new(Letters | PlainColours, "DXT1", 8, 1), new(Letters | Grey, "DXT1", 8, 1), new(Letters | Alpha, "DXT1", 8),
            .. new[] { "DXT1", "DXT2", "DXT3", "DXT5", "ATI1", "BC4S", "ATI2", "BC5U", "BC5S", "RGBG", "GRGB", "$", "n", "o", "p", "r", "s", "t" }.Select(c => new Pixels(Letters, c)),
        ];

        // Each has no pixels, so the report says how many bytes they need. Only 20 of one kind are kept
        foreach (var (i, some) in pixels.Chunk(19).Index())
            Group($"pixels_{i}.tpf", Pack(0, [.. some.Select((p, t) => new Texture($"{t}", 9, 0, Dds(18, 6, 5, p, 0)))]), Games);
        foreach (var formats in Enumerable.Range(1, 100).Chunk(20)) Group($"dxgi_{formats[0]}.tpf", Dxgi(formats), Game.ER, Game.DS1R);

        // The numbers of Dark Souls Remastered, for one file
        foreach (var numbers in Enumerable.Range(0, 42).Chunk(14)) Numbers(numbers);
        foreach (var format in new uint[] { 0, 100 }) Add($"DXGI format {format}", Game.ER, d => Put(d, File(d, 3) + 0x80, format));
        Add("letters that are not known", d => Put(d, File(d, 0) + 0x54, 0x31325458));
        Add("the newer header, which Direct3D 9 does not have", Game.DS2, d => Put(d, File(d, 0) + 0x54, 0x30315844));
        Add("the number of another format", Game.DS1R, d => d[Entry(d, 0) + 8] = 5);
        Add("24-bit colour that is not", Game.DS1R, d => { d[Entry(d, 3) + 8] = 0; d[Entry(d, 2) + 8] = 7; Put(d, File(d, 2) + 0x50, PlainColours); });
    }

    /// <summary>A pack with so many problems that the reports are only compared by their hash.</summary>
    private void Group(string name, byte[] pack, params Game[] games)
    {
        var file = _group.File(name, pack);
        foreach (var game in games) _group.Fuzz<TpfGameReader>(game, "a.tpf", file, 4);
    }

    /// <summary>
    /// A DDS file with each of these DXGI formats. They lie over each other, because their headers are mostly empty: at this distance
    /// no two numbers that are read are at the same place.
    /// </summary>
    private static byte[] Dxgi(int[] formats)
    {
        const int apart = 0x58, length = 0x94;
        var data = Pack(0, [.. formats.Select(_ => new Texture("", 5, 0, []))]);
        var files = new byte[apart * (formats.Length - 1) + length];
        Put(data, 4, (uint)files.Length);
        foreach (var (i, format) in formats.Index())
        {
            Put(data, 0x10 + i * 0x14, (uint)(data.Length + i * apart));
            Put(data, 0x14 + i * 0x14, length);
            foreach (var (at, value) in Dds(18, 6, 5, new(Letters, "DX10"), 0, (uint)format).Index())
                if (value != 0) files[i * apart + at] = value;
        }
        return [.. data, .. files];
    }

    /// <summary>One DDS file with each of these format numbers.</summary>
    private void Numbers(int[] numbers)
    {
        var data = Pack(0, [.. numbers.Select(n => new Texture("", (byte)n, 0, []))]);
        var file = Dds(8, 8, 1, new(Letters, "DXT1"), 0);
        for (var i = 0; i < numbers.Length; i++)
        {
            Put(data, 0x10 + i * 0x14, (uint)data.Length);
            Put(data, 0x14 + i * 0x14, 0x7FFF);
        }
        Group($"numbers_{numbers[0]}.tpf", [.. data, .. file, .. new byte[0x20]], Game.DS1R);
    }
}
