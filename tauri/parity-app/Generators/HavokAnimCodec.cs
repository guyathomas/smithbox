using System.Buffers.Binary;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;
using Havok.Shared;
using StudioCore.Renderer;
using StudioCore.Utilities;
using static StudioCore.Utilities.SplineCompressedLayout;

namespace Smithbox.Parity.HavokAnimCodec;

/// <summary>
/// Animation clips: what C# encodes, decodes and writes into documents. Most results are kept as hashes, for which the
/// Rust tests make the same samples, the same damage and the same edits.
/// </summary>
public sealed class HavokAnimCodec : IFixtureGenerator
{
    /// <summary>How many random cases of each kind there are. With more of them it is a longer search.</summary>
    private const int EncodedClips = 50, DecodedClips = 40, QuantizedClips = 30, DamagedCopies = 25;

    public string Crate => "sb-anim";

    public void Generate(Fixtures fixtures)
    {
        // A build that uses the application's binaries doesn't have the class registries beside it
        HavokProfile.ResourceFolder = Path.GetFullPath(Path.Join(fixtures.Directory, "../../../../../src/Havok/Havok.Core/Res"));

        fixtures.Bytes("anim_codec/transforms.bin", Transforms());
        fixtures.Json("anim_codec/encoded.json", EncodedCases.All(EncodedClips));
        var spline = SplineCases.All(DecodedClips);
        fixtures.Bytes("anim_codec/spline.bin", Files.Join(spline.Select(c => c.ToBytes())));
        fixtures.Bytes("anim_codec/spline_values.bin", Files.Join(spline.Select(c => c.Values())));
        fixtures.Json("anim_codec/layout.json", spline.Where(c => !c.BigEndian).Take(6).Select(c => c.Layout()));
        fixtures.Bytes("anim_codec/spline_damaged.bin", Files.Join(spline.Select((c, i) => c.Damaged(i, DamagedCopies))));
        fixtures.Bytes("anim_codec/spline_odd.bin", Files.Join(SplineCases.Odd().Select(c => c.WithHashes())));
        var quantized = QuantizedCases.All(QuantizedClips);
        fixtures.Bytes("anim_codec/quantized.bin", Files.Join(quantized.Select(c => c.ToBytes())));
        fixtures.Bytes("anim_codec/quantized_values.bin", Files.Join(quantized.Select(c => c.Values())));
        fixtures.Bytes("anim_codec/quantized_damaged.bin", Files.Join(quantized.Select((c, i) => c.Damaged(i, DamagedCopies))));
        Documents.Write(fixtures);
    }

    /// <summary>Two transforms and a weight, then what C# blends them to and the matrices of the first one.</summary>
    private static byte[] Transforms()
    {
        var numbers = new Numbers(1);
        var file = new Files.Writer();
        for (var i = 0; i < 200; i++)
        {
            // Zeroes of either sign and short quaternions among them
            float Value() => numbers.Next(8) == 0 ? numbers.Next(2) * -0f : numbers.Float(i % 4 == 0 ? 100 : 1);
            NewBlendableTransform New() => new()
            {
                Translation = new Vector3(Value(), Value(), Value()),
                Rotation = new Quaternion(Value(), Value(), Value(), Value()),
                Scale = new Vector3(Value(), Value(), Value())
            };
            var (a, b, weight) = (New(), New(), numbers.Float(1));
            var blend = NewBlendableTransform.Lerp(weight, a, b);
            foreach (var t in (NewBlendableTransform[])[a, b, blend]) file.Transform(t.Translation, t.Rotation, t.Scale);
            file.Float(weight);
            foreach (var matrix in (Matrix4x4[])[a.GetMatrix(), a.GetMatrixScale()])
                for (var at = 0; at < 16; at++) file.Float(matrix[at / 4, at % 4]);
        }

        return file.ToArray();
    }
}

/// <summary>Random numbers the Rust tests make as well.</summary>
internal sealed class Numbers(ulong seed)
{
    private ulong _state = seed * 0x9E3779B97F4A7C15 | 1;

    public uint Next()
    {
        _state ^= _state >> 12;
        _state ^= _state << 25;
        _state ^= _state >> 27;
        return (uint)((_state * 0x2545F4914F6CDD1D) >> 32);
    }

    public int Next(int count) => (int)(Next() % (uint)count);

    /// <summary>Between plus and minus the size.</summary>
    public float Float(float size) => ((int)(Next() >> 8) - (1 << 23)) / (float)(1 << 23) * size;

    public bool OneIn(int count) => Next(count) == 0;

    public byte[] Bytes(int count)
    {
        var bytes = new byte[count];
        for (var i = 0; i < count; i++) bytes[i] = (byte)Next();
        return bytes;
    }

    /// <summary>Changes a few bytes, cuts some off or adds some, as the Rust tests do.</summary>
    public byte[] Damage(byte[] data)
    {
        switch (Next(8))
        {
            case 0:
                return data[..Next(data.Length + 1)];
            case 1:
                return [.. data, .. Bytes(Next(64))];
        }

        data = (byte[])data.Clone();
        for (var i = Next(4); i >= 0 && data.Length > 0; i--)
        {
            // The start, where the masks and counts are, more often than the rest
            var at = Next(OneIn(2) ? data.Length : Math.Min(data.Length, 0x40));
            data[at] = OneIn(2) ? (byte)Next() : (byte)(data[at] ^ 1 << Next(8));
        }

        return data;
    }
}

internal static class Files
{
    /// <summary>The bytes of every item, each after its size.</summary>
    public static byte[] Join(IEnumerable<byte[]> items) =>
        items.SelectMany(item => BitConverter.GetBytes(item.Length).Concat(item)).ToArray();

    /// <summary>
    /// FNV-1a over 32-bit words, with the last bytes on their own. NaNs are made the same first: which one comes out of
    /// a calculation depends on the processor.
    /// </summary>
    public static uint Hash(ReadOnlySpan<byte> data)
    {
        var hash = 0x811C9DC5;
        while (data.Length >= 4)
        {
            var word = BinaryPrimitives.ReadUInt32LittleEndian(data);
            hash = (hash ^ (float.IsNaN(BitConverter.UInt32BitsToSingle(word)) ? 0x7FC00000 : word)) * 0x01000193;
            data = data[4..];
        }

        foreach (var value in data) hash = (hash ^ value) * 0x01000193;
        return hash;
    }

    /// <summary>Numbers in one string, which takes less room than a list of them.</summary>
    public static string Text(params float[] values) => string.Join(' ', values.Select(v => v.ToString("R", CultureInfo.InvariantCulture)));

    /// <summary>Little-endian values.</summary>
    public sealed class Writer
    {
        private readonly List<byte> _data = [];

        public int Length => _data.Count;

        public void Byte(int value) => _data.Add((byte)value);

        public void Int(int value) => _data.AddRange(BitConverter.GetBytes(value));

        public void Float(float value) => _data.AddRange(BitConverter.GetBytes(value));

        public void Transform(Vector3 translation, Quaternion rotation, Vector3 scale)
        {
            foreach (var v in (float[])[translation.X, translation.Y, translation.Z, rotation.X, rotation.Y, rotation.Z, rotation.W,
                         scale.X, scale.Y, scale.Z])
                Float(v);
        }

        /// <summary>After their count.</summary>
        public void Bytes(byte[] value)
        {
            Int(value.Length);
            _data.AddRange(value);
        }

        /// <summary>After their count.</summary>
        public void Ints(IReadOnlyCollection<uint> values)
        {
            Int(values.Count);
            foreach (var value in values) Int((int)value);
        }

        public byte[] ToArray() => _data.ToArray();
    }
}

#region Encoding

/// <summary>A channel's value over time, made of sums and products only, which are the same on every machine.</summary>
internal sealed record Motion(double Start, double Slope = 0, double Height = 0, double Period = 1, double Noise = 0)
{
    public double At(double frame)
    {
        // A parabola in each period, so that there is something to bend a curve for, and a sharp corner between them
        var part = frame / Period;
        part -= Math.Floor(part);
        var step = (uint)(int)(frame * 4) * 2654435761 ^ (uint)(int)(Period * 1000) * 40503;
        step ^= step >> 15;
        return Start + Slope * frame + Height * 4 * part * (1 - part) + Noise * ((step & 0xFFFF) / 32768.0 - 1);
    }

    public override string ToString() =>
        string.Join(' ', ((double[])[Start, Slope, Height, Period, Noise]).Select(v => v.ToString("R", CultureInfo.InvariantCulture)));

    public static Motion Random(Numbers numbers, double size) => numbers.Next(5) switch
    {
        0 => new Motion(numbers.Float(1) * size),
        1 => new Motion(numbers.Float(1) * size, numbers.Float(0.02f) * size),
        2 => new Motion(numbers.Float(1) * size, 0, numbers.Float(1) * size, 5 + numbers.Next(60)),
        3 => new Motion(numbers.Float(1) * size, numbers.Float(0.02f) * size, numbers.Float(1) * size, 5 + numbers.Next(60)),
        _ => new Motion(numbers.Float(1) * size, 0, numbers.Float(1) * size, 9 + numbers.Next(60), numbers.Float(0.002f) * size)
    };
}

/// <summary>Three motions for the position, four for the rotation and three for the scale.</summary>
internal sealed class MotionTrack
{
    public Motion[] Channels = [new(0), new(0), new(0), new(0), new(0), new(0), new(1), new(1), new(1), new(1)];

    /// <summary>Rotations are normalized. Every third frame has the other quaternion of the same rotation.</summary>
    public bool Rotates = true;

    public MotionTrack With(int first, params Motion[] channels)
    {
        channels.CopyTo(Channels, first);
        return this;
    }

    public HavokTransformData At(float frame)
    {
        var v = Channels.Select(c => c.At(frame)).ToArray();
        if (Rotates)
        {
            var length = Math.Sqrt(v[3] * v[3] + v[4] * v[4] + v[5] * v[5] + v[6] * v[6]);
            if ((int)frame % 3 == 2) length = -length;
            for (var i = 3; i < 7; i++) v[i] /= length;
        }

        return new HavokTransformData
        {
            Translation = new Vector3((float)v[0], (float)v[1], (float)v[2]),
            Rotation = new Quaternion((float)v[3], (float)v[4], (float)v[5], (float)v[6]),
            Scale = new Vector3((float)v[7], (float)v[8], (float)v[9])
        };
    }

    public static MotionTrack Random(Numbers numbers)
    {
        var track = new MotionTrack { Rotates = !numbers.OneIn(8) };
        for (var i = 0; i < 3; i++)
        {
            if (!numbers.OneIn(3)) track.Channels[i] = Motion.Random(numbers, numbers.OneIn(4) ? 50 : 1);
            if (numbers.OneIn(4)) track.Channels[7 + i] = Motion.Random(numbers, 2);
        }

        if (numbers.OneIn(4)) return track;
        for (var i = 3; i < 7; i++) track.Channels[i] = Motion.Random(numbers, 1);
        return track;
    }
}

/// <summary>A clip as functions of time.</summary>
internal sealed class MotionClip
{
    public int FrameCount = 30;
    public float FrameDuration = 1 / 30f;
    public MotionTrack[] Tracks = [];
    public Motion[] Floats = [];

    public HavokTransformData Transform(int track, float frame) => Tracks[track].At(frame);

    public float Float(int track, float frame) => (float)Floats[track].At(frame);

    public object Describe() => new
    {
        FrameCount, FrameDuration, Tracks = Tracks.Select(t => new { t.Rotates, Channels = t.Channels.Select(c => c.ToString()) }),
        Floats = Floats.Select(f => f.ToString())
    };

    public static object Describe(SplineEncodeSettings s) => new
    {
        s.MaxFramesPerBlock, s.PositionTolerance, s.RotationTolerance, s.ScaleTolerance, s.FloatTolerance, s.SamplesPerFrame,
        s.RotationQuantization
    };
}

internal static class EncodedCases
{
    public static List<object> All(int random)
    {
        var cases = new List<object>();
        var small = new SplineEncodeSettings { MaxFramesPerBlock = 16, SamplesPerFrame = 1 };
        var character = SplineEncodeSettings.ForCharacterClips();
        var wave = new Motion(1, 0, 0.5, 21);
        var turning = new MotionTrack().With(3, new Motion(0.1), new Motion(0, 0.01), new Motion(0.2, 0, 0.3, 17), new Motion(1));

        void Add(string name, int frames, SplineEncodeSettings settings, MotionTrack[] tracks, params Motion[] floats)
        {
            var clip = new MotionClip { FrameCount = frames, Tracks = tracks, Floats = floats };
            cases.Add(Encode(name, clip, settings));
        }

        Add("one frame", 1, new(), [new MotionTrack().With(0, wave), turning], wave);
        Add("one frame of a character", 1, character, [new MotionTrack().With(0, wave), turning], wave);
        Add("one frame, negative tolerances", 1, new() { PositionTolerance = -1, RotationTolerance = -1, FloatTolerance = -1 },
            [new MotionTrack().With(0, wave), turning], wave);
        Add("two frames", 2, new(), [new MotionTrack().With(0, wave, new Motion(5), wave), turning], wave, new Motion(3));
        Add("three frames", 3, character, [new MotionTrack().With(7, wave), turning]);
        Add("no tracks", 40, new(), []);
        Add("only floats", 40, new(), [], wave, new Motion(0), new Motion(0.5), new Motion(-1, 0.25));
        Add("nothing moves", 40, new(), [new MotionTrack(), new MotionTrack().With(0, new(1), new(0), new(-2)).With(7, new(2), new(1), new(0.5))]);
        Add("each part moves alone", 60, character,
        [
            new MotionTrack().With(1, wave), turning, new MotionTrack().With(8, wave), new MotionTrack().With(0, new(4), wave, new(0)),
            new MotionTrack().With(3, new(0.5), new(-0.5), new(0.5), new(-0.5))
        ]);
        Add("uncompressed rotations", 60, new(), [turning, new MotionTrack().With(3, new(0), new(1), new(0), new(-0.5))]);
        Add("one sample a frame", 60, new() { SamplesPerFrame = 1 }, [turning, new MotionTrack().With(0, wave, wave)], wave);
        Add("no samples a frame count as one", 20, new() { SamplesPerFrame = 0 }, [turning]);
        Add("three samples a frame", 40, new() { SamplesPerFrame = 3 }, [turning, new MotionTrack().With(0, wave)], wave);
        Add("small blocks", 100, small, [turning, new MotionTrack().With(0, wave, new(1), new(0))], wave, new(2));
        Add("a block for every step", 5, new() { MaxFramesPerBlock = 2 }, [turning, new MotionTrack().With(0, wave)], wave);
        Add("a frame more than a block", 17, small, [turning]);
        Add("a whole block", 16, small, [turning]);
        Add("far travel needs shorter blocks", 300, new() { SamplesPerFrame = 1 },
            [new MotionTrack().With(0, new Motion(0, 1), new Motion(20, 0, 5, 90))]);
        Add("farther than 16 bits can hold", 90, new() { SamplesPerFrame = 1 }, [new MotionTrack().With(0, new Motion(9000, 40, 700, 13))]);
        Add("blocks are no shorter than 16 frames", 90, new() { MaxFramesPerBlock = 20, SamplesPerFrame = 1 },
            [new MotionTrack().With(0, new Motion(9000, 40, 700, 13))]);
        Add("a jump between frames", 40, new(), [new MotionTrack().With(2, new Motion(0, 0, 3, 1.5))], new Motion(0, 0, 1, 0.75));
        Add("noise", 40, new(),
            [new MotionTrack().With(0, new Motion(0, 0, 0, 1, 0.1)).With(3, new Motion(0, 0, 0, 2, 0.1))], new Motion(0, 0, 0, 3, 1));
        Add("exact", 20, new() { PositionTolerance = 0, RotationTolerance = 0, ScaleTolerance = 0, FloatTolerance = 0, SamplesPerFrame = 1 },
            [turning, new MotionTrack().With(0, wave, new(3)).With(7, wave)], wave, new(2));
        Add("negative tolerances", 20, new() { PositionTolerance = -1, RotationTolerance = -1, FloatTolerance = -1 }, [turning], wave);
        Add("wide tolerances", 60, new() { PositionTolerance = 0.2f, RotationTolerance = 0.2f, FloatTolerance = 0.1f },
            [turning, new MotionTrack().With(0, wave)], wave);
        Add("values a tolerance from the default", 20, new() { PositionTolerance = 0.25f, ScaleTolerance = 0.25f, FloatTolerance = 0.25f },
            [new MotionTrack().With(0, new(0.25), new(-0.25), new(0.2500001)).With(7, new(1.25), new(0.75), new(1.2500001))], new Motion(0.25));
        Add("near the default only at one end", 20, new() { PositionTolerance = 0.25f, ScaleTolerance = 0.25f },
            [new MotionTrack().With(0, new(0.2, 0.01), new(-0.2, -0.01)).With(7, new(1.2, 0.01), new(0.8, -0.01))]);
        Add("no rotation as either quaternion", 20, new(),
            [new MotionTrack { Rotates = false }.With(6, new Motion(-1)), new MotionTrack { Rotates = false }.With(6, new Motion(1))]);
        Add("short quaternions", 20, new(),
        [
            new MotionTrack { Rotates = false }.With(3, new(0.1, 0.01), new(0.1), new(-0.1), new(0.2)),
            new MotionTrack { Rotates = false }.With(3, new(0.3, 0.01), new(0.3), new(-0.3), new(0.6))
        ]);
        Add("rotations of no length", 20, character,
        [
            new MotionTrack { Rotates = false }.With(3, new Motion(0), new(0), new(0), new(0)),
            new MotionTrack { Rotates = false }.With(6, new Motion(0, 0, 1, 40))
        ]);
        Add("rotations of no length, uncompressed", 20, new(),
        [
            new MotionTrack { Rotates = false }.With(3, new Motion(0), new(0), new(0), new(0)),
            new MotionTrack { Rotates = false }.With(6, new Motion(0, 0, 1, 40))
        ]);
        Add("negative zeroes", 20, new(),
            [new MotionTrack().With(0, new(-0.0), new(-0.0, 0.1), new(-0.0)).With(3, new(-0.0), new(-0.0), new(-0.0))], new Motion(-0.0));
        Add("zeroes of either sign", 20, new(), [], new Motion(-0.0, -0.0, -0.0, 1, -0.0));
        Add("not a number", 20, new(),
            [new MotionTrack().With(0, new Motion(double.NaN)).With(3, new Motion(double.NaN)), turning], new Motion(double.NaN));
        Add("not a number, then infinite", 20, character,
        [
            new MotionTrack().With(1, new Motion(0, double.PositiveInfinity)).With(4, new Motion(0, double.NegativeInfinity)), turning
        ], new Motion(0, double.PositiveInfinity));
        Add("infinite", 20, new(), [new MotionTrack().With(1, new Motion(1e300)).With(7, new Motion(-1e300)), turning], new Motion(1e300));
        Add("enormous", 20, new(), [new MotionTrack().With(1, new Motion(1e30, 1e29)).With(7, new Motion(-1e38, 1e37))], new Motion(3e38, -3e37));

        // Every sample is near the mean and the mean near no rotation, but the last samples aren't near no rotation
        Add("near no rotation only on average", 20, new() { RotationTolerance = 0.1f }, [new MotionTrack().With(5, new Motion(0, 0.008))]);
        cases.Add(Encode("no time between frames", new MotionClip { FrameDuration = 0, Tracks = [turning] }, new()));

        // At a ratio of exactly 1 the clip is good enough. Between the frames nothing can follow it.
        Add("an error of exactly the tolerance", 50, new() { FloatTolerance = 3f / 8192 }, [], new Motion(0, 1, 5, 1));
        Add("two frames, exact", 2, new() { PositionTolerance = 0, FloatTolerance = 0, SamplesPerFrame = 1 }, [new MotionTrack().With(0, wave)], wave);
        Add("turning from no rotation, exact", 20, new() { RotationTolerance = 0, SamplesPerFrame = 1 }, [new MotionTrack().With(5, new Motion(0, 0.01))]);
        Add("a tolerance that isn't a number", 20, new() { PositionTolerance = float.NaN, FloatTolerance = float.NaN }, [new MotionTrack().With(0, wave)], wave);
        Add("quaternions of about half the length", 20, new(),
        [
            new MotionTrack { Rotates = false }.With(3, new(0.25, 0.001), new(0.25), new(-0.25), new(0.15)),
            new MotionTrack { Rotates = false }.With(3, new(0.3, 0.001), new(0.3), new(-0.3), new(0.05))
        ]);
        Add("rotations of no length, wide tolerance", 20, new() { RotationTolerance = 2 },
            [new MotionTrack { Rotates = false }.With(3, new Motion(0), new(0), new(0), new(0))]);
        Add("rotations of hardly any length", 20, character,
        [
            new MotionTrack { Rotates = false }.With(5, new Motion(0, 1e-12), new Motion(5e-12)),
            new MotionTrack { Rotates = false }.With(5, new Motion(0, 1e-14), new Motion(5e-13))
        ]);
        Add("rotations with two largest components", 20, character,
            [new MotionTrack().With(3, new Motion(1), new Motion(-1), new Motion(0), new Motion(0)), new MotionTrack().With(3, new Motion(-1))]);
        Add("a rotation that is still but finer than it is stored", 20, new() { RotationQuantization = SplineCompressedEncoder.ThreeComp40 },
            [new MotionTrack().With(3, new(0.1), new(0.2), new(0.3), new(0.4))]);
        Add("far travel needs blocks of a middle size", 200, new() { PositionTolerance = 0.001f, SamplesPerFrame = 1 },
            [new MotionTrack().With(0, new Motion(0, 1, 30, 11))]);
        cases.Add(Encode("time that goes back", new MotionClip { FrameDuration = -1, Tracks = [turning] }, new()));

        for (var i = 0; i < random; i++)
        {
            var numbers = new Numbers((ulong)i + 1000);
            var settings = numbers.OneIn(2) ? SplineEncodeSettings.ForCharacterClips() : new SplineEncodeSettings();
            settings.SamplesPerFrame = 1 + numbers.Next(2);
            if (numbers.OneIn(3)) settings.MaxFramesPerBlock = 2 + numbers.Next(64);
            if (numbers.OneIn(3)) settings.RotationQuantization = SplineCompressedEncoder.ThreeComp40;
            if (numbers.OneIn(4)) settings.PositionTolerance = MathF.Abs(numbers.Float(0.05f));
            if (numbers.OneIn(4)) settings.RotationTolerance = MathF.Abs(numbers.Float(0.02f));
            cases.Add(Encode($"random {i}", new MotionClip
            {
                FrameCount = 1 + numbers.Next(numbers.OneIn(4) ? 300 : 60),
                FrameDuration = numbers.OneIn(2) ? 1 / 30f : 1 / 60f,
                Tracks = Enumerable.Range(0, numbers.Next(4)).Select(_ => MotionTrack.Random(numbers)).ToArray(),
                Floats = Enumerable.Range(0, numbers.Next(3)).Select(_ => Motion.Random(numbers, 1)).ToArray()
            }, settings));
        }

        return cases;
    }

    private static object Encode(string name, MotionClip clip, SplineEncodeSettings settings)
    {
        var c = SplineCompressedEncoder.Encode(clip.FrameCount, clip.Tracks.Length, clip.Floats.Length, clip.Transform, clip.Float,
            clip.FrameDuration, settings);
        return new
        {
            Name = name, Clip = clip.Describe(), Settings = MotionClip.Describe(settings),
            Result = new
            {
                c.TransformTrackCount, c.FloatTrackCount, c.FrameCount, c.BlockCount, c.MaxFramesPerBlock, c.MaskAndQuantizationSize, c.Duration,
                c.FrameDuration, c.BlockDuration, c.BlockInverseDuration, c.MissedGroups, c.WorstErrorRatio, DataSize = c.Data.Length,
                Data = Files.Hash(c.Data), BlockOffsets = string.Join(' ', c.BlockOffsets), FloatBlockOffsets = string.Join(' ', c.FloatBlockOffsets)
            }
        };
    }
}

#endregion

#region Decoding

/// <summary>A spline compressed clip and the times it is looked at.</summary>
internal sealed record SplineCase
{
    public bool BigEndian;
    public int TrackCount, FloatCount, BlockCount;
    public byte[] Data = [];
    public uint[] BlockOffsets = [], FloatBlockOffsets = [];
    public float[] Times = [];
    public List<Block> Blocks = [];

    public byte[] ToBytes()
    {
        var file = new Files.Writer();
        file.Byte(BigEndian ? 1 : 0);
        foreach (var count in (int[])[TrackCount, FloatCount, BlockCount]) file.Int(count);
        file.Bytes(Data);
        file.Ints(BlockOffsets);
        file.Ints(FloatBlockOffsets);
        file.Int(Times.Length);
        foreach (var time in Times) file.Float(time);
        return file.ToArray();
    }

    /// <summary>
    /// Every track of every block at every time, then every float track, with 1 or 0 before each float for whether it
    /// has a value. Empty if the clip can't be read.
    /// </summary>
    public byte[] Values()
    {
        List<SplineCompressedAnimation.TransformTrack[]> blocks;
        List<SplineCompressedAnimation.FloatTrack[]> floats;
        try
        {
            blocks = SplineCompressedAnimation.ReadSplineCompressedAnimByteBlock(BigEndian, Data, TrackCount, BlockCount, BlockOffsets, FloatCount);
            floats = SplineCompressedAnimation.ReadSplineCompressedFloatBlocks(BigEndian, Data, TrackCount, FloatCount, BlockOffsets, FloatBlockOffsets);
        }
        catch (Exception)
        {
            return [];
        }

        // Something, so that a clip without tracks isn't taken for one that can't be read
        var file = new Files.Writer();
        file.Int(blocks.Count);
        foreach (var track in blocks.SelectMany(b => b))
        foreach (var time in Times)
        {
            file.Transform(Vector(track.SplinePosition, track.StaticPosition, 0, time), Rotation(track, time),
                Vector(track.SplineScale, track.StaticScale, 1, time));
        }

        foreach (var track in floats.SelectMany(b => b))
        foreach (var time in Times)
        {
            var value = track.Spline is { } spline ? Channel(spline, spline.ChannelX, time, spline.GetValueX) : track.GetValue(time);
            file.Int(value == null ? 0 : 1);
            file.Float(value ?? 0);
        }

        return file.ToArray();
    }

    private static Vector3 Vector(SplineCompressedAnimation.SplineTrackVector3 spline, Vector3 value, float left, float time) =>
        spline == null
            ? value
            : new Vector3(Channel(spline, spline.ChannelX, time, spline.GetValueX) ?? left,
                Channel(spline, spline.ChannelY, time, spline.GetValueY) ?? left, Channel(spline, spline.ChannelZ, time, spline.GetValueZ) ?? left);

    /// <summary>NaN where C# fails or would never return.</summary>
    private static float? Channel(SplineCompressedAnimation.SplineTrackVector3 spline, SplineCompressedAnimation.SplineChannel<float> channel,
        float time, Func<float, float?> value)
    {
        if (channel is { Values.Count: not 1 } && NeverReturns(spline.Degree, time, channel.Values.Count, spline.Knots)) return float.NaN;
        try
        {
            return value(time);
        }
        catch (Exception)
        {
            return float.NaN;
        }
    }

    private static Quaternion Rotation(SplineCompressedAnimation.TransformTrack track, float time)
    {
        if (track.SplineRotation is not { } spline) return track.StaticRotation;
        var none = new Quaternion(float.NaN, float.NaN, float.NaN, float.NaN);
        if (NeverReturns(spline.Degree, time, spline.Channel.Values.Count, spline.Knots)) return none;
        try
        {
            return spline.GetValue(time);
        }
        catch (Exception)
        {
            return none;
        }
    }

    /// <summary>Whether the search for a knot stands still, which it does if the knots aren't in order.</summary>
    private static bool NeverReturns(int degree, float time, int count, List<byte> knots)
    {
        if (count >= knots.Count || time >= knots[count]) return false;
        for (var (low, high) = (degree, count);;)
        {
            var middle = (low + high) / 2;
            if (middle >= knots.Count) return false;
            var before = time < knots[middle];
            if (!before && (middle + 1 >= knots.Count || !(time >= knots[middle + 1]))) return false;
            var next = before ? (low, middle) : (middle, high);
            if (next == (low, high)) return true;
            (low, high) = next;
        }
    }

    /// <summary>The blocks as the layout gives them.</summary>
    public object Layout() => Read(Data, TrackCount, FloatCount, BlockOffsets, FloatBlockOffsets).Select(b => new
    {
        Transforms = b.Transforms.Select(t => new { Position = Group(t.Position), Rotation = Group(t.Rotation), Scale = Group(t.Scale) }),
        Floats = b.Floats.Select(f => new { f.Mask, StaticValue = f.Static, Spline = f.Spline == null ? null : Group(f.Spline) })
    });

    private static object Group(ScalarGroup g) => new
    {
        g.Flags, g.Bits16, g.Degree, Knots = Convert.ToHexString(g.Knots), StaticValues = Files.Text(g.Static), Min = Files.Text(g.Min), Max = Files.Text(g.Max),
        Values = string.Join(' ', g.Values.Cast<ushort>())
    };

    private static object Group(RotationGroup g) =>
        new { g.Flags, g.Quantization, g.Degree, Knots = Convert.ToHexString(g.Knots), Points = Convert.ToHexString(g.Points.SelectMany(p => p).ToArray()) };

    /// <summary>The hashes of each damaged copy.</summary>
    public byte[] Damaged(int number, int copies)
    {
        var file = new Files.Writer();
        for (var copy = 0; copy < copies; copy++)
        {
            var numbers = new Numbers((ulong)(number * 1000 + copy + 1));
            var damaged = this with { Data = numbers.Damage(Data), Times = [0, 0.5f, 1, 6.25f, 300, float.NaN] };
            if (numbers.OneIn(8)) damaged.TrackCount += numbers.Next(5) - 2;
            if (numbers.OneIn(8)) damaged.FloatCount += numbers.Next(5) - 2;
            if (numbers.OneIn(8)) damaged.BlockCount += numbers.Next(5) - 2;
            // Small ones, and those that are negative as an int
            uint Offset(uint offset) => numbers.Next(3) switch { 0 => numbers.Next() >> numbers.Next(32), 1 => 0u - numbers.Next() % 64, _ => offset };
            if (numbers.OneIn(8)) damaged.BlockOffsets = damaged.BlockOffsets.Select(Offset).ToArray();
            if (numbers.OneIn(8)) damaged.FloatBlockOffsets = damaged.FloatBlockOffsets.Select(Offset).ToArray();
            damaged.Hashes(file);
        }

        return file.ToArray();
    }

    /// <summary>
    /// Two hashes, or 0 if C# fails: of the values, and of the data once the layout has read it and written it again.
    /// </summary>
    private void Hashes(Files.Writer file)
    {
        var values = Values();
        file.Int(values.Length == 0 ? 0 : (int)Files.Hash(values));
        try
        {
            file.Int((int)Files.Hash(Write(Read(Data, TrackCount, FloatCount, BlockOffsets, FloatBlockOffsets)).Data));
        }
        catch (Exception)
        {
            file.Int(0);
        }
    }

    /// <summary>The clip, then its hashes.</summary>
    public byte[] WithHashes()
    {
        var file = new Files.Writer();
        Hashes(file);
        return [.. ToBytes(), .. file.ToArray()];
    }
}

/// <summary>Blocks of random content, for what the encoder never writes.</summary>
internal static class SplineCases
{
    public static List<SplineCase> All(int count) => Enumerable.Range(0, count).Select(i => New(new Numbers((ulong)i + 1), i % 3 == 2)).ToList();

    /// <summary>Clips with one odd thing each, which random damage rarely hits.</summary>
    public static List<SplineCase> Odd()
    {
        const int position = 1, rotation = 2;
        // One transform track of one block with a spline in one place
        SplineCase Spline(int part, int quantization, int items, int degree, byte[] knots, int size)
        {
            var file = new Files.Writer();
            for (var i = 0; i < 4; i++) file.Byte(i == 0 ? quantization : i == part ? 0x10 : 0);
            foreach (var value in (byte[])[(byte)items, (byte)(items >> 8), (byte)degree, .. knots]) file.Byte(value);
            for (var i = 0; i < size; i++) file.Byte(i % 5 * 9 + 1);
            while (file.Length % 16 != 0) file.Byte(0);
            return new SplineCase { TrackCount = 1, BlockCount = 1, Data = file.ToArray(), BlockOffsets = [0], FloatBlockOffsets = [0] };
        }

        // Float tracks alone. The first mask is that of a static value, and also the lowest byte of the first float.
        SplineCase Floats(uint[] blocks, uint[] floats, int tracks = 0) => new()
        {
            TrackCount = tracks, FloatCount = 1, Data = [1, 2, 3, 0x40, .. Enumerable.Range(0, 28).Select(i => (byte)(i % 4 == 0 ? 1 : i))],
            BlockOffsets = blocks, FloatBlockOffsets = floats
        };

        byte[] ends = [0, 0, 0, 0, 0, 0, 9, 9, 9, 9, 9, 9];
        List<SplineCase> cases =
        [
            // Fewer than no control points
            Spline(position, 1, -2, 0, [], 40), Spline(rotation, 5 << 2, -2, 0, [], 40), Spline(position, 1, -2, 3, [0, 0, 9], 40),
            // Degrees that no clip has
            Spline(position, 1, 5, 5, ends, 60), Spline(rotation, 5 << 2, 5, 5, ends, 120), Spline(position, 1, 5, 4, ends[..11], 60),
            // Rotations that the layout knows and the decoder doesn't: THREECOMP24 and STRAIGHT16
            Spline(rotation, 3 << 2, 1, 1, [0, 0, 9, 9], 6), Spline(rotation, 4 << 2, 0, 1, [0, 0, 9], 2), Spline(rotation, 4 << 2, 1, 1, [0, 0, 9, 9], 4),
            // A negative number of float tracks counts as none
            Spline(position, 1, 1, 1, [0, 0, 9, 9], 40) with { FloatCount = -5 },
            // Positions are 32-bit, and padded in different ways before they are
            Floats([0], [uint.MaxValue]), Floats([0], [uint.MaxValue - 4]), Floats([0], [uint.MaxValue - 7]), Floats([16], [int.MaxValue]),
            Floats([uint.MaxValue - 7], [8], 2), Floats([uint.MaxValue - 7], [7], 2),
            // Fewer float offsets than blocks
            Floats([0, 16], [4]), Floats([0, 16], []),
            // More offsets than blocks, which are then not looked at
            Spline(position, 1, 1, 1, [0, 0, 9, 9], 40) with { BlockOffsets = [16, 16] }
        ];
        return cases.Select(c => c with { Times = [0, 0.5f, 4, 9, 300, float.NaN] }).ToList();
    }

    private static SplineCase New(Numbers numbers, bool bigEndian)
    {
        var last = 1 + numbers.Next(numbers.OneIn(4) ? 255 : 20);
        var (tracks, floats) = (numbers.Next(4), numbers.Next(3));
        var blocks = Enumerable.Range(0, 1 + numbers.Next(3)).Select(_ => new Block
        {
            Transforms = Enumerable.Range(0, tracks).Select(_ => new TransformTrack
            {
                Position = Scalars(numbers, last, (byte)(numbers.Next() & 0x77)), Rotation = Rotations(numbers, last),
                Scale = Scalars(numbers, last, numbers.OneIn(2) ? (byte)0 : (byte)(numbers.Next() & 0x77))
            }).ToArray(),
            Floats = Enumerable.Range(0, floats).Select(_ => Float(numbers, last)).ToArray()
        }).ToList();

        var written = Write(blocks);
        var swapped = BlockWriter.Write(blocks, false);
        if (!swapped.AsSpan().SequenceEqual(written.Data)) throw new InvalidDataException("The generator writes blocks differently.");
        var times = new List<float> { 0, last, last / 2f, last / 3f, 0.1f, last - 0.25f, last + 3, -0.5f, float.NaN };
        times.AddRange(Enumerable.Range(0, 5).Select(_ => (float)numbers.Next(last + 1)));
        times.AddRange(Enumerable.Range(0, 5).Select(_ => MathF.Abs(numbers.Float(last))));
        return new SplineCase
        {
            BigEndian = bigEndian, TrackCount = tracks, FloatCount = floats, BlockCount = blocks.Count, Blocks = blocks,
            Data = bigEndian ? BlockWriter.Write(blocks, true) : written.Data, BlockOffsets = written.BlockOffsets,
            FloatBlockOffsets = written.FloatBlockOffsets, Times = times.ToArray()
        };
    }

    private static (byte Degree, byte[] Knots, int Count) Knots(Numbers numbers, int last)
    {
        var degree = numbers.OneIn(8) ? 0 : 1 + numbers.Next(4);
        var count = degree + 1 + numbers.Next(8);
        // The inner ones in order, some of them more than once
        var inner = Enumerable.Range(0, count - degree - 1).Select(_ => (byte)numbers.Next(last + 1)).Order();
        return ((byte)degree, [.. new byte[degree + 1], .. inner, .. Enumerable.Repeat((byte)last, degree + 1)], count);
    }

    private static ScalarGroup Scalars(Numbers numbers, int last, byte flags)
    {
        var group = new ScalarGroup { Flags = flags, Bits16 = numbers.OneIn(2) };
        if (group.IsSpline)
        {
            (group.Degree, group.Knots, var count) = Knots(numbers, last);
            group.Values = new ushort[count, 3];
            for (var i = 0; i < count; i++)
            for (var c = 0; c < 3; c++)
                if (group.HasSpline(c)) group.Values[i, c] = (ushort)numbers.Next(group.Bits16 ? 0x10000 : 0x100);
        }

        for (var c = 0; c < 3; c++)
        {
            if (group.HasSpline(c)) (group.Min[c], group.Max[c]) = (numbers.Float(50), numbers.Float(50));
            else if (group.HasStatic(c)) group.Static[c] = numbers.Float(50);
        }

        return group;
    }

    private static RotationGroup Rotations(Numbers numbers, int last)
    {
        var group = new RotationGroup { Quantization = numbers.Next(4) switch { 3 => 5, var q => q } };
        var count = 1;
        switch (numbers.Next(4))
        {
            case 0:
                return group;
            case 1:
                group.Flags = (byte)(1 + numbers.Next(15));
                break;
            default:
                group.Flags = (byte)(numbers.Next() | 0x10u << numbers.Next(4));
                (group.Degree, group.Knots, count) = Knots(numbers, last);
                break;
        }

        for (var i = 0; i < count; i++)
        {
            group.Points.Add(group.Quantization == 5
                ? Enumerable.Range(0, 4).SelectMany(_ => BitConverter.GetBytes(numbers.Float(1))).ToArray()
                : numbers.Bytes(RotationSize(group.Quantization)));
        }

        return group;
    }

    private static FloatTrack Float(Numbers numbers, int last)
    {
        switch (numbers.Next(4))
        {
            case 0:
                return new FloatTrack { Mask = (byte)(numbers.Next(2) * 2) };
            case 1:
                return new FloatTrack { Mask = 0x03, Static = numbers.Float(2) };
            default:
                var spline = Scalars(numbers, last, SplineX);
                return new FloatTrack { Mask = (byte)(FloatSpline | (spline.Bits16 ? FloatBits16 : 0)), Spline = spline };
        }
    }
}

/// <summary>Writes blocks in either byte order. C# only writes little-endian ones.</summary>
internal sealed class BlockWriter
{
    private readonly List<byte> _data = [];
    private bool _bigEndian;

    public static byte[] Write(List<Block> blocks, bool bigEndian)
    {
        var writer = new BlockWriter { _bigEndian = bigEndian };
        foreach (var block in blocks) writer.Write(block);
        writer.Align(16);
        return writer._data.ToArray();
    }

    private void Align(int alignment)
    {
        while (_data.Count % alignment != 0) _data.Add(0);
    }

    private void Value(byte[] littleEndian) => _data.AddRange(_bigEndian ? littleEndian.Reverse() : littleEndian);

    private void Write(Block block)
    {
        Align(16);
        foreach (var t in block.Transforms) _data.AddRange([t.QuantizationByte, t.Position.Flags, t.Rotation.Flags, t.Scale.Flags]);
        _data.AddRange(block.Floats.Select(f => f.Mask));
        Align(4);
        foreach (var t in block.Transforms)
        {
            Write(t.Position, 3);
            Align(4);
            Write(t.Rotation);
            Align(4);
            Write(t.Scale, 3);
            Align(4);
        }

        foreach (var f in block.Floats)
        {
            Align(4);
            if (f.Spline != null) Write(f.Spline, 1);
            else if ((f.Mask & FloatStatic) != 0) Value(BitConverter.GetBytes(f.Static));
        }
    }

    private void Knots(int count, byte degree, byte[] knots)
    {
        Value(BitConverter.GetBytes((short)(count - 1)));
        _data.Add(degree);
        _data.AddRange(knots);
    }

    private void Write(ScalarGroup group, int components)
    {
        if (group.IsSpline)
        {
            Knots(group.ControlPointCount, group.Degree, group.Knots);
            Align(4);
        }

        for (var c = 0; c < components; c++)
        {
            if (group.HasSpline(c))
            {
                Value(BitConverter.GetBytes(group.Min[c]));
                Value(BitConverter.GetBytes(group.Max[c]));
            }
            else if (group.HasStatic(c))
            {
                Value(BitConverter.GetBytes(group.Static[c]));
            }
        }

        for (var i = 0; group.IsSpline && i < group.ControlPointCount; i++)
        for (var c = 0; c < components; c++)
        {
            if (group.HasSpline(c)) Value(group.Bits16 ? BitConverter.GetBytes(group.Values[i, c]) : [(byte)group.Values[i, c]]);
        }
    }

    private void Write(RotationGroup group)
    {
        if (!group.IsSpline && !group.IsStatic) return;
        if (group.IsSpline) Knots(group.Points.Count, group.Degree, group.Knots);
        Align(RotationAlign(group.Quantization));
        // THREECOMP40 is bytes in either order, the others are values of 4 or 2 bytes
        var size = group.Quantization switch { 1 => 1, 2 => 2, _ => 4 };
        foreach (var value in group.Points.SelectMany(p => p.Chunk(size))) Value(value);
    }
}

#endregion

#region Quantized clips

/// <summary>A clip of Havok 5.x, or the data of an hkaQuantizedAnimation.</summary>
internal sealed record QuantizedCase
{
    public HavokQuantizedLayout Des;
    public byte[] Data = [];

    /// <summary>The fields of the layout, in the order of the Rust struct.</summary>
    private static int[] Fields(HavokQuantizedLayout l) =>
    [
        l.TransformTracks, l.Poses, l.BlockSize, l.Preserved, l.DynamicCount, l.OffsetIdx, l.ScaleIdx, l.BitWidthIdx, l.StaticMaskIdx,
        l.StaticDofsIdx, l.QuantizedDataIdx, l.BlockIndexIdx, l.BlockIndexSize
    ];

    public byte[] ToBytes()
    {
        var file = new Files.Writer();
        file.Byte(Des == null ? 0 : Des.Codec == HavokQuantizedCodec.Delta ? 1 : 2);
        if (Des != null) foreach (var field in Fields(Des)) file.Int(field);
        file.Bytes(Data);
        return file.ToArray();
    }

    /// <summary>The reference pose of the tests: something else for each track.</summary>
    private static HavokQsTransform Reference(int track) =>
        new(new Vector3(track, 0.5f, -1), new Quaternion(0.5f, 0.5f, -0.5f, 0.5f), new Vector3(1, 2, track));

    /// <summary>The poses, then the floats. Empty if the clip can't be decoded.</summary>
    private byte[] Decode()
    {
        try
        {
            var file = new Files.Writer();
            var (poses, floats) = Des == null
                ? HavokQuantizedAnimation2014Codec.Decode(Data, Reference)
                : (HavokQuantizedAnimationCodec.Decode(Des), []);
            file.Int(poses.Length);
            foreach (var pose in poses) file.Transform(pose.Translation, pose.Rotation, pose.Scale);
            foreach (var value in floats) file.Float(value);
            return file.ToArray();
        }
        catch (Exception)
        {
            return [];
        }
    }

    public byte[] Values()
    {
        var values = Decode();
        if (values.Length == 0) throw new InvalidDataException("C# can't decode a clip of the generator.");
        // The first poses as they are, so that a difference shows what it is, and the rest as a hash
        return [.. BitConverter.GetBytes(Files.Hash(values)), .. values.Take(4 + 40 * 8)];
    }

    /// <summary>The hashes of what damaged copies give, or 0 if they can't be decoded.</summary>
    public byte[] Damaged(int number, int copies)
    {
        var file = new Files.Writer();
        for (var copy = 0; copy < copies; copy++)
        {
            var numbers = new Numbers((ulong)(number * 1000 + copy + 1));
            var damaged = new QuantizedCase { Data = numbers.Damage(Data) };
            if (Des != null)
            {
                var fields = Fields(Des);
                if (numbers.OneIn(3)) fields[numbers.Next(fields.Length)] += numbers.Next(9) - 4;
                damaged.Des = Layout(Des.Codec, fields, damaged.Data);
            }

            var values = damaged.Decode();
            file.Int(values.Length == 0 ? 0 : (int)Files.Hash(values));
        }

        return file.ToArray();
    }

    public static HavokQuantizedLayout Layout(HavokQuantizedCodec codec, int[] f, byte[] data) => new()
    {
        Codec = codec, TransformTracks = f[0], Poses = f[1], BlockSize = f[2], Preserved = (byte)f[3], DynamicCount = f[4], OffsetIdx = f[5],
        ScaleIdx = f[6], BitWidthIdx = f[7], StaticMaskIdx = f[8], StaticDofsIdx = f[9], QuantizedDataIdx = f[10], BlockIndexIdx = f[11],
        BlockIndexSize = f[12], Data = data
    };
}

internal static class QuantizedCases
{
    public static List<QuantizedCase> All(int count) =>
    [
        .. Enumerable.Range(0, count).Select(i =>
        {
            var numbers = new Numbers((ulong)i + 1);
            return i % 3 == 0 ? Hk2014(numbers) : Des(numbers, i % 3 == 1 ? HavokQuantizedCodec.Delta : HavokQuantizedCodec.Wavelet);
        }),
        ShortRotationsDes(), ShortRotationsHk2014()
    ];

    /// <summary>One frame of static rotations. A squared length of up to 1e-12 counts as no rotation.</summary>
    private static QuantizedCase ShortRotationsDes()
    {
        Quaternion[] rotations = [new(0, 9e-7f, 0, 0), new(0, 2e-6f, 0, 0), new(0, 0, 0.001f, 0.002f), new(0.6f, 0, 0, 2.00009f), new(0.6f, 0, 0, 2.00011f)];
        var file = new Files.Writer();
        // The position and the scale are left out
        foreach (var _ in rotations) { file.Byte(2 | 1 << 2 | 2 << 4); file.Byte(0); }
        var values = file.Length;
        foreach (var q in rotations) { file.Float(q.X); file.Float(q.Y); file.Float(q.Z); file.Float(q.W); }
        var data = file.ToArray();
        int[] fields = [rotations.Length, 1, 1, 1, 0, 0, 0, 0, 0, values, 0, 0, 0];
        return new QuantizedCase { Des = QuantizedCase.Layout(HavokQuantizedCodec.Delta, fields, data), Data = data };
    }

    /// <summary>One frame of rotations taken apart into scalars. Those near a length of 0 or 1 are kept as they are.</summary>
    private static QuantizedCase ShortRotationsHk2014()
    {
        float[] lengths = [5e-7f, 5e-6f, 0.5f, 1.00005f, 1.0005f, 0.99995f, 0.9995f];
        var file = new Files.Writer();
        void Short(int value) { file.Byte(value); file.Byte(value >> 8); }
        var indices = 0x28;
        var values = indices + lengths.Length * 8;
        var end = values + lengths.Length * 16;
        int[] header = [end, lengths.Length, 0, 1, 0, 0, lengths.Length * 4, 0, 0, 0, 0, 0, 0, 0, 0, indices, values, values, end, end];
        foreach (var value in header) Short(value);
        for (var i = 0; i < lengths.Length * 4; i++) Short(i / 4 * 12 + 4 + i % 4);
        foreach (var length in lengths) { file.Float(length * 0.6f); file.Float(0); file.Float(0); file.Float(length * 0.8f); }
        return new QuantizedCase { Data = file.ToArray() };
    }

    public static QuantizedCase Des(Numbers numbers, HavokQuantizedCodec codec)
    {
        var (tracks, poses) = (1 + numbers.Next(3), 1 + numbers.Next(40));
        var blockSize = codec == HavokQuantizedCodec.Wavelet ? 1 << numbers.Next(7) : 1 + numbers.Next(50);
        // Some block sizes that aren't a power of 2 or don't fill the 64 bits of a header
        if (numbers.OneIn(6)) blockSize = 1 + numbers.Next(90);
        var preserved = numbers.Next(4);

        var file = new Files.Writer();
        var masks = Enumerable.Range(0, tracks).Select(_ => numbers.Next() & 0xFFFF).ToArray();
        // How many static and dynamic values the masks ask for
        var (statics, dynamics) = (0, 0);
        foreach (var mask in masks)
        {
            foreach (var (kind, bits) in ((uint, int[])[])[(mask & 3, [8, 7, 6]), (mask >> 2 & 3, [12, 11, 10, 9]), (mask >> 4 & 3, [15, 14, 13])])
            {
                var moving = kind == 0 ? bits.Count(bit => (mask >> bit & 1) != 0) : 0;
                dynamics += moving;
                if (kind < 2) statics += bits.Length - moving;
            }
        }

        // Sometimes one value too few, which leaves its component as it is without one
        if (dynamics > 0 && numbers.OneIn(5)) dynamics--;
        var maskIdx = file.Length;
        foreach (var mask in masks) { file.Byte((int)mask); file.Byte((int)mask >> 8); }
        var staticIdx = file.Length;
        // 2 and -2 stand for a w that is left out
        for (var i = 0; i < statics; i++) file.Float(numbers.Next(4) switch { 0 => 2, 1 => -2, _ => numbers.Float(1) });
        var offsetIdx = file.Length;
        for (var i = 0; i < dynamics; i++) file.Float(numbers.Float(1));
        var scaleIdx = file.Length;
        for (var i = 0; i < dynamics; i++) file.Float(numbers.Float(1));
        var widthIdx = file.Length;
        var widths = Enumerable.Range(0, dynamics).Select(_ => numbers.OneIn(8) ? numbers.Next(70) : 1 + numbers.Next(16)).ToArray();
        foreach (var width in widths) file.Byte(width);

        var blocks = (poses + blockSize - 1) / blockSize;
        var indexIdx = file.Length;
        var quantizedIdx = indexIdx;
        if (codec == HavokQuantizedCodec.Delta)
        {
            for (var i = 0; i < blocks * dynamics; i++)
            {
                for (var k = 0; k < preserved; k++) file.Float(numbers.Float(1));
                foreach (var value in numbers.Bytes((blockSize * widths[i % dynamics] + 7) / 8)) file.Byte(value);
            }
        }
        else
        {
            // More than a block can need, so that the blocks can start anywhere
            var size = widths.Sum(width => (blockSize + 7) / 8 + (blockSize * width + 7) / 8);
            quantizedIdx += blocks * 4;
            for (var i = 0; i < blocks; i++) file.Int(numbers.Next(30));
            foreach (var value in numbers.Bytes(size + 30)) file.Byte(value);
        }

        var data = file.ToArray();
        int[] fields = [tracks, poses, blockSize, preserved, dynamics, offsetIdx, scaleIdx, widthIdx, maskIdx, staticIdx, quantizedIdx, indexIdx, blocks];
        return new QuantizedCase { Des = QuantizedCase.Layout(codec, fields, data), Data = data };
    }

    public static QuantizedCase Hk2014(Numbers numbers)
    {
        var (tracks, floats, frames) = (1 + numbers.Next(3), numbers.Next(3), 1 + numbers.Next(20));
        var (statics, dynamics) = (new[] { numbers.Next(4), numbers.Next(2), numbers.Next(2) }, new[] { numbers.Next(6), numbers.Next(3), numbers.Next(3) });
        var file = new Files.Writer();
        void Short(int value) { file.Byte(value); file.Byte(value >> 8); }
        void Align() { while (file.Length % 16 != 0) file.Byte(0); }
        void Values(int count) { for (var i = 0; i < count; i++) file.Float(numbers.Float(2)); }
        // Sometimes the first track's rotation is taken apart into scalars, all of them 0
        var zero = numbers.OneIn(3);
        if (zero) statics[0] = 4;
        void Indices(int[] counts)
        {
            for (var i = 0; i < counts[0]; i++) Short(zero && counts == statics ? 4 + i : numbers.Next(tracks * 12));
            for (var i = 0; i < counts[1]; i++) Short(numbers.Next(tracks) * 3 + (numbers.OneIn(8) ? 0 : 1));
            for (var i = 0; i < counts[2]; i++) Short(numbers.Next(floats + 1));
        }

        var ends = new List<int>();
        for (var i = 0; i < 0x28; i++) file.Byte(0);
        for (var i = 0; i < tracks + tracks % 2; i++) file.Byte(0xFF);
        ends.Add(file.Length);
        Indices(statics);
        ends.Add(file.Length);
        Indices(dynamics);
        Align();
        ends.Add(file.Length);
        for (var i = 0; i < statics[0]; i++) file.Float(zero ? 0 : numbers.Float(2));
        foreach (var value in numbers.Bytes(statics[1] * 6)) file.Byte(value);
        Values(statics[2]);
        Align();
        for (var section = 0; section < 2; section++)
        {
            ends.Add(file.Length);
            Values(dynamics[0]);
            Align();
            Values(dynamics[2]);
            Align();
        }

        var start = file.Length;
        var stride = (dynamics[0] * 2 + dynamics[1] * 6 + dynamics[2] * 2 + 15) / 16 * 16;
        foreach (var value in numbers.Bytes(frames * stride)) file.Byte(value);
        var data = file.ToArray();
        int[] header =
        [
            start, tracks, floats, frames, 0, 0x3F80, statics[0], statics[1], 0, statics[2], dynamics[0], dynamics[1], 0, dynamics[2], stride, .. ends
        ];
        for (var i = 0; i < header.Length; i++) BinaryPrimitives.WriteUInt16LittleEndian(data.AsSpan(i * 2), (ushort)header[i]);
        return new QuantizedCase { Data = data };
    }
}

#endregion

#region Documents

/// <summary>A file of each game, what its views say, and what it becomes when its clips are edited.</summary>
internal static class Documents
{
    private static readonly (string Name, HavokProfile Profile)[] Profiles =
    [
        ("des", HavokProfile.DES), ("des_51", HavokProfile.DES_51), ("ds1", HavokProfile.DS1), ("ds2", HavokProfile.DS2),
        ("ds3", HavokProfile.DS3), ("bb", HavokProfile.BB), ("ds1r", HavokProfile.DS1R), ("sdt", HavokProfile.SDT),
        ("er", HavokProfile.ER), ("nr", HavokProfile.NR), ("db_nt", HavokProfile.DB_NT), ("ac6", HavokProfile.AC6)
    ];

    /// <summary>The games for which there is a second file, one for each kind of SDK that can be edited.</summary>
    private static readonly string[] WithSharedParts = ["des", "ds3", "ds1r", "sdt", "er", "ac6"];

    public static void Write(Fixtures fixtures)
    {
        var motion = new MotionClip
        {
            Tracks =
            [
                new MotionTrack().With(0, new Motion(1, 0.1), new Motion(2), new Motion(0)),
                new MotionTrack().With(3, new Motion(0.1), new Motion(0, 0.01), new Motion(0.2, 0, 0.3, 17), new Motion(1)),
                new MotionTrack()
            ],
            Floats = [new Motion(0.75, 0, 0.1, 11)]
        };

        object Add(string name, HavokProfile profile, byte[] data, Action<DocumentEdits> edits, HavokCompendium compendium = null)
        {
            fixtures.Bytes($"anim_codec/{name}.hkx", data);
            var results = new DocumentEdits(data, profile, compendium, motion);
            edits(results);
            return new { Name = name, profile.Game, Views = Views(HavokFile.Read(data, profile, compendium)), Edits = results.Results };
        }

        var files = Profiles.Select(p => Add(p.Name, p.Profile, new DocumentBuilder(p.Profile).Build(), e => e.Usual())).ToList();
        var shared = Profiles.Where(p => WithSharedParts.Contains(p.Name))
            .Select(p => Add($"{p.Name}_shared", p.Profile, new DocumentBuilder(p.Profile).BuildShared(), e => e.Shared())).ToList();
        var (data, types) = new DocumentBuilder(HavokProfile.ER).BuildWithCompendium();
        fixtures.Bytes("anim_codec/er.compendium", types);
        var compendium = Add("er_compendium", HavokProfile.ER, data, e => e.Usual(), HavokFile.ReadCompendium(types, HavokProfile.ER));
        fixtures.Json("anim_codec/documents.json", new { Clip = motion.Describe(), Files = files, Shared = shared, Compendium = compendium });
    }

    private static object Views(HavokDocument document)
    {
        string Transform(HavokQsTransform t) => Files.Text(t.Translation.X, t.Translation.Y, t.Translation.Z, t.Rotation.X, t.Rotation.Y,
            t.Rotation.Z, t.Rotation.W, t.Scale.X, t.Scale.Y, t.Scale.Z);
        string Vector(Vector4 v) => Files.Text(v.X, v.Y, v.Z, v.W);
        object Animation(IHavokAnimation a) => a switch
        {
            null => null,
            IHavokSplineAnimation s => new
            {
                Kind = "Spline", a.Duration, a.TransformTrackCount, a.FloatTrackCount, s.FrameCount, s.BlockCount, s.MaxFramesPerBlock, s.FrameDuration,
                Data = Files.Hash(s.Data.ToArray()), BlockOffsets = string.Join(' ', s.BlockOffsets), FloatBlockOffsets = string.Join(' ', s.FloatBlockOffsets)
            },
            IHavokInterleavedAnimation i => new
            {
                Kind = "Interleaved", a.Duration, a.TransformTrackCount, a.FloatTrackCount,
                Transforms = Enumerable.Range(0, i.TransformCount).Select(n => Transform(i.GetTransform(n))),
                Floats = Files.Text(Enumerable.Range(0, i.FloatCount).Select(i.GetFloat).ToArray())
            },
            IHavokQuantizedAnimation q => new
            {
                Kind = "Quantized", a.Duration, a.TransformTrackCount, a.FloatTrackCount, q.PoseCount,
                Transforms = q.DecodePoses(track => new HavokQsTransform(new Vector3(track), Quaternion.Identity, Vector3.One)).Select(Transform),
                Floats = Files.Text(q.DecodeFloats())
            },
            _ => throw new InvalidDataException(a.GetType().Name)
        };
        return new
        {
            Skeletons = document.ObjectsOf<IHavokSkeleton>().Select(s => new
            {
                s.Name,
                Bones = Enumerable.Range(0, s.BoneCount).Select(b => new { Name = s.GetBoneName(b), Parent = s.GetParent(b), Pose = Transform(s.GetReferencePose(b)) }),
                FloatSlots = Enumerable.Range(0, s.FloatSlotCount).Select(f => new { Name = s.GetFloatSlotName(f), Value = s.GetReferenceFloat(f) })
            }),
            Bindings = document.ObjectsOf<IHavokAnimationBinding>().Select(b => new
            {
                b.OriginalSkeletonName, TransformTracks = string.Join(' ', b.TransformTrackToBoneIndices),
                FloatTracks = string.Join(' ', b.FloatTrackToFloatSlotIndices), b.BlendHint,
                Animation = Animation(b.Animation)
            }),
            ReferenceFrames = document.ObjectsOf<IHavokReferenceFrame>().Select(f => new
            {
                Up = Vector(f.Up), Forward = Vector(f.Forward), f.Duration, Samples = Enumerable.Range(0, f.SampleCount).Select(i => Vector(f.GetSample(i)))
            }),
            Container = document.ObjectsOf<IHavokAnimationContainer>().Select(c => new { Bindings = c.Bindings.Count, c.WritesSpline, c.WritesInterleaved })
                .FirstOrDefault()
        };
    }

}

/// <summary>The file's size and hash after each edit, or C#'s message. The Rust test makes the same edits.</summary>
internal sealed class DocumentEdits(byte[] data, HavokProfile profile, HavokCompendium compendium, MotionClip clip)
{
    public List<object> Results { get; } = [];

    private readonly HavokReferenceFrameContent _frame = new()
    {
        Up = new Vector4(0, 1, 0, 0), Forward = new Vector4(1, 0, 0, 0), Duration = 1.5f, Samples = [new(0, 0, 0, 0), new(1, 0, 2, 0.5f)]
    };

    private void Edit(string name, Func<HavokDocument, HavokClipWriteResult> edit)
    {
        var document = HavokFile.Read(data, profile, compendium);
        try
        {
            var written = edit(document);
            var file = HavokFile.Write(document);
            Results.Add(new { Name = name, Written = written, Size = file.Length, Hash = Files.Hash(file) });
        }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException or NotSupportedException)
        {
            // What .NET adds for the name of a parameter isn't kept
            Results.Add(new { Name = name, Error = e.Message.Split(" (Parameter ")[0] });
        }
    }

    private HavokClipWriteResult Replace(HavokDocument document, string skeleton, HavokClipFormat format, HavokReferenceFrameContent motion = null,
        SplineEncodeSettings settings = null, int tracks = 2, int frames = 20) =>
        HavokClipWriter.ReplaceClip(document, skeleton, frames, tracks, clip.Floats.Length, clip.Transform, clip.Float,
            clip.FrameDuration, format, settings, motion);

    // As the clip writer finds it
    private static IHavokAnimationContainer Container(HavokDocument document) => document.ObjectsOf<IHavokAnimationContainer>().FirstOrDefault()
        ?? throw new InvalidOperationException("The file has no animation container.");

    private static IHavokAnimationBinding AddActor(HavokDocument document) => Container(document).AddSkeletonBinding(
        new HavokNewSkeleton("actor", ["root", "arm"], [-1, 0],
        [
            new(new Vector3(1, 2, 3), Quaternion.Identity, Vector3.One), new(Vector3.UnitX, new Quaternion(0.6f, 0, 0, 0.8f), new Vector3(1, 1, 2))
        ]));

    /// <summary>For the files of <see cref="DocumentBuilder.Build" />.</summary>
    public void Usual()
    {
        var tight = SplineEncodeSettings.ForCharacterClips();
        tight.PositionTolerance = 1e-7f;

        Edit("unchanged", _ => null);
        Edit("spline", d => Replace(d, null, HavokClipFormat.Spline));
        Edit("spline with root motion", d => Replace(d, null, HavokClipFormat.Spline, _frame));
        Edit("interleaved", d => Replace(d, null, HavokClipFormat.Interleaved));
        Edit("interleaved with root motion", d => Replace(d, null, HavokClipFormat.Interleaved, _frame));
        Edit("auto", d => Replace(d, null, HavokClipFormat.Auto, null, SplineEncodeSettings.ForCharacterClips()));
        Edit("auto out of tolerance", d => Replace(d, null, HavokClipFormat.Auto, null, tight));
        Edit("second skeleton", d => Replace(d, "second", HavokClipFormat.Auto));
        Edit("second skeleton with root motion", d => Replace(d, "second", HavokClipFormat.Auto, _frame));
        Edit("no animation yet", d => Replace(d, "third", HavokClipFormat.Auto, _frame));
        Edit("unknown skeleton", d => Replace(d, "nobody", HavokClipFormat.Auto));
        Edit("too many tracks", d => Replace(d, null, HavokClipFormat.Auto, null, null, 3));
        Edit("no frames", d => Replace(d, null, HavokClipFormat.Interleaved, null, null, 2, 0));
        Edit("twice", d =>
        {
            Replace(d, null, HavokClipFormat.Auto, _frame);
            return Replace(d, "second", HavokClipFormat.Auto);
        });
        Edit("new skeleton", d =>
        {
            AddActor(d);
            return null;
        });
        Edit("new actor", d =>
        {
            var binding = AddActor(d);
            var written = Replace(d, "actor", HavokClipFormat.Spline);
            Container(d).SetTrackNames(binding, ["root", "arm"]);
            return written;
        });
        Edit("track names", d =>
        {
            Container(d).SetTrackNames(Container(d).Bindings[0], ["one", "two", "one"]);
            return null;
        });
        Edit("track names without an animation", d =>
        {
            Container(d).SetTrackNames(Container(d).Bindings[2], ["one"]);
            return null;
        });
    }

    /// <summary>For the files of <see cref="DocumentBuilder.BuildShared" />.</summary>
    public void Shared()
    {
        // The last binding of the file is one of the second container's
        IHavokAnimationBinding Elsewhere(HavokDocument d) => d.ObjectsOf<IHavokAnimationBinding>().Last();

        Edit("unchanged", _ => null);
        Edit("binding without a name", d => Replace(d, null, HavokClipFormat.Auto));
        Edit("binding without a name, with root motion", d => Replace(d, null, HavokClipFormat.Auto, _frame));
        Edit("first of two bindings", d => Replace(d, "twice", HavokClipFormat.Auto));
        Edit("both animations", d =>
        {
            Replace(d, null, HavokClipFormat.Auto, _frame);
            return Replace(d, "twice", HavokClipFormat.Auto, _frame);
        });
        Edit("too many float slots", d => Replace(d, "floats", HavokClipFormat.Auto));
        Edit("skeleton of another container", d => Replace(d, "elsewhere", HavokClipFormat.Auto));
        Edit("binding of another container", d =>
        {
            Container(d).ReplaceAnimation(Elsewhere(d), Container(d).WritesSpline ? new HavokSplineContent() : new HavokInterleavedContent());
            return null;
        });
        Edit("track names of another container", d =>
        {
            Container(d).SetTrackNames(Elsewhere(d), ["one"]);
            return null;
        });
        Edit("new actor with root motion", d =>
        {
            AddActor(d);
            return Replace(d, "actor", HavokClipFormat.Auto, _frame);
        });
    }
}

/// <summary>
/// Makes a file with three skeletons and bindings. The first binding has a clip as the game's own have it, with root
/// motion and named tracks, the second another kind of clip where the game has one, the third none.
/// </summary>
internal sealed class DocumentBuilder(HavokProfile profile)
{
    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;

    private readonly IHavokClassSet _set = HavokFile.ClassSetFor(profile);
    private readonly Numbers _numbers = new(77);

    /// <summary>Whether the animations have annotation tracks.</summary>
    private bool _annotated = true;

    private bool Has(string identity) => _set.Registry.GetType(identity) is { Type: not null };

    /// <summary>An object with some of its fields set. Fields the game doesn't have are left out.</summary>
    private object New(string identity, params (string Name, object Value)[] fields)
    {
        var type = _set.Registry.GetType(identity) ?? throw new InvalidDataException($"No {identity}");
        var access = _set.Instantiate(type);
        foreach (var (name, value) in fields)
        {
            if (type.Fields.LastOrDefault(f => f.Name == name) is not { NonSerializable: false } field) continue;
            // The registry of Dark Souls Remastered lacks what it takes to write some lists into a new file
            if (profile.Sdk > HavokSdk.Hk2014 && field.Type is { Name: "hkArray", Hash: null }) continue;
            var converted = value;
            if (value is IEnumerable items and not string && field.Type.Name is "hkArray" or "hkSimpleArray")
            {
                var list = (IList)Activator.CreateInstance(field.Type.Type);
                foreach (var item in items) list.Add(ConvertTo(item, field.Type.Type.GetGenericArguments()[0]));
                converted = list;
            }

            if (access.TrySetField(name, converted)) continue;
            var member = access.Object.GetType().GetField($"m_{name}") ?? throw new MissingFieldException($"{identity}.{name}");
            member.SetValue(access.Object, ConvertTo(converted, member.FieldType));
        }

        return access.Object;
    }

    private static object ConvertTo(object value, Type type)
    {
        type = Nullable.GetUnderlyingType(type) ?? type;
        if (value == null || type.IsInstanceOfType(value)) return value;
        return type.IsEnum ? Enum.ToObject(type, value) : Convert.ChangeType(value, type);
    }

    private object Transform(float x) => New("hkQsTransform", ("translation", new Vector4(x, 2, 3, 0.5f)),
        ("rotation", new Quaternion(0, 0.6f, 0, 0.8f)), ("scale", new Vector4(1, 1, 1.5f, 0.25f)));

    private object Skeleton(string name, int bones, params float[] floats) => New("hkaSkeleton", ("name", name),
        // The third lacks its parents
        ("parentIndices", name == "third" ? [] : Enumerable.Range(-1, bones).ToArray()),
        ("bones", Enumerable.Range(0, bones).Select(i => New("hkaBone", ("name", $"{name}_{i}"))).ToArray()),
        ("referencePose", Enumerable.Range(0, bones).Select(i => Transform(i)).ToArray()),
        ("floatSlots", new[] { $"{name}_FOV" }), ("referenceFloats", floats));

    /// <summary>The fields every kind of animation has.</summary>
    private (string, object)[] Common(int type, int tracks, int floats, object motion, params (string, object)[] fields) =>
    [
        ("type", type), ("duration", 0.5f), ("numberOfTransformTracks", profile == HavokProfile.DES_51 ? 0 : tracks), ("numberOfTracks", tracks),
        ("numberOfFloatTracks", floats), ("extractedMotion", motion),
        ("annotationTracks", !_annotated ? Array.Empty<object>() : new[]
        {
            New("hkaAnnotationTrack", ("trackName", "first_0"), ("name", "first_0"),
                ("annotations", new[] { New("hkaAnnotationTrack::Annotation", ("time", 0.25f), ("text", "step")) })),
            New("hkaAnnotationTrack", ("trackName", "first_1"), ("name", "first_1"))
        }), .. fields
    ];

    private object Spline(object motion)
    {
        var clip = new MotionClip { Tracks = [MotionTrack.Random(_numbers), MotionTrack.Random(_numbers)], Floats = [new Motion(0.5, 0.01)] };
        var c = SplineCompressedEncoder.Encode(clip.FrameCount, 2, 1, clip.Transform, clip.Float, clip.FrameDuration);
        return New("hkaSplineCompressedAnimation", Common(3, 2, 1, motion, ("numFrames", c.FrameCount), ("numBlocks", c.BlockCount),
            ("maxFramesPerBlock", c.MaxFramesPerBlock), ("maskAndQuantizationSize", c.MaskAndQuantizationSize), ("blockDuration", c.BlockDuration),
            ("blockInverseDuration", c.BlockInverseDuration), ("frameDuration", c.FrameDuration), ("data", c.Data), ("blockOffsets", c.BlockOffsets),
            ("floatBlockOffsets", c.FloatBlockOffsets), ("endian", 1)));
    }

    private object Interleaved(string identity) => New(identity, Common(1, 1, 2, null,
        ("transforms", Enumerable.Range(0, 3).Select(i => Transform(i)).ToArray()), ("floats", new[] { 1f, 2, 3, 4, 5, 6 })));

    private object Quantized(string identity, object motion, int endian = 0)
    {
        if (identity == "hkaQuantizedAnimation")
        {
            var data = QuantizedCases.Hk2014(_numbers).Data;
            var header = HavokQuantizedAnimation2014Codec.ReadLayout(data);
            return New(identity, Common(4, header.TransformTracks, header.FloatTracks, motion, ("data", data), ("endian", endian)));
        }

        var codec = identity == "hkaWaveletSkeletalAnimation" ? HavokQuantizedCodec.Wavelet : HavokQuantizedCodec.Delta;
        QuantizedCase clip;
        do clip = QuantizedCases.Des(_numbers, codec);
        while (clip.Des.TransformTracks != 2);
        var l = clip.Des;
        var format = _set.Registry.GetType(identity).Fields.Last(f => f.Name == "qFormat").Type;
        return New(identity, Common(codec == HavokQuantizedCodec.Wavelet ? 3 : 2, 2, 1, motion, ("numberOfPoses", l.Poses), ("blockSize", l.BlockSize),
            ("qFormat", New(format.Identity, ("preserved", l.Preserved), ("numD", l.DynamicCount), ("offsetIdx", l.OffsetIdx), ("scaleIdx", l.ScaleIdx),
                ("bitWidthIdx", l.BitWidthIdx))), ("staticMaskIdx", l.StaticMaskIdx), ("staticDOFsIdx", l.StaticDofsIdx),
            ("quantizedDataIdx", l.QuantizedDataIdx), ("blockIndexIdx", l.BlockIndexIdx), ("blockIndexSize", l.BlockIndexSize), ("dataBuffer", l.Data)));
    }

    public byte[] Build()
    {
        var motion = New("hkaDefaultAnimatedReferenceFrame", ("up", Vector4.UnitZ), ("forward", Vector4.UnitX), ("duration", 0.5f), ("frameType", 1),
            ("referenceFrameSamples", new[] { Vector4.Zero, new Vector4(1, 2, 3, 4) }));
        var first = Has("hkaSplineCompressedAnimation") ? Spline(motion) : Quantized("hkaWaveletSkeletalAnimation", motion);
        var second = new[] { "hkaQuantizedAnimation", "hkaDeltaCompressedSkeletalAnimation" }.FirstOrDefault(Has) is { } quantized
            ? Quantized(quantized, null)
            : Has("hkaInterleavedUncompressedAnimation") ? Interleaved("hkaInterleavedUncompressedAnimation") : Spline(null);
        // Its binding only shows in the views
        var frames = new[] { "hkaInterleavedUncompressedAnimation", "hkaInterleavedSkeletalAnimation" }.FirstOrDefault(Has);

        object Binding(string skeleton, object animation, short[] bones, short[] slots) => New("hkaAnimationBinding", ("originalSkeletonName", skeleton),
            ("animation", animation), ("transformTrackToBoneIndices", bones), ("animationTrackToBoneIndices", bones),
            ("floatTrackToFloatSlotIndices", slots), ("blendHint", animation == second ? 1 : 0));

        object[] skeletons = [Skeleton("first", 3, 0.75f), Skeleton("second", 2, 0.75f), Skeleton("third", 1, 0.75f)];
        var bindings = new List<object> { Binding("first", first, [2, 0], [0]), Binding("second", second, [], []), Binding("third", null, [], []) };
        if (frames != null) bindings.Add(Binding("fourth", Interleaved(frames), [0], [1, 0]));
        // With nothing in the place of the third's
        var animations = bindings.Select(b => _set.Access(b, _set.Registry.GetType("hkaAnimationBinding")).TryGetField("animation", out var a) ? a : null);
        var container = New("hkaAnimationContainer", ("skeletons", skeletons), ("animations", animations.ToArray()), ("bindings", bindings));
        var variants = new List<object> { Variant("Merged Animation Container", "hkaAnimationContainer", container) };
        // Keeps the first animation in the file once its binding has another. C# then has one list of annotation tracks
        // for both, which a tagfile holds only once. The Rust library has a list for each, so this is left out there.
        if (profile.Sdk <= HavokSdk.Hk2014) variants.Add(Variant("The first animation again", "hkaAnimation", first));
        return Serialize(New("hkRootLevelContainer", ("namedVariants", variants)));
    }

    /// <summary>
    /// Makes a file whose parts are used more than once: two containers, animations and a root motion that several
    /// bindings share, an animation that is listed twice, empty entries, and bindings with the same name or none. The
    /// root motion is of another class than the clip writer's where the game has one.
    /// </summary>
    public byte[] BuildShared()
    {
        // The difference between C# and Rust that Build describes
        _annotated = profile.Sdk <= HavokSdk.Hk2014;
        // A root motion of another class makes way for a new one, but a derived one takes the new values
        object Motion(params string[] classes) => New(classes.Append("hkaDefaultAnimatedReferenceFrame").First(Has), ("up", Vector4.UnitZ),
            ("forward", Vector4.UnitX), ("duration", 0.5f), ("frameType", 1), ("referenceFrameSamples", new[] { Vector4.One }));
        // Only these can write an object of this class, which has nothing of its own
        var other = profile.Sdk is HavokSdk.Hk5x or HavokSdk.Hk2014 ? Motion("hkaAnimatedReferenceFrame") : Motion();
        var derived = Motion("hkaParameterizedAnimationReferenceFrame");
        var first = Has("hkaSplineCompressedAnimation") ? Spline(other) : Quantized("hkaWaveletSkeletalAnimation", other);
        // The byte order of a spline clip goes over to a new one, but not that of another kind
        var second = Has("hkaQuantizedAnimation") ? Quantized("hkaQuantizedAnimation", derived, 1)
            : Has("hkaInterleavedUncompressedAnimation") ? Interleaved("hkaInterleavedUncompressedAnimation") : first;

        object Binding(string skeleton, object animation, params short[] slots) => New("hkaAnimationBinding", ("originalSkeletonName", skeleton),
            ("animation", animation), ("floatTrackToFloatSlotIndices", slots));
        object Container(object[] animations, params object[] bindings) => New("hkaAnimationContainer",
            ("skeletons", new[] { null, Skeleton("shared", 2) }), ("animations", animations), ("bindings", bindings));

        var twice = Binding("twice", second, 0);
        var one = Container([null, first, second, first], null, Binding(null, first), twice, twice, Binding("twice", first), Binding("floats", first, 1, 0));
        var two = Container([second], Binding("elsewhere", second));
        return Serialize(New("hkRootLevelContainer", ("namedVariants", new[]
        {
            Variant("One", "hkaAnimationContainer", one), Variant("Two", "hkaAnimationContainer", two)
        })));
    }

    /// <summary>The file of <see cref="Build" /> with its types in a compendium, which also has those of an edited file.</summary>
    public (byte[] Data, byte[] Compendium) BuildWithCompendium()
    {
        var document = HavokFile.Read(Build(), profile);
        var edited = HavokFile.Read(Build(), profile);
        HavokClipWriter.ReplaceClip(edited, null, 1, 2, 1, (_, _) => new HavokTransformData { Rotation = Quaternion.Identity }, (_, _) => 0, 1);
        var types = new[] { document, edited }.SelectMany(d => HavokTagfileSerializer.ReadTypeDescriptions(HavokFile.Write(d)).Skip(1))
            .Select(t => _set.Registry.GetType(t.Identity)).Where(t => t != null).Distinct().ToList();
        var serializer = new HavokTagfileSerializer(_set, HavokFile.DialectFor(profile.Sdk));
        var compendium = serializer.WriteCompendium(new HavokCompendium([0x1122334455667788], types, profile.Sdk)
        {
            TopLevelTypes = types.Where(t => t.Hash != null).ToList()
        });
        serializer.LoadCompendium(serializer.ReadCompendium(compendium));
        return (serializer.Write(document.Root), compendium);
    }

    private object Variant(string name, string className, object target)
    {
        var type = _set.Registry.GetType("hkRootLevelContainer::NamedVariant").Fields.Last(f => f.Name == "variant").Type;
        return New("hkRootLevelContainer::NamedVariant", ("name", name), ("className", className),
            ("variant", type.Name == "hkVariant" ? New("hkVariant", ("object", target)) : target));
    }

    private byte[] Serialize(object root)
    {
        if (profile.Sdk > HavokSdk.Hk2014) return new HavokTagfileSerializer(_set, HavokFile.DialectFor(profile.Sdk)).Write(root);
        (int Version, string Contents) source = profile.Sdk switch
        {
            HavokSdk.Hk5x => (5, profile == HavokProfile.DES ? "Havok-5.5.0-r1" : "Havok-5.1.0-r1"),
            HavokSdk.Hk2010 => (8, "hk_2010.2.0-r1"),
            HavokSdk.Hk2012 => (9, "hk_2012.1.0-r1"),
            _ => (0, "")
        };
        if (source.Version > 0) Attach(root, source.Version, source.Contents);
        return new HavokPackfileSerializer(_set).Write(root);
    }

    /// <summary>
    /// The serializer only writes 32-bit packfiles for objects it has read from one, so what it keeps of a file is made
    /// here.
    /// </summary>
    private void Attach(object root, int version, string contents)
    {
        var bigEndian = profile.Sdk == HavokSdk.Hk5x;
        byte[] Bytes(params uint[] values) => values.SelectMany(v => BitConverter.GetBytes(bigEndian ? BinaryPrimitives.ReverseEndianness(v) : v)).ToArray();
        byte[] header =
        [
            .. Bytes(0x57E0E057, 0x10C0C010, 0, (uint)version), 4, (byte)(bigEndian ? 0 : 1), 0, 1, .. Bytes(3, 2, 0, 0, 0),
            .. Encoding.ASCII.GetBytes(contents).Append((byte)0).Concat(Enumerable.Repeat((byte)0xFF, 16)).Take(16), .. Bytes(0), 0xFF, 0xFF, 0xFF, 0xFF
        ];
        var type = typeof(HavokPackfileSerializer).GetNestedType("SourceContainer", BindingFlags.NonPublic);
        byte[] none = [];
        var container = type.GetConstructors()[0].Invoke(
        [
            header, none, none, none, none, none, 4, bigEndian, none, new Dictionary<string, uint>(), new[] { 0, 0, 0 },
            new[] { "__classnames__", "__types__", "__data__" }, false
        ]);
        var table = typeof(HavokPackfileSerializer).GetField("SourcesRead", Hidden).GetValue(null);
        table.GetType().GetMethod("AddOrUpdate").Invoke(table, [root, container]);
    }
}

#endregion
