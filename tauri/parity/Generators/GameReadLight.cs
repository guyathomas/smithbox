using System.Buffers.Binary;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: the lights of maps, their atlases and probes.</summary>
public sealed class GameReadLight : IFixtureGenerator
{
    private const int Header = 0x3C, Names = 8;

    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "light");
        Lights(group);
        Atlases(group);
        Probes(group);
        group.Save();
    }

    private static void Lights(GameReadFixtures group)
    {
        var files = new[] { 0x88, 0xC0, 0xC8, 0xD8, 0xE8, 0xF0 }.ToDictionary(size => size, size => group.File($"{size:X}.btl", Btl(size)));
        string Of(Game game, uint version) => files[game is Game.DS2S or Game.DS2 ? 0xC0
            : version < 1 ? 0x88 : version < 8 || game == Game.DS3 ? 0xC8 : version < 0xD ? 0xD8 : version == 0xF ? 0xF0 : 0xE8];
        void Add(string name, Game game, string file, Action<byte[]> edit) => group.Add<LightGameReader>(name, game, "m10_00_00_00.btl", file, edit);
        void Version(Game game, uint kind, uint version) =>
            Add($"version {kind}.{version}", game, Of(game, kind == 2 ? version : 0), d => { Put(d, 0, kind); Put(d, 4, version); });

        // The sizes of a light by version, and the newest version each game knows
        foreach (var version in new uint[] { 0, 1, 7, 8, 0xC, 0xD, 0xE, 0xF, 0x10, 18, 19 }) Version(Game.ER, 2, version);
        foreach (var (game, newest) in new[] { (Game.NR, 19u), (Game.AC6, 18u), (Game.SDT, 16u), (Game.DS3, 6u), (Game.DS2S, 2u), (Game.DS2, 2u) })
        {
            Version(game, 2, newest);
            Version(game, 2, newest + 1);
            if (game is Game.NR or Game.DS2S) Version(game, 3, 0);
        }
        Version(Game.DS3, 2, 0);
        Version(Game.DS3, 2, 0xF);
        Version(Game.ER, 0, 9);
        Version(Game.DS2S, 1, 2);
        Version(Game.DS2S, 1, 1);
        Version(Game.DS2S, 0, 9);
        Add("lights of another size", Game.ER, files[0xC8], d => { Put(d, 4, 16); Put(d, 8, 2); });
        Add("names whose end is not at a whole character", Game.ER, files[0xC8], d =>
        {
            new byte[] { 1, 0, 0, 1 }.CopyTo(d, d.Length - 4);
            Offset(d, Header + Names + 0x10, d.Length - 4 - Header, true);
            d[Header + Names + 0xC8 + 0xA8] = 1;
            Offset(d, Header + Names + 0xC8 + 0xB0, d.Length - 4 - Header, true);
        });

        foreach (var game in new[] { Game.ER, Game.DS3, Game.DS2S })
        {
            var (wide, file) = (game != Game.DS2S, Of(game, 6));
            var size = wide ? 0xC8 : 0xC0;
            int At(int light, int field) => Header + Names + light * size + field;

            Add("a file marked as loaded", game, file, d => d[0x18] = 1);
            Add("more lights than the file has", game, file, d => Put(d, 8, uint.MaxValue));
            Add("types without a light", game, file, d => { Put(d, At(0, wide ? 0x18 : 0x14), 2); Put(d, At(1, wide ? 0x18 : 0x14), 3); });
            Add("names outside", game, file, d =>
            {
                Offset(d, At(0, 0x10), d.Length, wide);
                if (!wide) return;
                Offset(d, At(1, 0x10), long.MaxValue, wide);
                Offset(d, At(2, 0x10), -8, wide);
            });
            Add("textures", game, file, d =>
            {
                // Set to project one: a spot light without a name, a point light without one, and a name outside
                for (var i = 0; i < 3; i++) d[At(i, 0xA8)] = 1;
                Put(d, At(1, 0x18), 0);
                if (wide) Offset(d, At(2, 0xB0), -1, true);
            });
        }

        group.Add<LightGameReader>("a file of 59 bytes", Game.ER, "a.btl", files[0xE8], d => d[..0x3B]);
        group.Add<LightGameReader>("a game whose light files are not known", Game.DS1R, "a.btl", files[0xE8], d => d[..0x3B]);
        group.Add<LightGameReader>("another name", Game.ER, "a.btl.bak", files[0xE8]);

        foreach (var (game, version) in new[] { (Game.ER, 0u), (Game.ER, 6u), (Game.NR, 0xFu), (Game.AC6, 0x10u), (Game.SDT, 0xCu), (Game.DS3, 6u), (Game.DS2S, 2u), (Game.DS2, 2u) })
            group.Fuzz<LightGameReader>(game, "a.btl", Of(game, version), 30);
        group.Fuzz<LightGameReader>(Game.ER, "a.btl", "sb-assets/btl/16_E8.bin", 30);
        group.Fuzz<LightGameReader>(Game.DS3, "a.btl", "sb-assets/btl/6_C8.bin", 30);
        group.Fuzz<LightGameReader>(Game.DS2, "a.btl", "sb-assets/btl/2_C0.bin", 30);
    }

    private static void Atlases(GameReadFixtures group)
    {
        foreach (var game in new[] { Game.DS3, Game.DS2S, Game.DS2 })
        {
            var wide = game == Game.DS3;
            var file = $"sb-assets/btab/{(wide ? "le64" : "le32")}.bin";
            void Add(string name, Action<byte[]> edit) => group.Add<LightGameReader>(name, game, "m10.btab", file, edit);

            Add("a whole atlas", _ => { });
            if (game != Game.DS2)
            {
                Add("version 1.1", d => Put(d, 4, 1));
                Add("more entries than the file has", d => Put(d, 8, 1000));
                Add("entries of another size", d => Put(d, 0x14, 0x24));
                Add("names outside", d =>
                {
                    var (start, size) = (Header + BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(0xC)), wide ? 0x28 : 0x1C);
                    Offset(d, start, d.Length, wide);
                    Offset(d, start + size + (wide ? 8 : 4), -1, wide);
                });
            }
            group.Fuzz<LightGameReader>(game, "m10.btab", file, 30);
        }

        // These games have no atlases and probes, so nothing but the length is looked at
        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6, Game.SDT })
            group.Add<LightGameReader>("an atlas in a game without", game, "m10.btab", "sb-assets/btab/le64.bin", d => Put(d, 0, 9));
        group.Add<LightGameReader>("a short atlas in a game without", Game.ER, "m10.BTAB", "sb-assets/btab/le64.bin", d => d[..0x3B]);
        group.Add<LightGameReader>("probes in a game without", Game.ER, "m10.btpb", "sb-mapfiles/btpb/DarkSouls3.bin", d => Put(d, 0, 9));
    }

    private static void Probes(GameReadFixtures group)
    {
        foreach (var (game, name, size) in new[]
        {
            (Game.DS3, "DarkSouls3", 0x98), (Game.DS3, "Bloodborne", 0x48), (Game.DS2S, "DarkSouls2LE", 0x40), (Game.DS2, "DarkSouls2LE", 0x40),
        })
        {
            var (wide, file) = (game == Game.DS3, $"sb-mapfiles/btpb/{name}.bin");
            void Add(string what, Action<byte[]> edit) => group.Add<LightGameReader>(what, game, "m10.btpb", file, edit);

            Add("whole probes", _ => { });
            if (game != Game.DS2)
            {
                Add("version 1.1", d => { Put(d, 0, 1); Put(d, 4, 1); });
                Add("groups and probes outside", d =>
                {
                    var start = Header + BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(0xC));
                    for (var i = 0; i < 2; i++)
                    {
                        // Only the name of a group of kind 1 is read
                        Put(d, start + i * size + (wide ? 8 : 4), (uint)i);
                        Offset(d, start + i * size, d.Length, wide);
                        Put(d, start + i * size + (wide ? 0xC : 8), i == 0 ? int.MaxValue : 1u);
                        if (i == 1) Offset(d, start + i * size + (wide ? 0x40 : 0x3C), -1, wide);
                    }
                });
            }
            if (name != "Bloodborne" && game != Game.DS2)
            {
                Add("probes of another size", d => Put(d, 0x18, 0x20));
                Add("groups of another size", d => Put(d, 0x14, 0x20));
                Add("more groups than the file has", d => Put(d, 8, 1000));
            }
            group.Fuzz<LightGameReader>(game, "m10.btpb", file, 30);
        }
    }

    /// <summary>Three spot lights that share a name, with offsets that fit in 4 bytes and 8.</summary>
    private static byte[] Btl(int size)
    {
        var data = new byte[Header + Names + 3 * size];
        Put(data, 0, 2);
        Put(data, 4, size switch { 0x88 => 0, 0xC0 => 2, 0xC8 => 6, 0xD8 => 0xC, 0xF0 => 0xF, _ => 0x10u });
        Put(data, 8, 3);
        Put(data, 0xC, Names);
        Put(data, 0x14, (uint)size);
        "a\0"u8.CopyTo(data.AsSpan(Header + 2));
        for (var i = 0; i < 3; i++)
        {
            Put(data, Header + Names + i * size + 0x10, 2);
            Put(data, Header + Names + i * size + (size == 0xC0 ? 0x14 : 0x18), 1);
        }
        return data;
    }

    private static void Offset(byte[] data, int at, long value, bool wide)
    {
        if (wide) BinaryPrimitives.WriteInt64LittleEndian(data.AsSpan(at), value);
        else Put(data, at, (uint)value);
    }

    private static void Put(byte[] data, int at, uint value) => BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(at), value);
}
