using System.Buffers.Binary;
using System.Globalization;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: the wrapper of compressed files, and how numbers are written in messages.</summary>
public sealed class GameReadBasics : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "dcx");
        Dcx(group);
        group.Save();

        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        fixtures.Json("numbers.json", Numbers().Select(v => new object[]
        {
            BitConverter.SingleToUInt32Bits(v),
            new[] { $"{v}", $"{v:0}", $"{v:0.##}", $"{v:0.###}", $"{v:0.####}", $"{v / 3.0:0}", $"{v / 3.0:0.##}", $"{v / 3.0:0.###}" },
        }));
    }

    private static void Dcx(GameReadFixtures group)
    {
        const string files = "sb-containers/dcx";
        void Add(string name, Game game, string path, Action<byte[]> edit = null) =>
            group.Add<DcxGameReader>(name, game, "m10_00_00_00.msb.dcx", $"{files}/{path}", edit ?? (_ => { }));

        string[] types = ["DCX_DFLT_10000_24_9", "DCX_DFLT_11000_44_9", "DCX_EDGE", "DCX_ZSTD"];
        foreach (var game in new[] { Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3, Game.DS1R, Game.DS2S, Game.DS2 })
        {
            foreach (var type in types) Add($"{type} as C# writes it", game, $"{type}_text_1000.dcx");

            // Oodle's compressors, each at the highest level a game takes and one above
            foreach (var (variant, method) in new[] { "KRAK", "MRMD", "SLKE", "LEVI" }.Index())
                foreach (var level in new[] { 8, 9, 10 })
                    Add($"{method} at level {level}", game, "DCX_DFLT_11000_44_9_text_1000.dcx", d =>
                    {
                        System.Text.Encoding.ASCII.GetBytes(method).CopyTo(d, 0x28);
                        (d[0x30], d[0x31]) = ((byte)level, (byte)variant);
                    });
        }

        const string plain = "DCX_DFLT_11000_44_9_text_1000.dcx";
        void Be(byte[] d, int at, uint value) => BinaryPrimitives.WriteUInt32BigEndian(d.AsSpan(at), value);
        group.Add<DcxGameReader>("shorter than its headers", Game.ER, "a.dcx", $"{files}/{plain}", d => d[..0x4B]);
        group.Add<DcxGameReader>("no compressed file", Game.ER, "a.dcx", $"{files}/{plain}", d => { d[0] = 0; });
        Add("a newer version", Game.ER, plain, d => Be(d, 4, 0x12000));
        Add("no size block", Game.ER, plain, d => d[0x18] = 0);
        Add("no method block", Game.ER, plain, d => d[0x24] = 0);
        Add("an unknown method", Game.ER, plain, d => { d[0x28] = 0x90; d[0x31] = 7; });
        Add("KRAK with the number of another", Game.ER, plain, d => { "KRAK"u8.CopyTo(d.AsSpan(0x28)); d[0x31] = 1; });
        Add("level 0", Game.ER, plain, d => d[0x30] = 0);
        Add("a method block past the end", Game.ER, plain, d => Be(d, 0x2C, 0xFFFFFFFF));
        Add("sizes that do not add up", Game.ER, plain, d => Be(d, 0x14, 0));
        Add("more data than there is", Game.ER, plain, d => Be(d, 0x20, 0x7FFFFFFF));
        Add("a small method block", Game.ER, plain, d => Be(d, 0x2C, 1));

        foreach (var type in types) group.Fuzz<DcxGameReader>(Game.ER, "a.dcx", $"{files}/{type}_text_1000.dcx", 400);
        group.Fuzz<DcxGameReader>(Game.DS3, "a.dcx", $"{files}/{plain}", 400);
    }

    private static IEnumerable<float> Numbers()
    {
        foreach (var value in new[]
        {
            0f, 1f, 0.1f, 0.5f, 1.5f, 2.5f, 0.0005f, 0.00049f, 0.0015f, 0.999f, 0.9995f, 0.99999f, 9.9999f, 99.9996f, 1e-4f, 1e-5f, 1.5e-5f, 12345.678f, 1234567f,
            9999999f, 10000000f, 12345678f, 123456790f, 1234567900f, 1e9f, 1e10f, 3.4e38f, 1e-45f, 0.0123456789f, 16777216f, 0.05f, 0.005f, 0.45f, float.PositiveInfinity,
        })
        {
            yield return value;
            yield return -value;
        }
        yield return float.NaN;

        var random = new Random(17);
        for (var i = 0; i < 400; i++) yield return (float)((random.NextDouble() - 0.5) * Math.Pow(10, random.Next(-7, 12)));
        for (var i = 0; i < 100; i++) yield return random.Next(-100000, 100000) / 1000f;
        for (var i = 0; i < 100; i++) yield return BitConverter.UInt32BitsToSingle((uint)random.NextInt64(uint.MaxValue));
    }
}
