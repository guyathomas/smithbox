using System.Text;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>Text encodings and the reader and writer behaviour every format relies on.</summary>
public sealed class IoFixtures : IFixtureGenerator
{
    public string Crate => "sb-io";

    public void Generate(Fixtures fixtures)
    {
        // Every one- and two-byte Shift JIS sequence as .NET decodes it, and every BMP character as .NET encodes it
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        var sjis = Encoding.GetEncoding("shift-jis");

        var decoded = new MemoryStream();
        var writer = new BinaryWriter(decoded, Encoding.Unicode);
        for (int i = 0; i < 0x100; i++)
            Append(writer, sjis.GetString([(byte)i]));
        for (int i = 0x8000; i < 0x10000; i++)
            Append(writer, sjis.GetString([(byte)(i >> 8), (byte)i]));
        fixtures.Bytes("shift_jis_decode.bin", decoded.ToArray());

        var encoded = new MemoryStream();
        for (int c = 0; c < 0x10000; c++)
        {
            var bytes = sjis.GetBytes([(char)c]);
            encoded.WriteByte((byte)bytes.Length);
            encoded.WriteByte(bytes[0]);
            encoded.WriteByte(bytes.Length > 1 ? bytes[1] : (byte)0);
        }
        fixtures.Bytes("shift_jis_encode.bin", encoded.ToArray());

        // The table the Rust encoder and decoder use (src/shift_jis.bin): layout in encoding.rs
        var table = new MemoryStream();
        var entries = new BinaryWriter(table);
        for (int i = 0; i < 0x100; i++)
            entries.Write((ushort)sjis.GetString([(byte)i])[0]);
        for (int i = 0x8000; i < 0x10000; i++)
            entries.Write((ushort)sjis.GetString([(byte)(i >> 8), (byte)i])[0]);
        for (int c = 0; c < 0x10000; c++)
        {
            var bytes = sjis.GetBytes([(char)c]);
            entries.Write((ushort)(bytes.Length > 1 ? bytes[0] << 8 | bytes[1] : bytes[0]));
        }
        fixtures.Bytes("../../src/shift_jis.bin", table.ToArray());

        // Every character ToLowerInvariant changes, with its lowercase (src/lowercase.bin)
        var lowercase = new MemoryStream();
        var pairs = new BinaryWriter(lowercase);
        foreach (var rune in Enumerable.Range(0, 0x110000).Where(Rune.IsValid).Select(c => new Rune(c)))
        {
            var lowered = rune.ToString().ToLowerInvariant().EnumerateRunes().Single();
            if (lowered != rune)
            {
                pairs.Write(rune.Value);
                pairs.Write(lowered.Value);
            }
        }
        fixtures.Bytes("../../src/lowercase.bin", lowercase.ToArray());

        fixtures.Json("text.json", new
        {
            AsciiDecode = Encoding.ASCII.GetString([0x41, 0x80, 0xFF]),
            AsciiEncodeSurrogatePair = Encoding.ASCII.GetBytes("a😀é").Select(b => (int)b).ToArray(),
            ShiftJisEncodeSurrogatePair = sjis.GetBytes("a😀é").Select(b => (int)b).ToArray(),
            Utf16OddLength = Encoding.Unicode.GetString([0x41, 0, 0x42]),
            Utf16LoneSurrogate = Encoding.Unicode.GetString([0x00, 0xD8, 0x41, 0])
        });

        EdgeCases(fixtures);

        foreach (var bigEndian in new[] { false, true })
        {
            var bw = new BinaryWriterEx(bigEndian);
            bw.WriteByte(0xAB);
            bw.Pad(4);
            bw.ReserveInt32("a");
            bw.VarintLong = true;
            bw.ReserveVarint("v");
            bw.VarintLong = false;
            bw.WriteVarint(-2);
            bw.WriteInt16(-300);
            bw.WriteUInt16(60000);
            bw.WriteSingle(1.5f);
            bw.WriteDouble(-2.25);
            bw.WriteInt64(long.MinValue + 5);
            bw.WriteFixStr("テスト", 9, 0x11);
            bw.WriteFixStr("テスト", 5);
            bw.WriteFixStrW("abc", 12, 0x22);
            bw.WriteFixStrW("abcdef", 6);
            bw.WriteShiftJIS("地図", true);
            bw.WriteUTF16("地図", true);
            bw.WriteMapIDBytes([0, 40, 52, 61]);
            bw.FillInt32("a", 0x01020304);
            bw.VarintLong = true;
            bw.FillVarint("v", 0x0102030405060708);
            bw.PadRelative(3, 16);
            fixtures.Bytes(bigEndian ? "writer_be.bin" : "writer_le.bin", bw.FinishBytes());
        }
    }

    /// <summary>Reader and writer cases that are easy to get wrong: odd fields, padding and gaps past the end.</summary>
    private static void EdgeCases(Fixtures fixtures)
    {
        byte[] field = [0x61, 0, 0x62, 0, 0x63, 0x30, 0, 0, 0x64, 0];
        var fixStrW = new List<object>();
        for (int start = 0; start < field.Length; start++)
        {
            for (int size = 0; size <= field.Length - start; size++)
            {
                foreach (var bigEndian in new[] { false, true })
                {
                    var br = new BinaryReaderEx(bigEndian, field) { Position = start };
                    fixStrW.Add(new { start, size, bigEndian, text = br.ReadFixStrW(size), end = br.Position });
                }
            }
        }

        var pads = new List<object>();
        foreach (var position in new long[] { 0, 1, 15, 16, 17 })
        {
            foreach (var start in new long[] { 0, 3, 20 })
            {
                foreach (var align in new[] { 1, 4, 16, -4 })
                {
                    var br = new BinaryReaderEx(false, field) { Position = position };
                    br.PadRelative(start, align);
                    pads.Add(new { position, start, align, end = br.Position });
                }
            }
        }

        var gaps = new Dictionary<string, int[]>();
        void Gap(string name, Action<BinaryWriterEx> write)
        {
            var bw = new BinaryWriterEx(false);
            bw.WriteByte(1);
            bw.Position = 8;
            write(bw);
            gaps[name] = bw.FinishBytes().Select(b => (int)b).ToArray();
        }

        Gap("nothing", _ => { });
        Gap("byte", bw => bw.WriteByte(2));
        Gap("bytes", bw => bw.WriteBytes(Array.Empty<byte>()));
        Gap("sbytes", bw => bw.WriteSBytes(Array.Empty<sbyte>()));
        Gap("ascii", bw => bw.WriteASCII(""));
        Gap("shiftJis", bw => bw.WriteShiftJIS(""));
        Gap("utf16", bw => bw.WriteUTF16(""));
        Gap("fixStr", bw => bw.WriteFixStr("", 0));
        Gap("pattern", bw => bw.WritePattern(0, 0));
        Gap("mapId", bw => bw.WriteMapIDBytes([]));

        var nan = new BinaryWriterEx(false);
        nan.WriteSingle(float.NaN);
        var asserted = new BinaryReaderEx(false, nan.FinishBytes()).AssertSingle(float.NaN);

        fixtures.Json("edge_cases.json", new
        {
            field = field.Select(b => (int)b).ToArray(),
            fixStrW,
            pads,
            gaps,
            nanAssertPasses = float.IsNaN(asserted),
            emptySBytesPastTheEnd = new BinaryReaderEx(false, field).GetSBytes(100, 0).Length
        });
    }

    private static void Append(BinaryWriter writer, string text)
    {
        writer.Write((byte)text.Length);
        foreach (var c in text)
            writer.Write((ushort)c);
    }
}
