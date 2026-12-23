using System.Buffers.Binary;
using System.Text;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>
/// Textures of the Xbox 360, PS5 and Switch 2, and ASTC blocks. Only hashes of the results are kept: the test makes the
/// same data from the same numbers.
/// </summary>
public sealed class ConsoleTextureFixtures : IFixtureGenerator
{
    public string Crate => "sb-assets";

    public void Generate(Fixtures fixtures)
    {
        fixtures.Bytes("console_textures/headerize.txt", Encoding.ASCII.GetBytes(string.Join('\n', Headerize())));
        fixtures.Bytes("console_textures/astc.txt", Encoding.ASCII.GetBytes(string.Join('\n', Astc())));
    }

    /// <summary>SplitMix64.</summary>
    private sealed class Noise(ulong seed)
    {
        private ulong _state = seed;

        public ulong Next()
        {
            ulong z = _state += 0x9E3779B97F4A7C15;
            z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
            z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
            return z ^ (z >> 31);
        }

        public byte[] Bytes(int length)
        {
            var bytes = new byte[(length + 7) / 8 * 8];
            for (int i = 0; i < length; i += 8)
                BinaryPrimitives.WriteUInt64LittleEndian(bytes.AsSpan(i), Next());
            return bytes[..length];
        }
    }

    /// <summary>FNV-1a.</summary>
    private static string Hash(byte[] data) =>
        data.Aggregate(0xCBF29CE484222325, (hash, b) => (hash ^ b) * 0x100000001B3).ToString("x16");

    private static List<string> Headerize()
    {
        var random = new Random(360);
        var data = new Noise(1).Bytes(0x40000);
        var cases = new List<string>();

        void Case(TPF.TPFPlatform platform, int dxgi, TPF.TexType type, int width, int height, int mips, int count, int unk2,
            int length)
        {
            var texture = new TPF.Texture(platform)
            {
                // Any format number that goes with the DXGI format, which only the header depends on
                Format = Headerizer.textureFormatMap.Where(p => (int)p.Value == dxgi).Select(p => (byte?)p.Key).FirstOrDefault() ?? 255,
                Type = type, Mipmaps = (byte)mips, Bytes = data[..length],
                Header = new()
                {
                    Width = (short)width, Height = (short)height, TextureCount = count, Unk2 = unk2, DXGIFormat = dxgi
                }
            };
            string result;
            try
            {
                var dds = texture.Headerize();
                result = $"{dds.Length} {Hash(dds)}";
            }
            catch (Exception)
            {
                result = "error";
            }
            cases.Add($"{(int)platform} {texture.Format} {dxgi} {(int)type} {width} {height} {mips} {count} {unk2} {length} {result}");
        }

        (int, int)[] sizes =
        [
            (64, 64), (128, 32), (32, 128), (256, 4), (4, 256), (100, 60), (60, 100), (1, 1), (3, 5), (8, 8), (4, 4), (16, 16),
            (17, 33), (0, 0), (512, 16), (128, 128), (256, 256), (512, 256), (260, 132), (-5, 8)
        ];

        // Everything there is an alignment for, then others: BC4, BC5, BC7, B5G5R5A1, R16G16B16A16, 96, 12 and 1 bits
        int[] known = [28, 29, 32, 49, 61, 65, 71, 72, 74, 77, 87, 90, 91];
        int[] others = [80, 83, 98, 86, 11, 2, 6, 24, 103, 66, 104, 250];
        foreach (var platform in new[] { TPF.TPFPlatform.Xbox360, TPF.TPFPlatform.PS5 })
        {
            foreach (int dxgi in known.Concat(others))
            {
                Case(platform, dxgi, TPF.TexType.Texture, 256, 128, 1, 1, 0, 0x40000);
                Case(platform, dxgi, TPF.TexType.Texture, 128, 128, 5, 0, 0, 0x40000);
                Case(platform, dxgi, TPF.TexType.Cubemap, 64, 64, 1, 6, 0, 0x30000);
            }
            for (int i = 0; i < 450; i++)
            {
                var (width, height) = sizes[random.Next(sizes.Length)];
                var formats = random.Next(3) == 0 ? others : known;
                Case(platform, formats[random.Next(formats.Length)], (TPF.TexType)random.Next(4), width, height,
                    random.Next(3) == 0 ? random.Next(12) : 1, random.Next(3) == 0 ? random.Next(1, 8) : 0, 0,
                    random.Next(4) == 0 ? random.Next(4, 0x4000) : 0x40000 >> random.Next(3));
            }
            // As long as the texture, so that the end counts
            foreach (int dxgi in known)
            {
                int bits = dxgi switch { 71 or 72 => 4, 61 or 65 or 74 or 77 => 8, 49 => 16, _ => 32 };
                Case(platform, dxgi, TPF.TexType.Texture, 64, 64, 1, 1, 0, 64 * 64 * bits / 8);
            }
        }

        var switchFormats = Enumerable.Range(0, 200).Where(f => Switch2Headerizer.TryGetFormatInfo(f, out _, out _, out _)).ToArray();
        for (int dxgi = 0; dxgi < 192; dxgi++)
            Case(TPF.TPFPlatform.NintendoSwitch2, dxgi, TPF.TexType.Texture, 100, 60, 4, 1, 2, 0x20000);
        for (int i = 0; i < 700; i++)
        {
            var (width, height) = sizes[random.Next(sizes.Length)];
            int dxgi = switchFormats[random.Next(switchFormats.Length)];
            int unk2 = random.Next(8) == 0 ? random.Next(13) : random.Next(6);
            int count = random.Next(3) == 0 ? random.Next(5) : 0;
            Case(TPF.TPFPlatform.NintendoSwitch2, dxgi, (TPF.TexType)random.Next(4), width, height, random.Next(11), count, unk2,
                random.Next(5) == 0 ? random.Next(4, 0x4000) : 0x40000);
        }
        // The highest block, and more mipmaps than an int has bits
        Case(TPF.TPFPlatform.NintendoSwitch2, 71, TPF.TexType.Texture, 128, 128, 3, 1, 21, 0x40000);
        Case(TPF.TPFPlatform.NintendoSwitch2, 71, TPF.TexType.Texture, 32, 32, 40, 1, 1, 0x40000);
        return cases;
    }

    private const int BlocksPerRow = 64;
    private const int Seeds = 1;

    private static List<string> Astc()
    {
        var cases = new List<string>();
        void Case(string kind, int dxgi, ulong seed, byte[] blocks, int trimX, int trimY)
        {
            AstcDecoder.TryGetBlockSize(dxgi, out int blockWidth, out int blockHeight, out bool srgb);
            int width = blockWidth * BlocksPerRow - trimX;
            int height = blockHeight * (blocks.Length / 16 / BlocksPerRow) - trimY;
            var image = AstcDecoder.Decode(blocks, width, height, blockWidth, blockHeight, srgb);
            cases.Add($"{kind} {dxgi} {seed} {trimX} {trimY} {Hash(image)}");
        }

        for (int dxgi = 133; dxgi < 188; dxgi++)
        {
            if (!AstcDecoder.TryGetBlockSize(dxgi, out _, out _, out _))
                continue;
            for (int seed = 0; seed < Seeds; seed++)
            {
                ulong number = (ulong)(seed * 1000 + dxgi);
                Case("modes", dxgi, number, Modes(new Noise(number)), seed % 3, dxgi % 4);
                Case("valid", dxgi, number, Valid(new Noise(number)), dxgi % 4, seed % 3);
            }
        }
        // Every HDR value, and as many others
        Case("constant", 134, 0, Constants(true), 0, 0);
        Case("constant", 134, 1, Constants(false), 0, 0);
        return cases;
    }

    /// <summary>Every block mode with each number of partitions.</summary>
    private static byte[] Modes(Noise noise)
    {
        var blocks = noise.Bytes(0x2000 * 16);
        for (int i = 0; i < 0x2000; i++)
        {
            ref byte second = ref blocks[i * 16 + 1];
            blocks[i * 16] = (byte)i;
            second = (byte)(second & 0xE0 | i >> 8);
        }
        return blocks;
    }

    /// <summary>
    /// Blocks most of which are well-formed, unlike random ones. The endpoints of blocks with one partition have each mode
    /// in turn.
    /// </summary>
    private static byte[] Valid(Noise noise)
    {
        int[] modes = [0, 1, 4, 5, 6, 8, 9, 10, 12, 13];
        var blocks = noise.Bytes(0x1000 * 16);
        for (int i = 0; i < 0x1000; i++)
        {
            var block = blocks.AsSpan(i * 16, 16);
            uint start = BinaryPrimitives.ReadUInt32LittleEndian(block);
            // A grid of 4 x 4 or a bit more, with a range for the weights that has room for colors
            uint mode = start & 0x4B0 | 0x42;
            uint partitions = (uint)i % 4;
            start = start & 0xFFFFE000 | (partitions == 3 ? mode & ~0x400u : mode) | partitions << 11;
            if (partitions == 0)
                start = start & ~0x1E000u | (uint)modes[i / 4 % modes.Length] << 13;
            else
                // The same endpoint mode for all, of those with the fewest values
                start = start & ~0x1F800000u | (uint)(i / 4 % 2) << 25;
            BinaryPrimitives.WriteUInt32LittleEndian(block, start);
        }
        return blocks;
    }

    private static byte[] Constants(bool isHdr)
    {
        var blocks = new byte[0x4000 * 16];
        for (int i = 0; i < 0x4000; i++)
        {
            var block = blocks.AsSpan(i * 16, 16);
            BinaryPrimitives.WriteUInt64LittleEndian(block, isHdr ? 0xFFFFFFFFFFFFFFFC : 0xFFFFFFFFFFFFFDFC);
            for (int c = 0; c < 4; c++)
                BinaryPrimitives.WriteUInt16LittleEndian(block[(8 + c * 2)..], (ushort)(i * 4 + c));
        }
        return blocks;
    }
}
