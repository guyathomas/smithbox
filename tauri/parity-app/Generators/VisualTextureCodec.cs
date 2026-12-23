using System.Runtime.InteropServices;
using System.Text;
using Hexa.NET.DirectXTex;
using SixLabors.ImageSharp.Formats;
using SixLabors.ImageSharp.Formats.Bmp;
using SixLabors.ImageSharp.Formats.Jpeg;
using SixLabors.ImageSharp.Formats.Png;
using SixLabors.ImageSharp.Formats.Tga;
using SixLabors.ImageSharp.Formats.Tiff;
using SixLabors.ImageSharp.Formats.Tiff.Constants;
using SixLabors.ImageSharp.Formats.Webp;
using SixLabors.ImageSharp.PixelFormats;
using SixLabors.ImageSharp.Processing;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.TextureViewer;
using HResult = HexaGen.Runtime.HResult;
using Picture = SixLabors.ImageSharp.Image<SixLabors.ImageSharp.PixelFormats.Rgba32>;
using SharpImage = SixLabors.ImageSharp.Image;

namespace Smithbox.Parity.VisualTextureCodec;

/// <summary>
/// Textures: what DirectXTex, ImageSharp and the Texture Viewer's own code make of small images.
///
/// Each topic is a .txt with a case per line and a .bin with the bytes the cases name by number. A case that fails ends
/// with a bar and the error.
/// </summary>
public sealed unsafe class VisualTextureCodecFixtures : IFixtureGenerator
{
    public string Crate => "sb-texture";

    private const int Float = 2, Bytes = 28, BytesSrgb = 29;
    private static readonly int[] BlockFormats = [71, 72, 74, 75, 77, 78, 80, 81, 83, 84];
    /// <summary>BC6H and BC7, which every encoder compresses to something else.</summary>
    private static readonly int[] LargeFormats = [95, 96, 98, 99];
    private static readonly int[] PairFormats = [68, 69, 107, 108, 109];

    private Fixtures _fixtures;
    private Random _random;

    private sealed class Topic(Fixtures fixtures, string name) : IDisposable
    {
        private readonly StringBuilder _cases = new();
        private readonly MemoryStream _data = new();
        private readonly Dictionary<string, int> _known = [];

        /// <summary>Stores bytes, those that are there already only once.</summary>
        public int Add(ReadOnlySpan<byte> bytes)
        {
            var key = Convert.ToHexString(bytes);
            if (_known.TryGetValue(key, out var number))
                return number;
            _data.Write(BitConverter.GetBytes(bytes.Length));
            _data.Write(bytes);
            return _known[key] = _known.Count;
        }

        public void Case(params object[] values) => _cases.Append(string.Join(' ', values)).Append('\n');

        public void Dispose()
        {
            fixtures.Bytes($"texture_codec/{name}.txt", Encoding.UTF8.GetBytes(_cases.ToString()));
            if (_data.Length > 0)
                fixtures.Bytes($"texture_codec/{name}.bin", _data.ToArray());
        }
    }

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        var topics = new (string, Action<Topic>)[]
        {
            ("facts", Facts), ("read", Read), ("damaged", Damaged), ("write", Write), ("convert", Conversions),
            ("compress", Compressions), ("contrasts", Contrasts), ("scale", Scaling), ("decode", Decoding),
            ("encode", Encoding_), ("patch", Patches), ("grow", Growing), ("resample", Resampling),
            ("images", ImageFiles), ("info", Info), ("blocks", Blocks), ("encode_large", LargeEncoding),
            ("patch_large", LargePatches), ("grow_large", LargeGrowing)
        };
        foreach (var (name, make) in topics)
        {
            _random = new Random(name.Length * 1000 + name[0]);
            using var topic = new Topic(fixtures, name);
            make(topic);
        }
    }

    private static string Hex(HResult result) => $"{result.Value:X8}";

    private static bool IsPlain(int format) => DirectXTex.IsValid(format) && !DirectXTex.IsCompressed(format)
        && !DirectXTex.IsPlanar(format) && !DirectXTex.IsPalettized(format) && !DirectXTex.IsTypeless(format, true)
        && DirectXTex.BitsPerPixel(format) != 0;

    private static int[] PlainFormats => Enumerable.Range(1, 191).Where(IsPlain).ToArray();

    // ---------------------------------------------------------------- Images

    private byte[] Noise(int length)
    {
        var bytes = new byte[length];
        _random.NextBytes(bytes);
        return bytes;
    }

    /// <summary>RGBA pixels: 0 noise, 1 a gradient with soft alpha, 2 two colours, one of them transparent, 3 a colour
    /// with little noise, 4 stripes.</summary>
    private byte[] Pixels(int width, int height, int kind)
    {
        var pixels = new byte[width * height * 4];
        var colors = Noise(8);
        for (var i = 0; i < pixels.Length; i++)
        {
            int x = i / 4 % width, y = i / 4 / width, channel = i % 4;
            pixels[i] = (byte)Math.Clamp(kind switch
            {
                0 => _random.Next(256),
                1 => (x * (channel + 2) * 97 / width + y * (5 - channel) * 53 / height + colors[channel] / 4) % 256,
                4 => (x * 7 + y * 3 + channel * 50) % 256,
                2 => channel == 3 ? (x + y * 2) / 5 % 2 * 255 : colors[channel + (x + y * 2) / 5 % 2 * 4],
                _ => channel == 3 ? 255 : colors[channel] + _random.Next(-9, 10)
            }, 0, 255);
        }
        return pixels;
    }

    private static int Size(int format, int width, int height)
    {
        nuint row, slice;
        DirectXTex.ComputePitch(format, (nuint)width, (nuint)height, &row, &slice, CPFlags.None).ThrowIf();
        return (int)slice;
    }

    /// <summary>Pixels of any format: random bits, but reasonable numbers where they are floating point.</summary>
    private byte[] Data(int format, int width, int height)
    {
        if (format is 26 or 67)
        {
            using var source = new Scratch(Float, width, height, Data(Float, width, height));
            using var converted = new Scratch();
            DirectXTex.Convert(source.Image, format, TexFilterFlags.Default, 0.5f, &converted.Get()->Value).ThrowIf();
            return converted.Bytes();
        }
        float[] special = [0, -0f, 1, -1, 0.5f, 2, 65504, 1e10f, -1e10f, 0.0031308f, 0.04045f, 1e-10f];
        float Number() => _random.Next(6) == 0 ? special[_random.Next(special.Length)]
            : _random.NextSingle() * 1.2f - 0.1f;
        var data = Noise(Size(format, width, height));
        if (format is 2 or 6 or 16 or 20 or 40 or 41)
        {
            foreach (ref var value in MemoryMarshal.Cast<byte, float>(data.AsSpan()))
                value = Number();
        }
        else if (format is 10 or 34 or 54)
        {
            foreach (ref var value in MemoryMarshal.Cast<byte, Half>(data.AsSpan()))
                value = (Half)Math.Clamp(Number(), -65504, 65504);
        }
        return data;
    }

    /// <summary>A native image, released at the end.</summary>
    private sealed class Scratch : IDisposable
    {
        public struct Holder { public ScratchImage Value; }

        private readonly Holder* _image = (Holder*)NativeMemory.Alloc((nuint)sizeof(Holder));

        public Scratch() => _image->Value = DirectXTex.CreateScratchImage();

        public Scratch(int format, int width, int height, ReadOnlySpan<byte> pixels) : this()
        {
            _image->Value.Initialize2D(format, (nuint)width, (nuint)height, 1, 1, CPFlags.None).ThrowIf();
            pixels.CopyTo(new Span<byte>(_image->Value.GetPixels(), (int)_image->Value.GetPixelsSize()));
        }

        public Scratch(TexMetadata metadata, Func<int, byte[]> pixels) : this()
        {
            _image->Value.Initialize(&metadata, CPFlags.None).ThrowIf();
            var size = (int)_image->Value.GetPixelsSize();
            pixels(size).CopyTo(new Span<byte>(_image->Value.GetPixels(), size));
        }

        public Holder* Get() => _image;

        public Hexa.NET.DirectXTex.Image* Image => _image->Value.GetImage(0, 0, 0);

        public byte[] Bytes() =>
            new ReadOnlySpan<byte>(_image->Value.GetPixels(), (int)_image->Value.GetPixelsSize()).ToArray();

        /// <summary>The file DirectXTex writes, or null if it can't.</summary>
        public byte[] Dds(bool dx10, out HResult result)
        {
            var metadata = _image->Value.GetMetadata();
            var blob = DirectXTex.CreateBlob();
            result = DirectXTex.SaveToDDSMemory2(_image->Value.GetImages(), _image->Value.GetImageCount(), &metadata,
                dx10 ? DDSFlags.ForceDx10Ext : DDSFlags.None, &blob);
            var bytes = result.IsFailure ? null
                : new ReadOnlySpan<byte>(blob.GetBufferPointer(), (int)blob.GetBufferSize()).ToArray();
            DirectXTex.BlobRelease(blob);
            return bytes;
        }

        public void Dispose()
        {
            _image->Value.Release();
            NativeMemory.Free(_image);
        }
    }

    private static TexMetadata Texture(int format, int width, int height, int mips = 1, int depth = 1, int count = 1,
        bool cube = false) => new()
    {
        Width = (nuint)width, Height = (nuint)height, Depth = (nuint)depth, ArraySize = (nuint)count,
        MipLevels = (nuint)mips, Format = format, MiscFlags = cube ? 4u : 0,
        Dimension = depth > 1 ? TexDimension.Texture3D : TexDimension.Texture2D
    };

    /// <summary>A DDS file with pixels of <see cref="Data"/> on every level.</summary>
    private byte[] Dds(TexMetadata metadata, bool dx10 = false)
    {
        using var image = new Scratch(metadata, size =>
        {
            var data = new List<byte>();
            while (data.Count < size)
                data.AddRange(DirectXTex.IsCompressed(metadata.Format) ? Noise(size) : Data(metadata.Format, 32, 32));
            return data.Take(size).ToArray();
        });
        return image.Dds(dx10, out _);
    }

    private static byte[] File(byte[] rgba, int width, int height, IImageEncoder encoder)
    {
        using var image = SharpImage.LoadPixelData<Rgba32>(rgba, width, height);
        var stream = new MemoryStream();
        image.Save(stream, encoder);
        return stream.ToArray();
    }

    private static byte[] Rgba(Picture image)
    {
        var pixels = new byte[image.Width * image.Height * 4];
        image.CopyPixelDataTo(pixels);
        return pixels;
    }

    // ---------------------------------------------------------------- Formats and DDS files

    /// <summary>Format, bits, compressed, sRGB, its sRGB form, and the pitches at two sizes.</summary>
    private void Facts(Topic topic)
    {
        for (var format = 0; format <= 200; format++)
        {
            var pitches = new[] { (20, 12), (5, 3) }.Select(size =>
            {
                nuint row, slice;
                var result = DirectXTex.ComputePitch(format, (nuint)size.Item1, (nuint)size.Item2, &row, &slice,
                    CPFlags.None);
                return result.IsFailure ? $"{Hex(result)} 0" : $"{row} {slice}";
            });
            topic.Case([format, DirectXTex.BitsPerPixel(format), DirectXTex.IsCompressed(format) ? 1 : 0,
                DirectXTex.IsSRGB(format) ? 1 : 0, DirectXTex.MakeSRGB(format), .. pitches]);
        }
    }

    private static byte[] Header(int width, int height, int mips, int caps2, int[] pixelFormat, bool nvidia = false)
    {
        var writer = new BinaryWriter(new MemoryStream());
        writer.Write("DDS "u8);
        foreach (var value in new[] { 124, 0x1007, height, width, 0, 0, mips })
            writer.Write(value);
        for (var i = 0; i < 11; i++)
            writer.Write(i == 9 && nvidia ? 0x5454564E : 0);
        foreach (var value in (int[])[32, .. pixelFormat, 0x1000, caps2, 0, 0, 0])
            writer.Write(value);
        return ((MemoryStream)writer.BaseStream).ToArray();
    }

    private static HResult Load(byte[] file, out TexMetadata metadata, out byte[] pixels)
    {
        using var image = new Scratch();
        TexMetadata found;
        HResult result;
        fixed (byte* pointer = file)
            result = DirectXTex.LoadFromDDSMemory(pointer, (nuint)file.Length, DDSFlags.None, &found,
                &image.Get()->Value);
        metadata = found;
        pixels = result.IsFailure ? [] : image.Bytes();
        return result;
    }

    private static void ReadCase(Topic topic, byte[] file)
    {
        var result = Load(file, out var m, out var pixels);
        if (result.IsFailure)
        {
            topic.Case(topic.Add(file), "|", Hex(result));
            return;
        }
        topic.Case([topic.Add(file), .. Describe(m), topic.Add(pixels)]);
    }

    private static object[] Describe(TexMetadata m) =>
        [m.Width, m.Height, m.Depth, m.ArraySize, m.MipLevels, m.MiscFlags, m.MiscFlags2, m.Format, (int)m.Dimension];

    /// <summary>DDS files with what is in them: size, count, mips, flags, format, kind and all pixels.</summary>
    private void Read(Topic topic)
    {
        uint[][] masks =
        [
            [0x41, 32, 0xFF0000, 0xFF00, 0xFF, 0xFF000000], [0x40, 32, 0xFF0000, 0xFF00, 0xFF, 0],
            [0x41, 32, 0xFF, 0xFF00, 0xFF0000, 0xFF000000], [0x40, 32, 0xFF, 0xFF00, 0xFF0000, 0],
            [0x40, 32, 0xFFFF, 0xFFFF0000, 0, 0], [0x41, 32, 0x3FF, 0xFFC00, 0x3FF00000, 0xC0000000],
            [0x41, 32, 0x3FF00000, 0xFFC00, 0x3FF, 0xC0000000], [0x40, 24, 0xFF0000, 0xFF00, 0xFF, 0],
            [0x40, 16, 0xF800, 0x7E0, 0x1F, 0], [0x41, 16, 0x7C00, 0x3E0, 0x1F, 0x8000],
            [0x40, 16, 0x7C00, 0x3E0, 0x1F, 0],
            [0x41, 16, 0xE0, 0x1C, 3, 0xFF00], [0x40, 8, 0xE0, 0x1C, 3, 0], [0x20000, 8, 0xFF, 0, 0, 0],
            [0x20000, 16, 0xFFFF, 0, 0, 0], [0x20001, 16, 0xFF, 0, 0, 0xFF00], [0x20001, 8, 0xFF, 0, 0, 0xFF00],
            [0x40, 8, 0xFF, 0, 0, 0], [0x40, 16, 0xFFFF, 0, 0, 0], [0x41, 16, 0xFF, 0, 0, 0xFF00],
            [2, 8, 0, 0, 0, 0xFF],
            [0x40, 32, 0xFFFFFFFF, 0, 0, 0], [0x21, 16, 0, 0, 0, 0xFF00], [0x20, 8, 0, 0, 0, 0],
            [0x41, 16, 0xF00, 0xF0, 0xF, 0xF000], [0x40, 16, 0xF00, 0xF0, 0xF, 0], [0x20001, 8, 0xF, 0, 0, 0xF0],
            [0x80000, 16, 0xFF, 0xFF00, 0, 0], [0x80000, 32, 0xFF, 0xFF00, 0xFF0000, 0xFF000000],
            [0x80000, 32, 0xFFFF, 0xFFFF0000, 0, 0], [0x40000, 16, 0x1F, 0x3E0, 0xFC00, 0],
            [0x40000, 32, 0xFF, 0xFF00, 0xFF0000, 0], [0x80001, 32, 0x3FF00000, 0xFFC00, 0x3FF, 0xC0000000],
            // None of these is known
            [0x40, 32, 0xFF00, 0xFF, 0, 0], [0x41, 24, 0xFF0000, 0xFF00, 0xFF, 0], [0, 32, 0, 0, 0, 0],
            // NVIDIA's tools mark sRGB and normal maps
            [0x40000041, 32, 0xFF, 0xFF00, 0xFF0000, 0xFF000000], [0x80000041, 32, 0xFF, 0xFF00, 0xFF0000, 0xFF000000]
        ];
        foreach (var m in masks)
        {
            int[] pixels = [(int)m[0], 0, (int)m[1], (int)m[2], (int)m[3], (int)m[4], (int)m[5]];
            var palette = (m[0] & 0x20) != 0 ? 1024 : 0;
            ReadCase(topic, [.. Header(7, 5, 2, 0, pixels, m[0] > 0xFFFFFF), .. Noise(palette + (7 * 5 + 3 * 2) * 4)]);
        }
        var names = "DXT1 DXT2 DXT3 DXT4 DXT5 A2D5 xGBR RxBG RBxG xRBG RGxB xGxR GXRB GRXB RXGB BRGX BC4U BC4S BC5U "
            + "BC5S ATI1 ATI2 A2XY BC6H BC7L BC7\0 RGBG GRGB YUY2 UYVY dxt1 DXT6 $\0\0\0 n\0\0\0 o\0\0\0 p\0\0\0 "
            + "q\0\0\0 r\0\0\0 s\0\0\0 t\0\0\0 u\0\0\0";
        foreach (var name in names.Split(' '))
        {
            int[] pixels = [4, BitConverter.ToInt32(Encoding.ASCII.GetBytes(name)), 0, 0, 0, 0, 0];
            ReadCase(topic, [.. Header(6, 4, 1, 0, pixels), .. Noise(6 * 4 * 16)]);
        }
        int[] dxt1 = [4, BitConverter.ToInt32("DXT1"u8), 0, 0, 0, 0, 0];
        ReadCase(topic, [.. Header(4, 4, 1, 0xFE00, dxt1), .. Noise(48)]);
        ReadCase(topic, [.. Header(4, 4, 1, 0x0600, dxt1), .. Noise(48)]);
        ReadCase(topic, [.. Header(4, 4, 0, 0, dxt1), .. Noise(7)]);
        // No pixels at all
        ReadCase(topic, Header(4, 4, 1, 0, dxt1));
        // Masks that a kind of format has no use for don't count
        foreach (var m in (int[][])[[0x20000, 0, 8, 0xFF, 1, 2, 4], [0x20001, 0, 16, 0xFF, 1, 2, 0xFF00],
            [0x40, 0, 16, 0xF800, 0x7E0, 0x1F, 1], [2, 0, 8, 1, 2, 4, 0xFF], [0x80000, 0, 16, 0xFF, 0xFF00, 1, 2]])
            ReadCase(topic, [.. Header(2, 2, 1, 0, m), .. Noise(8)]);
        // The mark for sRGB counts only if NVIDIA's tools say who they are
        foreach (var nvidia in new[] { false, true })
            ReadCase(topic, [.. Header(4, 4, 1, 0, [0x40000004, .. dxt1[1..]], nvidia), .. Noise(8)]);
        ReadCase(topic, []);
        ReadCase(topic, "DDS "u8.ToArray());

        foreach (var format in Enumerable.Range(1, 191).Where(f => DirectXTex.IsValid(f)))
        {
            var metadata = Texture(format, 8, 4, 2);
            using var image = new Scratch();
            if (image.Get()->Value.Initialize(&metadata, CPFlags.None).IsFailure)
                continue;
            ReadCase(topic, Dds(metadata, true));
        }
        TexMetadata[] shapes =
        [
            Texture(71, 16, 8, count: 3, mips: 2), Texture(28, 4, 4, count: 6, cube: true, mips: 3),
            Texture(71, 8, 8, count: 12, cube: true), Texture(77, 8, 8, depth: 4, mips: 3), Texture(61, 5, 3, depth: 3),
            Texture(28, 7, 1) with { Dimension = TexDimension.Texture1D }, Texture(77, 4, 4) with { MiscFlags2 = 2 },
            Texture(28, 4, 2) with { Dimension = TexDimension.Texture3D }
        ];
        foreach (var shape in shapes)
        {
            ReadCase(topic, Dds(shape));
            ReadCase(topic, Dds(shape, true));
        }
        // What the new header says of alpha
        foreach (byte mode in (byte[])[1, 2, 3, 4, 10])
        {
            var file = Dds(Texture(77, 4, 4), true);
            file[0x90] = mode;
            ReadCase(topic, file);
        }
        // A height that a one dimensional texture can't have counts for nothing if the header doesn't claim it
        foreach (byte flags in (byte[])[7, 5])
        {
            var file = Dds(Texture(28, 7, 1) with { Dimension = TexDimension.Texture1D }, true);
            (file[8], file[0xC]) = (flags, 2);
            ReadCase(topic, file);
        }
        var volume = Dds(Texture(28, 8, 4, depth: 2), true);
        volume[0x80] = 103;
        ReadCase(topic, volume);
    }

    /// <summary>
    /// What a header is refused for: a file, where it is changed, the new value and the error, or 0 and what it says.
    /// </summary>
    private void Damaged(Topic topic)
    {
        byte[][] files = [Dds(Texture(71, 16, 16, 5)), Dds(Texture(71, 16, 16, 5), true),
            Dds(Texture(28, 8, 8, depth: 2), true)];
        uint[] values = [0, 1, 2, 3, 4, 5, 6, 16, 17, 99, 111, 191, 192, 2048, 2049, 16384, 16385, 0x7FFFFFFF,
            0xFFFFFFFF];
        foreach (var file in files)
        {
            for (var offset = 0; offset < file.Length && offset < 148; offset += 4)
            {
                foreach (var value in values)
                {
                    var changed = (byte[])file.Clone();
                    BitConverter.TryWriteBytes(changed.AsSpan(offset), value);
                    var result = Load(changed, out var m, out _);
                    topic.Case([topic.Add(file), offset, value, Hex(result), .. result.IsFailure ? [] : Describe(m)]);
                }
            }
            for (var length = 0; length < file.Length; length += 7)
                topic.Case(topic.Add(file), "cut", length, Hex(Load(file[..length], out _, out _)));
        }
    }

    /// <summary>Texture, header style and the header written, or the error.</summary>
    private void Write(Topic topic)
    {
        var textures = Enumerable.Range(1, 191).Where(f => DirectXTex.IsValid(f))
            .Select(f => Texture(f, 12, 8, 3)).ToList();
        textures.AddRange(
        [
            Texture(71, 16, 8, count: 3), Texture(71, 8, 8, count: 6, cube: true),
            Texture(77, 8, 8, count: 12, cube: true),
            Texture(28, 8, 8, depth: 4, mips: 2), Texture(28, 7, 1) with { Dimension = TexDimension.Texture1D },
            Texture(77, 5, 3) with { MiscFlags2 = 2 }, Texture(74, 5, 3) with { MiscFlags2 = 2 },
            Texture(28, 8, 8) with { MiscFlags = 0x10 }
        ]);
        foreach (var texture in textures)
        {
            foreach (var dx10 in new[] { false, true })
            {
                var m = texture;
                using var image = new Scratch();
                if (image.Get()->Value.Initialize(&m, CPFlags.None).IsFailure)
                    continue;
                // The image doesn't keep the second flags, and they decide on DXT2 and DXT4
                var blob = DirectXTex.CreateBlob();
                var result = DirectXTex.SaveToDDSMemory2(image.Get()->Value.GetImages(),
                    image.Get()->Value.GetImageCount(), &m,
                    dx10 ? DDSFlags.ForceDx10Ext : DDSFlags.None, &blob);
                var size = result.IsFailure ? 0 : (int)blob.GetBufferSize() - (int)image.Get()->Value.GetPixelsSize();
                topic.Case(m.Width, m.Height, m.Depth, m.ArraySize, m.MipLevels, m.MiscFlags, m.MiscFlags2, m.Format,
                    (int)m.Dimension, dx10 ? 1 : 0,
                    result.IsFailure ? $"| {Hex(result)}"
                        : topic.Add(new ReadOnlySpan<byte>(blob.GetBufferPointer(), size)));
                DirectXTex.BlobRelease(blob);
            }
        }
    }

    // ---------------------------------------------------------------- Pixels

    private delegate HResult Operation(Hexa.NET.DirectXTex.Image* source, ScratchImage* target);

    /// <summary>Writes the parameters, the pixels before and those after, or the error.</summary>
    private static void PixelCase(Topic topic, int format, int width, int height,
        byte[] data, object[] values, Operation run)
    {
        using var source = new Scratch(format, width, height, data);
        using var target = new Scratch();
        var result = run(source.Image, &target.Get()->Value);
        topic.Case([.. values, format, width, height, topic.Add(data),
            result.IsFailure ? $"| {Hex(result)}" : topic.Add(target.Bytes())]);
    }

    private static readonly float[] Corners =
    [
        float.NaN, float.PositiveInfinity, float.NegativeInfinity, 0, -0f, 1, -1, -1.5f, 1.0000001f, 0.99999994f,
        // Whole numbers
        0.5f, 1.5f, 2.5f, -0.5f, -2.5f, -5, 126.5f, -127.5f, 254.5f, 255.5f, 1022.5f, 32766.5f, -32768, 65534.5f, 65536,
        2147483520, 2147483648, -2147483648, -3e9f, 3e9f, 4294967040, 1e10f,
        // Parts of 3, 15, 31, 127, 255, 511, 1023, 32767 and 65535
        0.5f / 3, 1.5f / 3, 0.5f / 15, 2.5f / 15, 0.5f / 31, 2.5f / 31, 0.5f / 127, 2.5f / 127, -2.5f / 127, 0.5f / 255,
        2.5f / 255, 0.25f, 0.25000003f, 0.50000006f, 0.5f / 511, -2.5f / 511, 2.5f / 1023, 0.5f / 32767, 2.5f / 32767,
        -2.5f / 32767, 0.5f / 65535, 2.5f / 65535,
        // Half floats: the smallest, those without a leading 1, the largest
        Bits(0x33000000), Bits(0x33000001), Bits(0x33C00000), Bits(0x34200000), Bits(0x34200001), Bits(0x387FE000),
        Bits(0x38801000), Bits(0x38803000), 65504, 65519, 65520,
        // 11 and 10 bits
        Bits(0x35000000), Bits(0x357FFFFF), Bits(0x35800000), Bits(0x36C00000), Bits(0x36400000), Bits(0x388E0000),
        Bits(0x477C0000), Bits(0x477D0000), Bits(0x477E0000), Bits(0x477E0001),
        // A shared exponent, which grows if the mantissa is rounded up
        1.998f, 1.9990234f, 3.997f, 65408, 1e-5f, 1e-40f,
        // The floats of the Xbox
        Bits(0x3E7FFFFF), Bits(0x3E800000), Bits(0x3D010000), Bits(0x41FF0000), 31.875f, 32,
        Bits(0x3C7FFFFF), Bits(0x3C800000), Bits(0x3B018000), Bits(0x43FE0000), 508, 512
    ];

    private static float Bits(uint bits) => BitConverter.UInt32BitsToSingle(bits);

    /// <summary>New format, old format, size, pixels before and after.</summary>
    private void Conversions(Topic topic)
    {
        var sources = PlainFormats.ToDictionary(format => format, format => Data(format, 15, 2));
        void Add(int from, int to) => PixelCase(topic, from, 15, 2, sources[from], [to],
            (source, target) => DirectXTex.Convert(source, to, TexFilterFlags.Default, 0.5f, target));
        foreach (var format in PlainFormats)
        {
            foreach (var to in new[] { Bytes, BytesSrgb, Float })
                Add(format, to);
            Add(Bytes, format);
            Add(Float, format);
        }
        foreach (var (from, to) in new[] {
            (61, 49), (61, 65), (65, 61), (65, 88), (49, 65), (31, 85), (10, 51), (20, 45), (55, 40), (41, 55),
            (13, 20), (13, 45), (40, 31) })
            Add(from, to);
        Add(BytesSrgb, 87);
        Add(BytesSrgb, 91);
        Add(Bytes, 27);
        Add(Bytes, 103);
        Add(Bytes, 71);

        // Numbers at the ends of what a format can hold, or halfway between two that it can
        var corners = Enumerable.Range(0, Corners.Length * 4)
            .SelectMany(i => BitConverter.GetBytes(Corners[(i / 4 + i % 4) % Corners.Length])).ToArray();
        foreach (var to in PlainFormats.Except([Float]))
            PixelCase(topic, Float, Corners.Length, 1, corners, [to],
                (source, target) => DirectXTex.Convert(source, to, TexFilterFlags.Default, 0.5f, target));
    }

    /// <summary>New format, old format, size, pixels before and after, to blocks and back.</summary>
    private void Compressions(Topic topic)
    {
        void Decompress(int format, byte[] blocks)
        {
            foreach (var to in new[] { Bytes, BytesSrgb, Float, 87, 61 })
            {
                PixelCase(topic, format, 18, 8, blocks, [to],
                    (source, target) => DirectXTex.Decompress(source, to, target));
            }
        }
        (int, int, byte[])[] pictures =
        [
            (16, 16, Pixels(16, 16, 0)), (16, 16, Pixels(16, 16, 1)), (20, 12, Pixels(20, 12, 2)),
            (16, 16, Pixels(16, 16, 3)),
            (5, 3, Pixels(5, 3, 1)), (1, 64, Pixels(1, 64, 1)), (4, 4, new byte[64])
        ];
        foreach (var format in BlockFormats)
        {
            Operation compress = (source, target) =>
                DirectXTex.Compress(source, format, TexCompressFlags.Parallel, 0.5f, target);
            foreach (var (width, height, pixels) in pictures)
                PixelCase(topic, DirectXTex.IsSRGB(format) ? BytesSrgb : Bytes, width, height, pixels, [format],
                    compress);
            PixelCase(topic, Float, 9, 6, Data(Float, 9, 6), [format], compress);
            PixelCase(topic, 85, 9, 6, Data(85, 9, 6), [format], compress);

            // Blocks with both ends equal, or the smaller one first, mean something else
            var blocks = Noise(Size(format, 18, 8));
            for (var i = 0; i + 8 <= blocks.Length; i += 24)
            {
                blocks[i + 1] = blocks[i];
                blocks[i + 2] = blocks[i];
                blocks[i + 3] = blocks[i];
            }
            Decompress(format, blocks);
        }
        foreach (var format in LargeFormats)
            Decompress(format, Noise(Size(format, 18, 8)));
        foreach (var from in new[] { 27, 66 })
            PixelCase(topic, from, 8, 4, Noise(Size(from, 8, 4)), [71],
                (source, target) => DirectXTex.Compress(source, 71, TexCompressFlags.Parallel, 0.5f, target));
        PixelCase(topic, 70, 4, 4, Noise(8), [Bytes], (source, target) => DirectXTex.Decompress(source, Bytes, target));
    }

    /// <summary>
    /// Blocks with little and with much contrast: new format, old format, seed, digests of every 512 blocks. The test
    /// makes the pixels from the seed.
    /// </summary>
    private void Contrasts(Topic topic)
    {
        const int digests = 8;
        foreach (var format in new[] { 71, 74, 77, 80, 81, 83, 84 })
        {
            // 8 bits a channel, 16 bits, and 16 bits with a sign
            foreach (var from in new[] { Bytes, 11, 13 })
            {
                var seed = (ulong)(format * 100 + from);
                var channels = ContrastingPixels(seed, 512 * digests);
                var pixels = from == Bytes ? channels.Select(value => (byte)(value >> 8)).ToArray()
                    : MemoryMarshal.AsBytes(channels.AsSpan());
                using var source = new Scratch(from, 4, 512 * digests * 4, pixels);
                using var target = new Scratch();
                DirectXTex.Compress(source.Image, format, TexCompressFlags.Parallel, 0.5f, &target.Get()->Value)
                    .ThrowIf();
                var blocks = target.Bytes();
                topic.Case([format, from, seed,
                    .. blocks.Chunk(blocks.Length / digests).Select(chunk => (object)$"{Digest(chunk):x16}")]);
            }
        }
    }

    /// <summary>Blocks of two colours, with noise of 0 to 15 bits in each channel. In some, red or alpha of one colour
    /// is at an end of its range.</summary>
    private static ushort[] ContrastingPixels(ulong state, int blocks)
    {
        var pixels = new ushort[blocks * 64];
        for (var i = 0; i < pixels.Length; i += 64)
        {
            var first = SplitMix64(ref state);
            var second = SplitMix64(ref state);
            var kind = SplitMix64(ref state);
            first = (kind >> 32 & 7) switch
            {
                0 => first & 0x0000_FFFF_FFFF_FFFF,
                1 => first | 0xFFFF_0000_0000_0000,
                2 => first & 0xFFFF_FFFF_FFFF_0000,
                3 => first | 0x0000_0000_0000_FFFF,
                4 => first & 0xFFFF_FFFF_FFFF_0000 | 0x7FFF,
                5 => first & 0xFFFF_FFFF_FFFF_0000 | 0x8000,
                _ => first
            };
            for (var pixel = 0; pixel < 16; pixel++)
            {
                var noise = SplitMix64(ref state);
                var color = noise >> 62 == 0 && (kind >> 40 & 1) == 0 ? second : first;
                for (var channel = 0; channel < 4; channel++)
                {
                    var bits = (int)(kind >> 4 * channel & 15);
                    var value = (color >> 16 * channel & 0xFFFF) + (noise >> 15 * channel & (1u << bits) - 1);
                    pixels[i + pixel * 4 + channel] = (ushort)Math.Min(value, 0xFFFF);
                }
            }
        }
        return pixels;
    }

    /// <summary>
    /// New size or "mips" and their number, format, old size, pixels before and after. Images of a single row are left
    /// out: DirectXTex averages theirs with memory it never set.
    /// </summary>
    private void Scaling(Topic topic)
    {
        (int, int, int, int)[] sizes =
            [(16, 16, 8, 8), (20, 12, 33, 7), (5, 3, 17, 9), (64, 4, 3, 3), (1, 32, 4, 16), (10, 6, 5, 3),
                (4, 4, 4, 4), (16, 8, 8, 6), (8, 16, 6, 8)];
        (int, int, int)[] chains = [(32, 16, 0), (20, 12, 0), (1, 32, 0), (64, 2, 0), (5, 3, 0), (16, 16, 3),
            (16, 16, 9), (16, 12, 0), (12, 16, 0)];
        foreach (var format in new[] { Bytes, BytesSrgb, Float, 10, 61, 85, 86, 87 })
        {
            foreach (var (width, height, newWidth, newHeight) in sizes)
            {
                PixelCase(topic, format, width, height, Data(format, width, height), [newWidth, newHeight],
                    (source, target) =>
                        DirectXTex.Resize(source, (nuint)newWidth, (nuint)newHeight, TexFilterFlags.Default, target));
            }
            foreach (var (width, height, levels) in chains)
            {
                PixelCase(topic, format, width, height, Data(format, width, height), ["mips", levels],
                    (source, target) =>
                        DirectXTex.GenerateMipMaps(source, TexFilterFlags.Default, (nuint)levels, target, false));
            }
        }
    }

    // ---------------------------------------------------------------- The application's own code

    private static object Bar(string error) => $"| {error}";

    /// <summary>DDS file, size and RGBA pixels.</summary>
    private void Decoding(Topic topic)
    {
        void Add(byte[] file)
        {
            using var image = DdsDecoder.DecodeToImage(file, out var error);
            if (image == null)
                topic.Case(topic.Add(file), Bar(error));
            else
                topic.Case(topic.Add(file), image.Width, image.Height, topic.Add(Rgba(image)));
        }
        foreach (var format in PlainFormats.Concat(BlockFormats).Concat(LargeFormats))
            Add(Dds(Texture(format, 12, 8), format % 2 == 0));
        foreach (var format in new[] { 27, 70, 94, 97, 103 })
            Add(Dds(Texture(format, 12, 8)));
        Add(Dds(Texture(71, 20, 12, 5)));
        Add(Dds(Texture(98, 10, 7, 4)));
        Add(Dds(Texture(77, 8, 8, count: 6, cube: true, mips: 2)));
        Add(Dds(Texture(95, 8, 8, count: 6, cube: true, mips: 2)));
        Add(Dds(Texture(83, 8, 8, depth: 3)));
        Add(Dds(Texture(71, 64, 64))[..300]);
        Add(
            "no DDS file, but long enough to have the header of one, which takes 128 bytes: a sentence without"u8
            .ToArray().Concat(Noise(80)).ToArray());
    }

    private static void EncodeCase(Topic topic, byte[] source, string extension, TextureEncodeRequest request)
    {
        var result = TextureEncoder.Encode(source, extension, request);
        topic.Case(topic.Add(source), extension, request.TargetFormat, request.ForceDx10Header ? 1 : 0,
            request.LegacyFourCC ?? "-", request.MipLevels, request.ResizeWidth, request.ResizeHeight,
            result.Dds == null ? Bar(result.Error)
                : $"{result.Width} {result.Height} {result.MipLevels} {(result.PassedThrough ? 1 : 0)} "
                    + $"{topic.Add(result.Dds)}");
    }

    /// <summary>File, extension, format, DX10 header, FourCC, mips, new size, and the result with its size, mips and
    /// whether it is the file itself.</summary>
    private void Encoding_(Topic topic)
    {
        var picture = File(Pixels(16, 16, 1), 16, 16, new PngEncoder());
        var wide = File(Pixels(20, 12, 1), 20, 12, new PngEncoder());
        var formats = TextureFormats.Choices.Select(choice => choice.Dxgi)
            .Except(LargeFormats).ToArray();
        foreach (var format in formats)
        {
            foreach (var mips in new[] { 0, 1, 3 })
                EncodeCase(topic, picture, ".png",
                    new() { TargetFormat = format, MipLevels = mips, ForceDx10Header = mips == 1 });
            EncodeCase(topic, wide, ".png", new() { TargetFormat = format, MipLevels = 20, ForceDx10Header = true });
            EncodeCase(topic, wide, ".png",
                new() { TargetFormat = format, MipLevels = 2, ResizeWidth = 12, ResizeHeight = 8 });
        }
        EncodeCase(topic, File(Pixels(8, 8, 2), 8, 8, new TgaEncoder { BitsPerPixel = TgaBitsPerPixel.Bit32 }), ".TGA",
            new() { TargetFormat = 77 });
        EncodeCase(topic, File(Pixels(8, 8, 2), 8, 8, new BmpEncoder()), ".whatever", new() { TargetFormat = 71 });
        foreach (var format in new[] { 2, 24, 49, 61, 85, 26 })
            EncodeCase(topic, picture, ".png", new() { TargetFormat = format, MipLevels = 1 });

        // Floating point isn't cut to 8 bits on the way
        EncodeCase(topic, Dds(Texture(10, 16, 8)), ".dds", new() { TargetFormat = Float, MipLevels = 1 });
        // Half of a size counts as none
        EncodeCase(topic, picture, ".png", new() { TargetFormat = 71, ResizeWidth = 8 });
        EncodeCase(topic, picture, ".png", new() { TargetFormat = 71, ResizeHeight = 8 });

        // The other names of BC4 and BC5
        foreach (var name in new[] { "ATI1", "BC4U", "ATI2", "BC5U", "DXT1", "DX10", "ATI" })
        {
            foreach (var format in new[] { 80, 83, 71 })
                EncodeCase(topic, wide, ".png", new() { TargetFormat = format, MipLevels = 1, LegacyFourCC = name });
        }
        EncodeCase(topic, wide, ".png",
            new() { TargetFormat = 83, MipLevels = 1, LegacyFourCC = "ATI2", ForceDx10Header = true });

        // DDS files: kept, or taken apart
        foreach (var format in (int[])[71, 77, 78, 80, 83, 84, 28, 29, 87, 10, 26, 41, .. LargeFormats])
        {
            var full = Dds(Texture(format, 16, 8, 5));
            EncodeCase(topic, full, ".dds", new() { TargetFormat = format });
            EncodeCase(topic, full, ".DDS",
                new() { TargetFormat = format, MipLevels = 5, ResizeWidth = 16, ResizeHeight = 8 });
            if (!LargeFormats.Contains(format))
                EncodeCase(topic, full, ".dds", new() { TargetFormat = format, MipLevels = 1 });
            EncodeCase(topic, full, ".dds", new() { TargetFormat = format == 71 ? 77 : 71, MipLevels = 1 });
            // Half floats show the last bit of the conversion from sRGB, which isn't the same on every system
            if (!DirectXTex.IsSRGB(format))
                EncodeCase(topic, full, ".dds", new() { TargetFormat = 10, MipLevels = 1 });
        }
        var cube = Dds(Texture(71, 8, 8, count: 6, cube: true));
        EncodeCase(topic, cube, ".dds", new() { TargetFormat = 71, MipLevels = 1 });
        EncodeCase(topic, Dds(Texture(71, 8, 8, depth: 2)), ".dds", new() { TargetFormat = 71, MipLevels = 1 });

        // Failures
        EncodeCase(topic, Dds(Texture(71, 16, 16))[..200], ".dds", new() { TargetFormat = 71 });
        EncodeCase(topic, Dds(Texture(27, 8, 8)), ".dds", new() { TargetFormat = 71 });
        foreach (var format in new[] { 77, 95, 98 })
        {
            EncodeCase(topic, File(Pixels(10, 7, 0), 10, 7, new PngEncoder()), ".png",
                new() { TargetFormat = format });
            EncodeCase(topic, picture, ".png", new() { TargetFormat = format, ResizeWidth = 10, ResizeHeight = 8 });
            EncodeCase(topic, picture, ".png", new() { TargetFormat = format, ResizeWidth = 8, ResizeHeight = 10 });
        }
        foreach (var format in new[] { 0, 27, 70, 94, 97, 103, 250 })
            EncodeCase(topic, picture, ".png", new() { TargetFormat = format });
    }

    private static void PatchCase(Topic topic, byte[] sheet, params CellPatch[] patches)
    {
        var result = TextureCellPatcher.Patch(sheet, patches);
        topic.Case([topic.Add(sheet), patches.Length, .. patches.Select(p =>
                $"{p.Name} {p.X} {p.Y} {p.Width} {p.Height} {topic.Add(p.ImageBytes)} {p.Extension}"),
            result.Dds == null ? Bar(result.Error) : $"{result.MipLevels} {topic.Add(result.Dds)}"]);
    }

    /// <summary>Sheet, count of cells, each with name, place, size, image and extension, mips and result.</summary>
    private void Patches(Topic topic)
    {
        var small = File(Pixels(9, 14, 1), 9, 14, new PngEncoder());
        var square = File(Pixels(8, 8, 2), 8, 8, new PngEncoder());
        var dds = Dds(Texture(77, 12, 12));
        CellPatch[] cells =
        [
            new("within", 8, 12, 8, 8, square, ".png"), new("across", 5, 7, 10, 9, small, ".png"),
            new("before", -3, -5, 12, 12, small, ".png"), new("beyond", 25, 26, 20, 20, small, ".png"),
            new("outside", 40, 0, 8, 8, square, ".png"), new("dot", 31, 1, 1, 1, square, ".png"),
            new("dds", 13, 2, 12, 12, dds, ".DDS")
        ];
        foreach (var format in new[] { 71, 72, 74, 77, 78, 80, 83, 81, 87, 91, 88, 61, 49, 85, 86, 115, 24, 26 })
        {
            var sheet = Dds(Texture(format, 32, 32, 6), format is 72 or 87);
            var i = format % cells.Length;
            PatchCase(topic, sheet, cells[i]);
            PatchCase(topic, Dds(Texture(format, 24, 20)), cells[(i + 1) % cells.Length],
                cells[(i + 3) % cells.Length]);
        }
        foreach (var cell in cells)
            PatchCase(topic, Dds(Texture(71, 32, 32, 6)), cell);
        PatchCase(topic, Dds(Texture(77, 32, 32, 3)), cells);
        PatchCase(topic, Dds(Texture(71, 64, 16, 7)), new CellPatch("wide", -100, 3, 300, 5, small, ".png"));
        PatchCase(topic, NoAlpha(), cells[1]);

        // Failures
        var bc1 = Dds(Texture(71, 16, 16));
        PatchCase(topic, bc1[..150], cells[0]);
        PatchCase(topic, Dds(Texture(71, 8, 8, count: 6, cube: true)), cells[0]);
        PatchCase(topic, Dds(Texture(71, 8, 8, depth: 2)), cells[0]);
        foreach (var format in new[] { 94, 95, 96, 97, 10, 27, 103 })
            PatchCase(topic, Dds(Texture(format, 16, 16)), cells[0]);
        PatchCase(topic, bc1, new CellPatch("flat", 0, 0, 0, 4, small, ".png"));
        PatchCase(topic, bc1, new CellPatch("low", 0, 0, 4, 0, small, ".png"));
        PatchCase(topic, bc1, new CellPatch("negative", 0, 0, 4, -4, small, ".png"));
        PatchCase(topic, bc1, new CellPatch("broken", 0, 0, 0, 0, bc1[..140], ".dds"));
    }

    /// <summary>A sheet with 5 bits for each colour, whose header says that the last bit isn't alpha.</summary>
    private byte[] NoAlpha() => [.. Header(16, 16, 2, 0, [0x40, 0, 16, 0x7C00, 0x3E0, 0x1F, 0]), .. Noise(640)];

    private static void GrowCase(Topic topic, byte[] sheet, int width, int height)
    {
        var result = TextureCellPatcher.Grow(sheet, width, height);
        topic.Case(topic.Add(sheet), width, height, result.Dds == null ? Bar(result.Error) : topic.Add(result.Dds));
    }

    /// <summary>Sheet, new size and the result.</summary>
    private void Growing(Topic topic)
    {
        void Add(byte[] sheet, int width, int height) => GrowCase(topic, sheet, width, height);
        foreach (var format in new[] { 71, 74, 78, 80, 81, 83, 87, 28, 61, 68 })
            Add(Dds(Texture(format, 16, 8, 3), format % 3 == 0), 32, 20);
        var sheet = Dds(Texture(71, 20, 12, 5));
        Add(sheet, 20, 12);
        Add(sheet, 21, 12);
        Add(sheet, 19, 12);
        Add(sheet, 20, 11);
        Add(NoAlpha(), 20, 32);
        Add(sheet[..200], 32, 32);
        Add(sheet[..100], 32, 32);
        Add(Dds(Texture(71, 8, 8, count: 6, cube: true)), 32, 32);
        foreach (var format in new[] { 66, 70, 94, 97 })
            Add(Dds(Texture(format, 8, 8)), 32, 32);
    }

    // ---------------------------------------------------------------- ImageSharp

    /// <summary>Old size, new size, pixels before and after.</summary>
    private void Resampling(Topic topic)
    {
        (int, int, int, int)[] sizes =
        [
            (20, 12, 33, 17), (48, 40, 16, 16), (5, 3, 40, 24), (32, 32, 16, 16), (7, 9, 7, 20), (30, 10, 9, 10),
            (1, 1, 5, 4),
            (16, 16, 24, 24), (64, 2, 5, 9), (13, 40, 40, 13), (45, 56, 15, 14), (69, 14, 23, 7), (10, 12, 39, 12)
        ];
        for (var i = 0; i < sizes.Length; i++)
        {
            var (width, height, newWidth, newHeight) = sizes[i];
            // The stripes show in which order the weighted pixels are added up
            var pixels = Pixels(width, height, i < 10 ? i % 3 : 4);
            using var image = SharpImage.LoadPixelData<Rgba32>(pixels, width, height);
            image.Mutate(context => context.Resize(newWidth, newHeight));
            topic.Case(width, height, newWidth, newHeight, topic.Add(pixels), topic.Add(Rgba(image)));
        }
    }

    /// <summary>
    /// "read" with a name, a file, the size and the pixels in it, or "export" with a kind of file, the size, the pixels
    /// before, and those in the file that the application's export writes.
    /// </summary>
    private void ImageFiles(Topic topic)
    {
        const int width = 20, height = 12;
        void Read(string name, byte[] file)
        {
            using var image = SharpImage.Load<Rgba32>(file);
            topic.Case("read", name, topic.Add(file), image.Width, image.Height, topic.Add(Rgba(image)));
        }
        var pixels = Pixels(width, height, 1);
        void Add(string name, IImageEncoder encoder) => Read(name, File(pixels, width, height, encoder));

        foreach (var (name, type, depth) in new[]
        {
            ("rgba8", PngColorType.RgbWithAlpha, PngBitDepth.Bit8), ("rgb8", PngColorType.Rgb, PngBitDepth.Bit8),
            ("gray1", PngColorType.Grayscale, PngBitDepth.Bit1), ("gray4", PngColorType.Grayscale, PngBitDepth.Bit4),
            ("gray8", PngColorType.Grayscale, PngBitDepth.Bit8),
            ("gray_alpha8", PngColorType.GrayscaleWithAlpha, PngBitDepth.Bit8),
            ("palette4", PngColorType.Palette, PngBitDepth.Bit4), ("palette8", PngColorType.Palette, PngBitDepth.Bit8)
        })
        {
            Add($"png_{name}", new PngEncoder { ColorType = type, BitDepth = depth });
        }
        using (var deep = new SixLabors.ImageSharp.Image<Rgba64>(width, height))
        {
            for (var i = 0; i < width * height; i++)
            {
                ushort Channel() => (ushort)_random.Next(65536);
                deep[i % width, i / width] = new Rgba64(Channel(), Channel(), Channel(), Channel());
            }
            foreach (var type in new[] {
                PngColorType.RgbWithAlpha, PngColorType.Rgb, PngColorType.Grayscale, PngColorType.GrayscaleWithAlpha })
            {
                var stream = new MemoryStream();
                deep.Save(stream, new PngEncoder { ColorType = type, BitDepth = PngBitDepth.Bit16 });
                Read($"png_{type}16".ToLowerInvariant(), stream.ToArray());
            }
        }
        foreach (var bits in Enum.GetValues<TgaBitsPerPixel>())
        {
            foreach (var compression in Enum.GetValues<TgaCompression>())
                Add($"tga_{bits}_{compression}".ToLowerInvariant(),
                    new TgaEncoder { BitsPerPixel = bits, Compression = compression });
        }
        // Kinds of TGA that ImageSharp doesn't write: bits of a pixel, flags and the kind, with or without a palette
        foreach (var (bits, flags, kind) in new[] {
            (16, 0x21, 2), (16, 0, 2), (15, 0x10, 2), (32, 0, 2), (24, 0x30, 2), (8, 0x20, 1), (8, 1, 1),
            (16, 0x28, 3) })
        {
            var colors = kind == 1 ? flags == 1 ? 16 : 24 : 0;
            var writer = new BinaryWriter(new MemoryStream());
            writer.Write([3, (byte)(colors > 0 ? 1 : 0), (byte)kind]);
            writer.Write([0, 0, 0, (byte)(colors > 0 ? 1 : 0), (byte)colors, 0, 0, 0, 0]);
            writer.Write([width, 0, height, 0, (byte)bits, (byte)flags, 1, 2, 3]);
            writer.Write(Noise(256 * colors / 8 + width * height * ((bits + 7) / 8)));
            Read($"tga_{bits}_flags{flags}_kind{kind}", ((MemoryStream)writer.BaseStream).ToArray());
        }
        foreach (var bits in Enum.GetValues<BmpBitsPerPixel>())
            Add($"bmp_{bits}".ToLowerInvariant(), new BmpEncoder { BitsPerPixel = bits });
        Add("bmp_alpha", new BmpEncoder { BitsPerPixel = BmpBitsPerPixel.Bit32, SupportTransparency = true });
        // Plain bitmaps of 32 bits, whose fourth byte is alpha only if it is ever used
        foreach (var (name, alpha, up) in new[] {
            ("unused", false, true), ("used", true, true), ("down", true, false) })
        {
            var writer = new BinaryWriter(new MemoryStream());
            writer.Write("BM"u8);
            foreach (var value in new[] { 54 + pixels.Length, 0, 54, 40, width,
                up ? height : -height, 1 | 32 << 16, 0, 0, 0, 0, 0, 0 })
                writer.Write(value);
            writer.Write(pixels.Select((value, i) => i % 4 == 3 && !alpha ? (byte)0 : value).ToArray());
            Read($"bmp_plain32_{name}", ((MemoryStream)writer.BaseStream).ToArray());
        }
        // Here masks say where the colours are, and none for alpha
        var masked = new BinaryWriter(new MemoryStream());
        masked.Write("BM"u8);
        foreach (var value in new[] { 66 + pixels.Length, 0, 66, 40, width, height, 1 | 32 << 16, 3, 0, 0, 0, 0, 0,
            0xFF, 0xFF00, 0xFF0000 })
            masked.Write(value);
        masked.Write(pixels);
        Read("bmp_masks32", ((MemoryStream)masked.BaseStream).ToArray());
        foreach (var bits in new[] { TiffBitsPerPixel.Bit1, TiffBitsPerPixel.Bit8, TiffBitsPerPixel.Bit24,
            TiffBitsPerPixel.Bit32, TiffBitsPerPixel.Bit48, TiffBitsPerPixel.Bit64 })
        {
            foreach (var compression in new[] {
                TiffCompression.None, TiffCompression.Lzw, TiffCompression.Deflate, TiffCompression.PackBits })
            {
                if (bits == TiffBitsPerPixel.Bit8)
                    continue;
                Add($"tiff_{bits}_{compression}".ToLowerInvariant(),
                    new TiffEncoder { BitsPerPixel = bits, Compression = compression });
            }
        }
        foreach (var type in Enum.GetValues<JpegColorType>())
        {
            if (type is JpegColorType.Cmyk or JpegColorType.Ycck)
                continue;
            Add($"jpeg_{type}".ToLowerInvariant(), new JpegEncoder { ColorType = type, Quality = 90 });
        }
        Add("jpeg_progressive", new JpegEncoder { ColorType = JpegColorType.YCbCrRatio444, Progressive = true });
        Add("webp_lossless", new WebpEncoder { FileFormat = WebpFileFormatType.Lossless });
        Add("webp_lossy", new WebpEncoder { FileFormat = WebpFileFormatType.Lossy });

        var folder = Directory.CreateTempSubdirectory();
        for (var kind = 0; kind < 3; kind++)
        {
            var before = Pixels(width, height, kind);
            using var source = new Scratch(Bytes, width, height, before);
            foreach (var type in Enum.GetValues<TextureExportType>().Where(type => type != TextureExportType.DDS))
            {
                TexUtils.ExportImage(Path.Join(folder.FullName, "image"), source.Dds(false, out _), type);
                using var after = SharpImage.Load<Rgba32>(
                    Path.Join(folder.FullName, $"image{TexUtils.GetExportExtension(type)}"));
                topic.Case("export", TexUtils.GetExportExtension(type), width, height,
                    topic.Add(before), topic.Add(Rgba(after)));
            }
        }
        folder.Delete(true);

        // Kinds of TIFF that ImageSharp doesn't write: with a fourth channel of unknown meaning, with colours that are
        // multiplied by their alpha, and with a palette, whose colours have 16 bits or only 8. Here kind 2 is RGB and 3
        // a palette, and the extra channel is 0 or odd if unknown and 1 if the colours are multiplied by it
        foreach (var (name, bits, extra, bigEndian) in new[]
        {
            ("unknown8", 8, 0, false), ("unknown16", 16, 0, true), ("odd8", 8, 999, true),
            ("premultiplied8", 8, 1, true), ("premultiplied16", 16, 1, false), ("premultiplied32", 32, 1, false)
        })
        {
            var data = Noise(width * height * bits / 2);
            if (bits == 32)
            {
                foreach (ref var value in MemoryMarshal.Cast<byte, float>(data.AsSpan()))
                    value = _random.NextSingle();
            }
            Read($"tiff_{name}", Tiff(width, height, bits, 2, data, bigEndian, extra: extra));
        }
        foreach (var largest in new[] { 255, 65535 })
        {
            var colors = Enumerable.Range(0, 768).Select(_ => _random.Next(largest + 1)).ToArray();
            Read($"tiff_palette{largest}", Tiff(width, height, 8, 3, Noise(width * height), largest > 255, colors));
        }
    }

    /// <summary>A plain TIFF file: a header, the pixels, long values, and the tags with their short values.</summary>
    private static byte[] Tiff(int width, int height, int bits, int kind, byte[] pixels, bool bigEndian,
        int[] colors = null, int extra = 0)
    {
        var file = new List<byte>();
        void Add(int value, int bytes)
        {
            var number = BitConverter.GetBytes(value)[..bytes];
            file.AddRange(bigEndian ? number.Reverse() : number);
        }
        var channels = colors == null ? 4 : 1;
        var (bitsAt, colorsAt) = (8 + pixels.Length, 8 + pixels.Length + channels * 2);
        file.AddRange(bigEndian ? "MM"u8 : "II"u8);
        Add(42, 2);
        Add(colorsAt + (colors?.Length ?? 0) * 2, 4);
        file.AddRange(pixels);
        for (var i = 0; i < channels; i++)
            Add(bits, 2);
        foreach (var color in colors ?? [])
            Add(color, 2);
        (int Name, int Count, int Value)[] tags =
        [
            (256, 1, width), (257, 1, height), (258, channels, channels == 1 ? bits : bitsAt), (259, 1, 1),
            (262, 1, kind), (273, 1, 8), (277, 1, channels), (278, 1, height), (279, 1, pixels.Length),
            colors == null ? (338, 1, extra) : (320, colors.Length, colorsAt), (339, 1, bits == 32 ? 3 : 1)
        ];
        Add(tags.Length, 2);
        foreach (var (name, count, value) in tags)
        {
            Add(name, 2);
            Add(3, 2);
            Add(count, 4);
            // A short value comes first in its 4 bytes
            Add(value, count == 1 ? 2 : 4);
            if (count == 1)
                Add(0, 2);
        }
        Add(0, 4);
        return file.ToArray();
    }

    // ---------------------------------------------------------------- TPF files

    /// <summary>
    /// "label" with a format and its label, "info" with a DDS file and what the application says of it, "suggest" with
    /// a game, a format and its format byte.
    /// </summary>
    private void Info(Topic topic)
    {
        for (var format = 0; format <= 140; format++)
            topic.Case("label", format, TextureFormats.GetLabel(format));

        byte[][] files =
        [
            Dds(Texture(71, 16, 8, 5)), Dds(Texture(77, 16, 8), true), Dds(Texture(83, 8, 8, 2)),
            Dds(Texture(28, 5, 3)),
            Dds(Texture(41, 4, 4)), Dds(Texture(71, 8, 8, count: 6, cube: true)), Dds(Texture(99, 8, 8), true),
            Dds(Texture(71, 8, 8))[..100], Header(8, -8, -3, 0, [4, BitConverter.ToInt32("ATI2"u8), 0, 0, 0, 0, 0])
        ];
        var tpf = new TPF { Platform = TPF.TPFPlatform.PC };
        foreach (var file in files)
        {
            var texture = new TPF.Texture("texture", 0, 0, files[0], TPF.TPFPlatform.PC) { Bytes = file };
            var info = TextureFormats.GetInfo(tpf, texture);
            topic.Case("info", topic.Add(file), info.Width, info.Height,
                info.MipLevels, info.Dxgi, info.Dx10Header ? 1 : 0,
                info.Readable ? 1 : 0, info.FormatName, info.FourCC?.Replace("\0", "\\0") ?? "-");
        }
        foreach (var game in Enum.GetValues<ProjectType>())
        {
            foreach (var format in new[] { 71, 72, 74, 75, 77, 78, 80, 81, 83, 95, 96, 98, 99, 28, 29, 87, 91, 10, 2 })
                topic.Case("suggest", game, format, TextureFormats.SuggestFormatByte(game, null, format));
        }
    }

    // ---------------------------------------------------------------- BC6H and BC7

    /// <summary>
    /// Random blocks of every mode, reserved ones included: format, seed, the first bits of each block and their
    /// number, a few of the blocks with their pixels, and digests of the pixels of every 512 blocks. The test makes the
    /// other blocks from the seed.
    /// </summary>
    private void Blocks(Topic topic)
    {
        const int count = 4096, samples = 8, digests = 8;
        void Add(int format, int prefix, int bits)
        {
            var blocks = new byte[count * 16];
            var seed = (ulong)(format * 100 + prefix);
            var state = seed;
            foreach (ref var value in MemoryMarshal.Cast<byte, ulong>(blocks.AsSpan()))
                value = SplitMix64(ref state);
            for (var i = 0; i < blocks.Length; i += 16)
                blocks[i] = (byte)(blocks[i] >> bits << bits | prefix);

            // One block below the other, so that their pixels follow each other
            using var source = new Scratch(format, 4, count * 4, blocks);
            using var target = new Scratch();
            DirectXTex.Decompress(source.Image, format == 98 ? Bytes : Float, &target.Get()->Value).ThrowIf();
            var pixels = target.Bytes();
            topic.Case([format, seed, prefix, bits, topic.Add(blocks.AsSpan(0, samples * 16)),
                topic.Add(pixels.AsSpan(0, pixels.Length / count * samples)),
                .. pixels.Chunk(pixels.Length / digests).Select(chunk => (object)$"{Digest(chunk):x16}")]);
        }

        // The mode of BC7 is the number of zero bits before the first one. Eight of them are reserved
        for (var mode = 0; mode <= 8; mode++)
            Add(98, 1 << mode & 0xFF, Math.Min(mode + 1, 8));
        foreach (var format in new[] { 95, 96 })
        {
            // 00 and 01 are whole modes. The others have 5 bits
            for (var mode = 0; mode < 32; mode++)
            {
                if (mode < 2)
                    Add(format, mode, 2);
                else if ((mode & 2) != 0)
                    Add(format, mode, 5);
            }
        }
    }

    private static ulong SplitMix64(ref ulong state)
    {
        state += 0x9E3779B97F4A7C15;
        var z = state;
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
        return z ^ (z >> 31);
    }

    /// <summary>FNV-1a.</summary>
    private static ulong Digest(byte[] bytes) =>
        bytes.Aggregate(0xCBF29CE484222325, (hash, value) => (hash ^ value) * 0x100000001B3);

    /// <summary>As in the encode topic, but only the headers, sizes and how near the pixels are can match.</summary>
    private void LargeEncoding(Topic topic)
    {
        foreach (var format in LargeFormats)
        {
            for (var kind = 1; kind < 4; kind++)
            {
                var picture = File(Pixels(32, 16, kind), 32, 16, new PngEncoder());
                EncodeCase(topic, picture, ".png",
                    new() { TargetFormat = format, MipLevels = kind - 1, ForceDx10Header = kind == 2 });
            }
            var wide = File(Pixels(20, 12, 1), 20, 12, new PngEncoder());
            EncodeCase(topic, wide, ".png",
                new() { TargetFormat = format, MipLevels = 2, ResizeWidth = 12, ResizeHeight = 8 });
        }
        using var hdr = new Scratch(10, 16, 16, Data(10, 16, 16));
        foreach (var format in LargeFormats)
            EncodeCase(topic, hdr.Dds(true, out _), ".dds", new() { TargetFormat = format, LegacyFourCC = "ATI2" });
    }

    /// <summary>As in the patch topic. The same blocks have to change.</summary>
    private void LargePatches(Topic topic)
    {
        var small = File(Pixels(9, 14, 1), 9, 14, new PngEncoder());
        var square = File(Pixels(8, 8, 2), 8, 8, new PngEncoder());
        var dds = Dds(Texture(98, 12, 12));
        foreach (var format in new[] { 98, 99 })
        {
            PatchCase(topic, Dds(Texture(format, 32, 32, 6)), new CellPatch("within", 8, 12, 8, 8, square, ".png"));
            PatchCase(topic, Dds(Texture(format, 24, 20, 3), true),
                new CellPatch("across", 5, 7, 10, 9, small, ".png"), new CellPatch("dds", 13, -2, 12, 12, dds, ".dds"));
        }
    }

    /// <summary>As in the grow topic. The new blocks have to be as empty.</summary>
    private void LargeGrowing(Topic topic)
    {
        foreach (var format in LargeFormats)
            GrowCase(topic, Dds(Texture(format, 16, 8, 3), format % 2 == 0), 28, 20);
    }
}
