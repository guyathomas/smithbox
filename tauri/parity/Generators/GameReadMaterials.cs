using System.Buffers.Binary;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check of material definitions (MTD) and material binder files (MATBIN).</summary>
public sealed class GameReadMaterials : IFixtureGenerator
{
    private const string Mtd = "sb-assets/mtd/full.bin", Matbin = "sb-assets/matbin/full.bin";

    public string Crate => "sb-gameread";

    private GameReadFixtures _group;

    public void Generate(Fixtures fixtures)
    {
        _group = new GameReadFixtures(fixtures, "materials");
        Definitions();
        Binders();

        foreach (var game in new[] { Game.DS3, Game.DS1R, Game.SDT, Game.DS2 }) _group.Fuzz<MtdGameReader>(game, "a.mtd", Mtd, 50);
        _group.Fuzz<MtdGameReader>(Game.DS2S, "a.mtd", "sb-assets/mtd/default.bin", 50);
        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6 }) _group.Fuzz<MatbinGameReader>(game, "a.matbin", Matbin, 50);
        _group.Fuzz<MatbinGameReader>(Game.ER, "a.matbin", "sb-assets/matbin/empty.bin", 50);
        _group.Save();
    }

    #region MTD

    /// <summary>Writes a definition part by part, right or wrong.</summary>
    private sealed class Definition
    {
        private readonly List<byte> _data = [];

        public byte[] Data => [.. _data];

        public Definition Number(uint value)
        {
            while (_data.Count % 4 != 0) _data.Add(0);
            _data.AddRange(BitConverter.GetBytes(value));
            return this;
        }

        public Definition Marker() { _data.Add(0xA3); return this; }

        public Definition Text(string text)
        {
            Number((uint)text.Length);
            _data.AddRange(Encoding.Latin1.GetBytes(text));
            return Marker();
        }

        public Definition Chunk(uint id, uint values, uint order = 0) => Number(order).Number(0).Number(id).Number(values).Marker();

        public Definition Start(string shader, uint sets = 1)
        {
            Chunk(0, 3).Chunk(1, 2).Text("MTD ").Number(1000).Marker().Chunk(2, 4).Text(shader).Text("").Number(sets);
            return this;
        }

        public Definition Params(uint count) => Chunk(3, 4).Number(0).Marker().Number(count);

        public Definition Textures(uint count) => Marker().Number(count);

        public Definition End() => Marker().Number(0);

        public Definition Param(string name, string type, uint kind, params uint[] values) => Param(name, type, 1).Value(kind, values).End();

        public Definition Param(string name, string type, uint lists) => Chunk(4, 4).Text(name).Text(type).Number(lists);

        public Definition Value(uint kind, params uint[] values)
        {
            Chunk(0x1000 + kind, 1).Number((uint)values.Length);
            foreach (var value in values)
                if (kind == 0) _data.Add((byte)value); else Number(value);
            return this;
        }

        public Definition Texture(string name) => Chunk(0x2000, 3).Text(name).Number(1).Marker().Number(0);

        /// <summary>One with a fourth value, as Sekiro has them.</summary>
        public Definition Texture(string name, string path) => Chunk(0x2000, 4).Text(name).Number(1).Marker().Number(0).Marker().Text(path).Number(2).Number(3).Number(4);
    }

    /// <summary>As a change to how most of them start, which takes the least room.</summary>
    private void Add(string name, Game game, Definition definition) => _group.Add<MtdGameReader>(name, game, "a.mtd", "sb-gameread/materials/start.mtd", _ => definition.Data);

    private void Definitions()
    {
        _group.File("nothing.mtd", []);
        foreach (var (game, file) in new[] { (Game.DS3, "full"), (Game.DS3, "empty"), (Game.DS3, "default"), (Game.DS3, "type_case"), (Game.ER, "empty") })
            _group.Add<MtdGameReader>($"{file} of the format tests", game, "a.mtd", $"sb-assets/mtd/{file}.bin", _ => { });
        _group.Add<MtdGameReader>("another name", Game.DS3, "a.bin", Mtd, _ => { });
        _group.Add<MtdGameReader>("another file", Game.DS3, "a.bin", Mtd, d => { d[0x2C] = 0; });
        _group.Add<MtdGameReader>("another file with a name for it", Game.DS3, "a.MTD", Mtd, d => { d[0x2C] = 0; });
        _group.Add<MtdGameReader>("another name, and not 0 at the start", Game.DS3, "a.bin", Mtd, d => { d[0] = 2; });
        _group.Add<MtdGameReader>("nothing", Game.DS3, "a.mtd", "sb-gameread/materials/nothing.mtd", _ => { });
        foreach (var length in new[] { 1, 0x10, 0x31, 0x47F })
            _group.Add<MtdGameReader>($"0x{length:X} bytes of it", Game.DS3, "a.mtd", Mtd, d => d[..length]);
        _group.Add<MtdGameReader>("a file of the consoles", Game.DS1R, "a.mtd", Mtd, d => { d[0] = 1; });

        Definition New() => new();
        const string shader = @"N:\a\b.spx";
        _group.File("start.mtd", New().Start(shader).Data);
        // As the games have it, in every type
        var good = New().Start(shader).Params(12);
        foreach (var (i, type) in new[] { "bool", "int", "float" }.Index())
            for (var n = 1; n < 5; n++) good.Param($"{type}{n}", n == 1 ? type : $"{type}{n}", (uint)i, [.. Enumerable.Range(1, n).Select(v => (uint)v)]);
        good.Textures(1).Texture("g_Diffuse").End();
        _group.Add<MtdGameReader>("without a problem", Game.DS3, "a.mtd", _group.File("every_type.mtd", good.Data), _ => { });

        foreach (var path in new[] { "", @"N:\a\", "a/.spx", "a", "a/b" }) Add($"the shader \"{path}\"", Game.DS3, New().Start(path, 0));
        Add("two lists", Game.DS3, New().Start(shader, 2).Params(1).Param("a", "int", 1, 1).Textures(0).End().Params(1).Param("a", "int", 1, 1).Textures(1).Texture("").End());
        Add("a texture with a path and numbers, and one without a name", Game.SDT, New().Start(shader).Params(0).Textures(2).Texture("a", "b").Texture("").End());
        Add("a parameter three times", Game.DS3, New().Start(shader).Params(4).Param("ä", "int", 1, 1).Param("ä", "int", 1, 1).Param("Ä", "int", 1, 1).Param("ä", "int", 1, 1).Textures(0).End());
        Add("parameters without names", Game.DS3, New().Start(shader).Params(2).Param("", "Int", 1, 1).Param("", "int5\u00FF", 1, 1).Textures(0).End());
        Add("a parameter without a value", Game.DS3, New().Start(shader).Params(2).Param("a", "int", 0).End().Param("b", "none", 0).End().Textures(0).End());
        Add("two values, the second wrong", Game.DS3, New().Start(shader).Params(1).Param("a", "int", 2).Value(1, 5).Value(2, 1, 2).End().Textures(0).End());
        for (var kind = 0u; kind < 3; kind++)
            Add($"values of kind {kind}", Game.DS3, New().Start(shader).Params(3).Param("a", "bool2", kind, 1, 0).Param("b", "int2", kind, 1, 0).Param("c", "float2", kind, 1, 0).Textures(0).End());
        Add("too few and too many values", Game.DS3, New().Start(shader).Params(4).Param("a", "float3", 2, 1, 2).Param("b", "int", 1, 1, 2).Param("c", "bool4", 0, 1, 1, 1).Param("d", "int", 1).Textures(0).End());

        uint[] modes = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 32, 36, uint.MaxValue];
        var blend = New().Start(shader, (uint)modes.Length + 1).Params(1).Param("g_BlendMode", "int2", 1, 99, 0).Textures(0).End();
        foreach (var mode in modes) blend.Params(1).Param("g_BlendMode", "int", 1, mode).Textures(0).End();
        var blends = _group.File("blend_modes.mtd", blend.Data);
        foreach (var game in new[] { Game.DS3, Game.DS1R, Game.DS2 }) _group.Add<MtdGameReader>("every blend mode", game, "a.mtd", blends, _ => { });

        // Another part than the one that belongs there
        Add("no part for the shader", Game.DS3, New().Chunk(0, 3).Chunk(1, 2).Text("MTD ").Number(1000).Marker().Chunk(3, 4));
        Add("another part than a texture", Game.DS3, New().Start(shader).Params(0).Textures(1).Param("a", "int", 1, 1));
        Add("a part in the byte order of consoles", Game.DS3, New().Start(shader).Chunk(3, 4, 0xFFFFFFFF));
        Add("too many parameters", Game.DS3, New().Start(shader).Params(uint.MaxValue).Param("a", "int", 1, 1).Textures(0).End());
    }

    #endregion

    #region MATBIN

    private void Binders()
    {
        void Add(string name, Action<byte[]> edit, Game game = Game.ER) => _group.Add<MatbinGameReader>(name, game, "a.matbin", Matbin, edit);
        static long Get(byte[] d, int at) => BinaryPrimitives.ReadInt64LittleEndian(d.AsSpan(at));
        static void Put(byte[] d, int at, long value) => BinaryPrimitives.WriteInt64LittleEndian(d.AsSpan(at), value);
        static void Text(byte[] d, int at, string text) => Encoding.Unicode.GetBytes(text + "\0").CopyTo(d, Get(d, at));
        static int Param(int param, int field) => 0x38 + param * 0x28 + field;
        static int Sampler(byte[] d, int sampler, int field) => 0x38 + d[0x1C] * 0x28 + sampler * 0x30 + field;

        Add("without a problem", _ => { });
        _group.Add<MatbinGameReader>("nothing in it", Game.ER, "a.matbin", "sb-assets/matbin/empty.bin", _ => { });
        foreach (var length in new[] { 0x37, 0x38 }) _group.Add<MatbinGameReader>($"0x{length:X} bytes of it", Game.ER, "a.matbin", Matbin, d => d[..length]);
        _group.Add<MatbinGameReader>("nothing", Game.ER, "a.matbin", Matbin, _ => []);
        _group.Add<MatbinGameReader>("another file", Game.ER, "a.bin", Matbin, d => { d[0] = 0; });
        _group.Add<MatbinGameReader>("another file with a name for it", Game.ER, "a.MATBIN", Matbin, d => { d[0] = 0; });
        foreach (var version in new byte[] { 0, 1, 3 }) Add($"version {version}", d => d[4] = version, Game.NR);

        foreach (var (parameters, textures) in new[] { (uint.MaxValue, uint.MaxValue), (0u, 1000u), (10u, 1u) })
            Add($"{parameters} parameters and {textures} textures", d => Put(d, 0x1C, parameters | (long)textures << 32));

        foreach (var path in new[] { "", @"a\.b", "a/", "a./b", ".b.spx" }) Add($"the shader \"{path}\"", d => Text(d, 8, path));
        // Just before the end of the tables, at the end of the file, and nowhere
        foreach (var offset in new[] { 0, 832, -1 })
            Add(offset == 0 ? "names and values in the tables" : $"names and values at {offset}", d =>
            {
                var place = offset == 0 ? Sampler(d, d[0x20], -1) : offset;
                foreach (var at in new[] { 8, Param(4, 8), Param(5, 0), Param(5, 8), Sampler(d, 0, 8), Sampler(d, 1, 0), Sampler(d, 1, 8) }) Put(d, at, place);
            });
        Add("the path of a texture without an end", d => { d[^2] = 1; Put(d, Sampler(d, 1, 8), d.Length - 2); });
        // Each just fits, or not, as many bytes as the type needs before the end
        foreach (var missing in new[] { 0, 1 })
            foreach (var first in new[] { 0, 4 })
                Add($"values of types from {first}, with {missing} bytes missing", d =>
                {
                    for (var i = 0; i < 9; i++)
                    {
                        d[Param(i, 0x14)] = (byte)(first + i);
                        Put(d, Param(i, 8), d.Length + missing - new[] { 1, 2, 3, 4, 4, 8, 12, 16, 4, 8, 12, 16, 20 }[first + i]);
                    }
                });
        Add("unknown types, and one that is only too large in 32 bits", d => (d[Param(0, 0x14)], d[Param(1, 0x14)], d[Param(2, 0x15)]) = (13, 0xFF, 1));
    }

    #endregion
}
