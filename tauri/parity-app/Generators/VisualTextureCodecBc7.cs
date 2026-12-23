using System.Buffers.Binary;
using Hexa.NET.DirectXTex;

namespace Smithbox.Parity.VisualTextureCodecBc7;

/// <summary>
/// What DirectXTex decodes from BC6H and BC7 blocks.
///
/// The blocks are random bits after each mode's prefix, reserved ones included. The Rust test makes the same blocks
/// with the same random numbers, so digests of their pixels are enough. A few blocks of each mode are written out with
/// their pixels, to have something to look at when a digest differs.
/// </summary>
public sealed class VisualTextureCodecBc7 : IFixtureGenerator
{
    private const int BC6H_UF16 = 95;
    private const int BC6H_SF16 = 96;
    private const int BC7_UNORM = 98;
    private const int R8G8B8A8_UNORM = 28;
    private const int R32G32B32A32_FLOAT = 2;

    private const int BlocksPerMode = 4096;
    private const int BlocksPerDigest = 512;
    private const int SamplesPerMode = 8;

    public string Crate => "sb-texture";

    public void Generate(Fixtures fixtures)
    {
        var digests = new Dictionary<string, List<string>>();

        using (var samples = new MemoryStream())
        {
            for (int mode = 0; mode <= 8; mode++)
            {
                // The mode is the number of zero bits before the first one. Eight of them are reserved
                var blocks = RandomBlocks((ulong)mode, (byte)(1 << mode), Math.Min(mode + 1, 8));
                var pixels = Decode(blocks, BC7_UNORM, R8G8B8A8_UNORM, 4);
                digests[$"bc7 {mode}"] = Digests(pixels, 64);

                for (int i = 0; i < SamplesPerMode; i++)
                {
                    samples.Write(blocks, i * 16, 16);
                    samples.Write(pixels, i * 64, 64);
                }
            }

            fixtures.Bytes("bc7/bc7.bin", samples.ToArray());
        }

        foreach (bool signed in new[] { false, true })
        {
            using var samples = new MemoryStream();

            for (int prefix = 0; prefix < 32; prefix++)
            {
                // 00 and 01 are whole prefixes. The others have 5 bits
                bool isShort = (prefix & 3) < 2;
                if (isShort && prefix > 1)
                    continue;

                var blocks = RandomBlocks((ulong)(100 + prefix), (byte)prefix, isShort ? 2 : 5);
                var pixels = Decode(blocks, signed ? BC6H_SF16 : BC6H_UF16, R32G32B32A32_FLOAT, 16);
                digests[$"bc6h {(signed ? "signed" : "unsigned")} {prefix}"] = Digests(pixels, 256);

                for (int i = 0; i < SamplesPerMode; i++)
                {
                    samples.Write(blocks, i * 16, 16);
                    samples.Write(pixels, i * 256, 256);
                }
            }

            fixtures.Bytes(signed ? "bc7/bc6h_signed.bin" : "bc7/bc6h_unsigned.bin", samples.ToArray());
        }

        fixtures.Json("bc7/digests.json", digests);
    }

    /// <summary>Random blocks whose lowest <paramref name="bits"/> bits are the prefix.</summary>
    private static byte[] RandomBlocks(ulong seed, byte prefix, int bits)
    {
        var blocks = new byte[BlocksPerMode * 16];
        ulong state = seed;

        for (int i = 0; i < blocks.Length; i += 8)
            BinaryPrimitives.WriteUInt64LittleEndian(blocks.AsSpan(i), SplitMix64(ref state));

        for (int i = 0; i < blocks.Length; i += 16)
            blocks[i] = (byte)((blocks[i] & ~((1 << bits) - 1)) | prefix);

        return blocks;
    }

    private static ulong SplitMix64(ref ulong state)
    {
        state += 0x9E3779B97F4A7C15;
        ulong z = state;
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
        return z ^ (z >> 31);
    }

    /// <summary>The pixels of each block in turn, row by row.</summary>
    private static unsafe byte[] Decode(byte[] blocks, int format, int target, int pixelSize)
    {
        int count = blocks.Length / 16;
        var result = new byte[count * 16 * pixelSize];
        var decoded = DirectXTex.CreateScratchImage();

        try
        {
            fixed (byte* data = blocks)
            {
                // One row of blocks below the other, as wide as a block
                var image = new Image
                {
                    Width = 4,
                    Height = (nuint)count * 4,
                    Format = format,
                    RowPitch = 16,
                    SlicePitch = (nuint)blocks.Length,
                    Pixels = data
                };

                var hr = DirectXTex.Decompress(&image, target, &decoded);
                if (hr.IsFailure)
                    throw new InvalidOperationException($"Decompress failed: 0x{hr.Value:X8}");
            }

            var output = decoded.GetImage(0, 0, 0);
            for (int y = 0; y < count * 4; y++)
            {
                new ReadOnlySpan<byte>(output->Pixels + (long)y * (long)output->RowPitch, 4 * pixelSize)
                    .CopyTo(result.AsSpan(y * 4 * pixelSize));
            }
        }
        finally
        {
            decoded.Release();
        }

        return result;
    }

    /// <summary>FNV-1a of the pixels of every 512 blocks.</summary>
    private static List<string> Digests(byte[] pixels, int blockSize)
    {
        var digests = new List<string>();

        foreach (var chunk in pixels.Chunk(BlocksPerDigest * blockSize))
        {
            ulong hash = 0xCBF29CE484222325;
            foreach (byte b in chunk)
                hash = (hash ^ b) * 0x100000001B3;
            digests.Add($"{hash:x16}");
        }

        return digests;
    }
}
