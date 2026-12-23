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

        fixtures.Json("text.json", new
        {
            AsciiDecode = Encoding.ASCII.GetString([0x41, 0x80, 0xFF]),
            AsciiEncodeSurrogatePair = Encoding.ASCII.GetBytes("a😀é").Select(b => (int)b).ToArray(),
            ShiftJisEncodeSurrogatePair = sjis.GetBytes("a😀é").Select(b => (int)b).ToArray(),
            Utf16OddLength = Encoding.Unicode.GetString([0x41, 0, 0x42]),
            Utf16LoneSurrogate = Encoding.Unicode.GetString([0x00, 0xD8, 0x41, 0])
        });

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

    private static void Append(BinaryWriter writer, string text)
    {
        writer.Write((byte)text.Length);
        foreach (var c in text)
            writer.Write((ushort)c);
    }
}
