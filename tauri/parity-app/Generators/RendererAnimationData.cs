using System.Buffers.Binary;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using Andre.IO.VFS;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;
using Havok.Shared;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Logger;
using StudioCore.Renderer;
using StudioCore.Utilities;
using Binder = SoulsFormats.Binder;
using LayoutSemantic = SoulsFormats.FLVER.LayoutSemantic;
using LayoutType = SoulsFormats.FLVER.LayoutType;

namespace Smithbox.Parity.RendererAnimationData;

/// <summary>
/// The skeletons and clips of every SDK, models with every kind of skin, poses with layers, anibnds and rumble cameras. The .json files
/// say what C# reads from them, and the .bin files have its numbers in the order in which the Rust tests ask for them.
/// </summary>
public sealed class RendererAnimationData : IFixtureGenerator
{
    /// <summary>How many random cases there are of each kind. With more of them it is a longer search.</summary>
    private const int Motions = 8, ModelsPerVersion = 1, PosedModels = 3, PosesPerModel = 14, OddPosesPerModel = 6, Cameras = 4;

    public string Crate => "sb-resources";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        // A build that uses the application's binaries doesn't have the class registries beside it
        HavokProfile.ResourceFolder = Path.GetFullPath(Path.Join(fixtures.Directory, "../../../../../src/Havok/Havok.Core/Res"));
        AppLog.Attach();

        Clips.Write(fixtures);
        RootMotions.Write(fixtures, Motions);
        Models.Write(fixtures, ModelsPerVersion);
        Poses.Write(fixtures, PosedModels, PosesPerModel, OddPosesPerModel);
        Packages.Write(fixtures);
        Names.Write(fixtures);
        Sibcams.Write(fixtures, Cameras);
    }
}

#region Helpers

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

    public T Pick<T>(params T[] items) => items[Next(items.Length)];

    public Vector3 Vector(float size) => new(Float(size), Float(size), Float(size));

    public Quaternion Rotation() => Quaternion.Normalize(new Quaternion(Float(1), Float(1), Float(1), Float(1)));

    public byte[] Bytes(int count) => Enumerable.Range(0, count).Select(_ => (byte)Next()).ToArray();

    public HavokTransformData Transform(float size) => new()
    {
        Translation = Vector(size), Rotation = Rotation(), Scale = OneIn(3) ? Vector3.One + Vector(0.5f) : Vector3.One
    };
}

/// <summary>The numbers of a .bin file.</summary>
internal sealed class Values
{
    private readonly List<byte> _data = [];

    public void Add(params float[] values)
    {
        foreach (var value in values) _data.AddRange(BitConverter.GetBytes(value));
    }

    public void Add(Vector3 v) => Add(v.X, v.Y, v.Z);

    public void Add(Vector4 v) => Add(v.X, v.Y, v.Z, v.W);

    public void Add(Vector3 translation, Quaternion rotation, Vector3 scale)
    {
        Add(translation);
        Add(rotation.X, rotation.Y, rotation.Z, rotation.W);
        Add(scale);
    }

    public void Add(Matrix4x4 m)
    {
        for (var i = 0; i < 16; i++) Add(m[i / 4, i % 4]);
    }

    public byte[] ToArray() => _data.ToArray();
}

internal static class Text
{
    public static string Of(params float[] values) => string.Join(' ', values.Select(v => v.ToString("R", CultureInfo.InvariantCulture)));

    public static string Of(IEnumerable<int> values) => string.Join(' ', values);

    public static string Of(Vector4 v) => Of(v.X, v.Y, v.Z, v.W);

    public static string Of(HavokTransformData t) => Of(t.Translation.X, t.Translation.Y, t.Translation.Z, t.Rotation.X, t.Rotation.Y,
        t.Rotation.Z, t.Rotation.W, t.Scale.X, t.Scale.Y, t.Scale.Z);
}

/// <summary>Keeps what the application logs.</summary>
internal sealed class AppLog : ILoggerProvider, ILogger
{
    private static readonly List<string> Lines = [];
    private static LogPriority _priority;

    private sealed class Scope : IDisposable
    {
        public void Dispose() { }
    }

    public static void Attach() => StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(builder => builder.AddProvider(new AppLog()));

    /// <summary>The lines since the last call.</summary>
    public static string[] Take()
    {
        var lines = Lines.ToArray();
        Lines.Clear();
        return lines;
    }

    public ILogger CreateLogger(string categoryName) => this;

    public IDisposable BeginScope<TState>(TState state)
    {
        if (state is IEnumerable<KeyValuePair<string, object>> pairs && pairs.FirstOrDefault().Value is LogPriority priority) _priority = priority;
        return new Scope();
    }

    public bool IsEnabled(LogLevel logLevel) => true;

    public void Log<TState>(LogLevel logLevel, EventId eventId, TState state, Exception exception, Func<TState, Exception, string> formatter) =>
        Lines.Add(_priority.ToString().ToLowerInvariant() + ": " + formatter(state, null));

    public void Dispose() { }
}

#endregion

#region Havok files

internal sealed record BoneSpec(string Name, short Parent, HavokTransformData Pose);

internal sealed record SkeletonSpec(string Name, BoneSpec[] Bones, params (string Name, float Value)[] Slots);

internal enum ClipKind
{
    Spline,
    Interleaved,
    Quantized
}

/// <summary>A clip with random movement. Its number of tracks may come out differently for a quantized one.</summary>
internal sealed record ClipSpec(ClipKind Kind, int Tracks, int Floats, int Frames, ulong Seed)
{
    public Vector4[] Motion;
    public float MotionDuration = 0.5f;
    public Vector4 Up = Vector4.UnitY;

    /// <summary>Puts NaN and infinity where the second track of a spline clip would have none.</summary>
    public bool Damaged;
}

internal sealed record BindingSpec(string Skeleton, ClipSpec Clip, short[] Bones, short[] Slots, int Hint = 0);

/// <summary>Makes a file of a game's Havok version.</summary>
internal sealed class HavokFileBuilder(HavokProfile profile)
{
    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;

    private readonly IHavokClassSet _set = HavokFile.ClassSetFor(profile);

    private bool Has(string identity) => _set.Registry.GetType(identity) is { Type: not null };

    private static readonly string[] InterleavedClasses = ["hkaInterleavedUncompressedAnimation", "hkaInterleavedSkeletalAnimation"];

    private static readonly string[] QuantizedClasses = ["hkaQuantizedAnimation", "hkaWaveletSkeletalAnimation", "hkaDeltaCompressedSkeletalAnimation"];

    public bool CanMake(ClipKind kind) => kind switch
    {
        ClipKind.Spline => Has("hkaSplineCompressedAnimation"),
        ClipKind.Interleaved => InterleavedClasses.Any(Has),
        _ => QuantizedClasses.Any(Has)
    };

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

    private object Transform(HavokTransformData t) => New("hkQsTransform", ("translation", new Vector4(t.Translation, 0.5f)), ("rotation", t.Rotation),
        ("scale", new Vector4(t.Scale, 0.25f)));

    private object Skeleton(SkeletonSpec skeleton) => New("hkaSkeleton", ("name", skeleton.Name), ("parentIndices", skeleton.Bones.Select(b => b.Parent)),
        ("bones", skeleton.Bones.Select(b => New("hkaBone", ("name", b.Name)))), ("referencePose", skeleton.Bones.Select(b => Transform(b.Pose))),
        ("floatSlots", skeleton.Slots.Select(s => s.Name)), ("referenceFloats", skeleton.Slots.Select(s => s.Value)));

    /// <summary>The fields every kind of animation has.</summary>
    private (string, object)[] Common(int type, float duration, int tracks, int floats, ClipSpec clip, params (string, object)[] fields) =>
    [
        ("type", type), ("duration", duration), ("numberOfTransformTracks", profile == HavokProfile.DES_51 ? 0 : tracks), ("numberOfTracks", tracks),
        ("numberOfFloatTracks", floats),
        ("extractedMotion", clip.Motion is { } samples
            ? New("hkaDefaultAnimatedReferenceFrame", ("up", clip.Up), ("forward", Vector4.UnitX), ("duration", clip.MotionDuration), ("frameType", 1),
                ("referenceFrameSamples", samples))
            : null),
        .. fields
    ];

    private object Animation(ClipSpec clip) => clip.Kind switch
    {
        ClipKind.Spline => Spline(clip),
        ClipKind.Interleaved => Interleaved(clip),
        _ => Quantized(clip)
    };

    private object Spline(ClipSpec clip)
    {
        var numbers = new Numbers(clip.Seed);
        var tracks = Enumerable.Range(0, clip.Tracks).Select(_ => (Base: numbers.Transform(2), Moves: numbers.Next(8), Speed: 1 + numbers.Float(0.9f))).ToArray();
        HavokTransformData Sample(int track, float frame)
        {
            var (data, moves, speed) = tracks[track];
            var wave = MathF.Sin(frame * speed / 3);
            if ((moves & 1) != 0) data.Translation += new Vector3(wave, 0, frame / 10);
            if ((moves & 2) != 0) data.Rotation = Quaternion.Normalize(data.Rotation * Quaternion.CreateFromAxisAngle(Vector3.UnitY, wave));
            if ((moves & 4) != 0) data.Scale += new Vector3(0, wave / 4, 0);
            return data;
        }

        var settings = SplineEncodeSettings.ForCharacterClips();
        if (numbers.OneIn(2)) settings.RotationQuantization = SplineCompressedEncoder.Uncompressed;
        settings.MaxFramesPerBlock = 9;
        var c = SplineCompressedEncoder.Encode(clip.Frames, clip.Tracks, clip.Floats, Sample, (track, frame) => track + MathF.Cos(frame / 4), 1f / 30, settings);
        var (data, blockOffsets, floatOffsets) = (c.Data, c.BlockOffsets, c.FloatBlockOffsets);
        if (clip.Damaged)
        {
            var blocks = SplineCompressedLayout.Read(data, clip.Tracks, clip.Floats, blockOffsets, floatOffsets);
            foreach (var block in blocks)
            {
                SplineCompressedLayout.ScalarGroup Static(params float[] values)
                {
                    var group = new SplineCompressedLayout.ScalarGroup { Flags = 7 };
                    values.CopyTo(group.Static, 0);
                    return group;
                }

                block.Transforms[1].Position = Static(1, float.NaN, 2);
                block.Transforms[1].Rotation = new SplineCompressedLayout.RotationGroup
                {
                    Flags = 1, Quantization = 5,
                    Points = { new[] { 0, float.PositiveInfinity, 0, float.NegativeInfinity }.SelectMany(BitConverter.GetBytes).ToArray() }
                };
                block.Transforms[1].Scale = Static(float.MaxValue, float.MaxValue, 1);
            }

            var written = SplineCompressedLayout.Write(blocks);
            (data, blockOffsets, floatOffsets) = (written.Data, written.BlockOffsets, written.FloatBlockOffsets);
        }

        return New("hkaSplineCompressedAnimation", Common(3, (c.FrameCount - 1) * c.FrameDuration, clip.Tracks, clip.Floats, clip, ("numFrames", c.FrameCount),
            ("numBlocks", c.BlockCount), ("maxFramesPerBlock", c.MaxFramesPerBlock), ("maskAndQuantizationSize", c.MaskAndQuantizationSize),
            ("blockDuration", c.BlockDuration), ("blockInverseDuration", c.BlockInverseDuration), ("frameDuration", c.FrameDuration), ("data", data),
            ("blockOffsets", blockOffsets), ("floatBlockOffsets", floatOffsets), ("endian", 1)));
    }

    private object Interleaved(ClipSpec clip)
    {
        var numbers = new Numbers(clip.Seed);
        return New(InterleavedClasses.First(Has), Common(1, clip.Frames / 25f, clip.Tracks, clip.Floats, clip,
            ("transforms", Enumerable.Range(0, clip.Tracks * clip.Frames).Select(_ => Transform(numbers.Transform(2))).ToArray()),
            ("floats", Enumerable.Range(0, clip.Floats * clip.Frames).Select(_ => numbers.Float(3)).ToArray())));
    }

    private object Quantized(ClipSpec clip)
    {
        var numbers = new Numbers(clip.Seed);
        var identity = QuantizedClasses.First(Has);
        if (identity == "hkaQuantizedAnimation")
            return New(identity, Common(4, clip.Frames / 30f, clip.Tracks, clip.Floats, clip, ("data", QuantizedData.Hk2014(numbers, clip)), ("endian", 0)));

        // Both of the kinds Demon's Souls has
        if (numbers.OneIn(2)) identity = QuantizedClasses[2];
        var isWavelet = identity == QuantizedClasses[1];
        var l = QuantizedData.Des(numbers, clip, isWavelet);
        var format = _set.Registry.GetType(identity).Fields.Last(f => f.Name == "qFormat").Type;
        return New(identity, Common(isWavelet ? 3 : 2, clip.Frames / 30f, clip.Tracks, clip.Floats, clip, ("numberOfPoses", l.Poses), ("blockSize", l.BlockSize),
            ("qFormat", New(format.Identity, ("preserved", l.Preserved), ("numD", l.DynamicCount), ("offsetIdx", l.OffsetIdx), ("scaleIdx", l.ScaleIdx),
                ("bitWidthIdx", l.BitWidthIdx))), ("staticMaskIdx", l.StaticMaskIdx), ("staticDOFsIdx", l.StaticDofsIdx),
            ("quantizedDataIdx", l.QuantizedDataIdx), ("blockIndexIdx", l.BlockIndexIdx), ("blockIndexSize", l.BlockIndexSize), ("dataBuffer", l.Data)));
    }

    /// <summary>The root of a file. Clips without a binding come last.</summary>
    private object Root(IEnumerable<SkeletonSpec> skeletons, IEnumerable<BindingSpec> bindings, IEnumerable<ClipSpec> unbound)
    {
        var bound = bindings.Select(b => (Spec: b, Animation: b.Clip != null ? Animation(b.Clip) : null)).ToList();
        var container = New("hkaAnimationContainer", ("skeletons", skeletons.Select(Skeleton)),
            ("animations", bound.Select(b => b.Animation).Where(a => a != null).Concat(unbound.Select(Animation))),
            ("bindings", bound.Select(b => New("hkaAnimationBinding", ("originalSkeletonName", b.Spec.Skeleton), ("animation", b.Animation),
                ("transformTrackToBoneIndices", b.Spec.Bones), ("animationTrackToBoneIndices", b.Spec.Bones), ("floatTrackToFloatSlotIndices", b.Spec.Slots),
                ("blendHint", b.Spec.Hint)))));
        var type = _set.Registry.GetType("hkRootLevelContainer::NamedVariant").Fields.Last(f => f.Name == "variant").Type;
        return New("hkRootLevelContainer", ("namedVariants", new[]
        {
            New("hkRootLevelContainer::NamedVariant", ("name", "Merged Animation Container"), ("className", "hkaAnimationContainer"),
                ("variant", type.Name == "hkVariant" ? New("hkVariant", ("object", container)) : container))
        }));
    }

    public byte[] Build(IEnumerable<SkeletonSpec> skeletons, IEnumerable<BindingSpec> bindings, IEnumerable<ClipSpec> unbound = null, HavokCompendium compendium = null)
    {
        var root = Root(skeletons, bindings, unbound ?? []);
        if (profile.Sdk > HavokSdk.Hk2014)
        {
            var serializer = new HavokTagfileSerializer(_set, HavokFile.DialectFor(profile.Sdk));
            if (compendium != null) serializer.LoadCompendium(compendium);
            return serializer.Write(root);
        }

        (int Version, string Contents) source = profile.Sdk switch
        {
            HavokSdk.Hk5x => (5, profile == HavokProfile.DES ? "Havok-5.5.0-r1" : "Havok-5.1.0-r1"),
            HavokSdk.Hk2010 => (8, "hk_2010.2.0-r1"),
            _ => (0, "")
        };
        if (source.Version > 0) Attach(root, source.Version, source.Contents);
        return new HavokPackfileSerializer(_set).Write(root);
    }

    /// <summary>A compendium with the types of a file.</summary>
    public (HavokCompendium Compendium, byte[] Data) Compendium(byte[] file)
    {
        var types = HavokTagfileSerializer.ReadTypeDescriptions(file).Skip(1).Select(t => _set.Registry.GetType(t.Identity)).ToList();
        var compendium = new HavokCompendium([0x1122334455667788, 5], types.Prepend(null).ToList(), profile.Sdk)
        {
            TopLevelTypes = types.Where(t => t.Hash != null).ToList()
        };
        var data = new HavokTagfileSerializer(_set, HavokFile.DialectFor(profile.Sdk)).WriteCompendium(compendium);
        return (HavokFile.ReadCompendium(data, profile), data);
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

/// <summary>Quantized clips of random content. Nothing in C# writes any.</summary>
internal static class QuantizedData
{
    private sealed class Writer
    {
        private readonly List<byte> _data = [];

        public int Length => _data.Count;

        public void Byte(int value) => _data.Add((byte)value);

        public void Short(int value) => _data.AddRange([(byte)value, (byte)(value >> 8)]);

        public void Float(float value) => _data.AddRange(BitConverter.GetBytes(value));

        public void Bytes(byte[] value) => _data.AddRange(value);

        public void Align()
        {
            while (_data.Count % 16 != 0) _data.Add(0);
        }

        public byte[] ToArray() => _data.ToArray();
    }

    public static HavokQuantizedLayout Des(Numbers numbers, ClipSpec clip, bool isWavelet)
    {
        var blockSize = isWavelet ? 1 << 2 + numbers.Next(3) : 5 + numbers.Next(20);
        var file = new Writer();
        var masks = Enumerable.Range(0, clip.Tracks).Select(_ => numbers.Next() & 0xFFFF).ToArray();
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

        var (preserved, blocks) = (numbers.Next(4), (clip.Frames + blockSize - 1) / blockSize);
        var maskIdx = file.Length;
        foreach (var mask in masks) file.Short((int)mask);
        var staticIdx = file.Length;
        // 2 stands for a w that is left out
        for (var i = 0; i < statics; i++) file.Float(numbers.OneIn(5) ? 2 : numbers.Float(1));
        var offsetIdx = file.Length;
        for (var i = 0; i < dynamics; i++) file.Float(numbers.Float(1));
        var scaleIdx = file.Length;
        for (var i = 0; i < dynamics; i++) file.Float(numbers.Float(1));
        var widthIdx = file.Length;
        var widths = Enumerable.Range(0, dynamics).Select(_ => 1 + numbers.Next(16)).ToArray();
        foreach (var width in widths) file.Byte(width);
        var indexIdx = file.Length;
        var quantizedIdx = indexIdx;
        if (isWavelet)
        {
            quantizedIdx += blocks * 4;
            for (var i = 0; i < blocks; i++) file.Bytes(BitConverter.GetBytes(numbers.Next(30)));
            // More than a block can need, so that the blocks can start anywhere
            file.Bytes(numbers.Bytes(widths.Sum(width => (blockSize + 7) / 8 + (blockSize * width + 7) / 8) + 30));
        }
        else
        {
            for (var i = 0; i < blocks * dynamics; i++)
            {
                for (var k = 0; k < preserved; k++) file.Float(numbers.Float(1));
                file.Bytes(numbers.Bytes((blockSize * widths[i % dynamics] + 7) / 8));
            }
        }

        return new HavokQuantizedLayout
        {
            Codec = isWavelet ? HavokQuantizedCodec.Wavelet : HavokQuantizedCodec.Delta, TransformTracks = clip.Tracks, Poses = clip.Frames,
            BlockSize = blockSize, Preserved = (byte)preserved, DynamicCount = dynamics, OffsetIdx = offsetIdx, ScaleIdx = scaleIdx, BitWidthIdx = widthIdx,
            StaticMaskIdx = maskIdx, StaticDofsIdx = staticIdx, QuantizedDataIdx = quantizedIdx, BlockIndexIdx = indexIdx, BlockIndexSize = blocks,
            Data = file.ToArray()
        };
    }

    /// <summary>The content of an hkaQuantizedAnimation. Most components are left out and come from the reference pose.</summary>
    public static byte[] Hk2014(Numbers numbers, ClipSpec clip)
    {
        var (statics, dynamics) = (new[] { 1 + numbers.Next(4), 1, 0 }, new[] { 2 + numbers.Next(5), 1 + numbers.Next(2), clip.Floats });
        var file = new Writer();
        void Values(int count)
        {
            for (var i = 0; i < count; i++) file.Float(numbers.Float(2));
        }

        void Indices(int[] counts)
        {
            for (var i = 0; i < counts[0]; i++) file.Short(numbers.Next(clip.Tracks * 12));
            for (var i = 0; i < counts[1]; i++) file.Short(numbers.Next(clip.Tracks) * 3 + 1);
            for (var i = 0; i < counts[2]; i++) file.Short(i);
        }

        file.Bytes(new byte[0x28]);
        file.Bytes(Enumerable.Repeat((byte)0xFF, clip.Tracks + clip.Tracks % 2).ToArray());
        var ends = new List<int> { file.Length };
        Indices(statics);
        ends.Add(file.Length);
        Indices(dynamics);
        file.Align();
        ends.Add(file.Length);
        Values(statics[0]);
        file.Bytes(numbers.Bytes(statics[1] * 6));
        file.Align();
        for (var section = 0; section < 2; section++)
        {
            ends.Add(file.Length);
            Values(dynamics[0]);
            file.Align();
            Values(dynamics[2]);
            file.Align();
        }

        var start = file.Length;
        var stride = (dynamics[0] * 2 + dynamics[1] * 6 + dynamics[2] * 2 + 15) / 16 * 16;
        file.Bytes(numbers.Bytes(clip.Frames * stride));
        var data = file.ToArray();
        int[] header =
        [
            start, clip.Tracks, clip.Floats, clip.Frames, 0, 0x3F80, statics[0], statics[1], 0, statics[2], dynamics[0], dynamics[1], 0, dynamics[2], stride, .. ends
        ];
        for (var i = 0; i < header.Length; i++) BinaryPrimitives.WriteUInt16LittleEndian(data.AsSpan(i * 2), (ushort)header[i]);
        return data;
    }
}

#endregion

#region Clips

/// <summary>Files of every Havok version, with everything C# reads from them.</summary>
internal static class Clips
{
    private static readonly (string Name, ProjectType Game, HavokProfile Profile)[] Versions =
    [
        ("des", ProjectType.DES, HavokProfile.DES), ("des_51", ProjectType.DES, HavokProfile.DES_51), ("ds1", ProjectType.DS1, HavokProfile.DS1),
        ("bb", ProjectType.BB, HavokProfile.BB), ("ds3", ProjectType.DS3, HavokProfile.DS3), ("ds1r", ProjectType.DS1R, HavokProfile.DS1R),
        ("sdt", ProjectType.SDT, HavokProfile.SDT), ("er", ProjectType.ER, HavokProfile.ER), ("ac6", ProjectType.AC6, HavokProfile.AC6)
    ];

    public static byte[] Compress(byte[] data) => DCX.Compress(data, DCX.Type.DCX_DFLT_10000_44_9);

    /// <summary>A bone's parent can come after it.</summary>
    public static SkeletonSpec Skeleton(string name, ulong seed, params (string Name, short Parent)[] bones)
    {
        var numbers = new Numbers(seed);
        return new SkeletonSpec(name, bones.Select(b => new BoneSpec(b.Name, b.Parent, numbers.Transform(1))).ToArray());
    }

    public static void Write(Fixtures fixtures)
    {
        var body = Skeleton("c1000", 1, ("Master", -1), ("Spine", 2), ("Pelvis", 0), ("L_Arm", 1), ("L_Hand", 3), ("Prop", 40), ("Weapon", -1))
            with { Slots = [("Slot_A", 0.75f), ("Slot_B", -2)] };
        var small = Skeleton("c1000_0001", 2, ("Root", -1), ("Tip", 0));
        var camera = Skeleton("cam0010", 3, ("camera", -1)) with { Slots = [("cam0010_FOV", 0.5f)] };
        var alone = Skeleton("alone", 4, ("only", -1));
        Vector4[] motion = [Vector4.Zero, new(0, 0, 1, 0.25f), new(0.5f, 0.1f, 2, 0.5f), new(1, 0, 4, -3)];

        var results = new List<object>();
        var values = new Values();
        foreach (var (name, game, profile) in Versions)
        {
            var builder = new HavokFileBuilder(profile);
            var kinds = Enum.GetValues<ClipKind>().Where(builder.CanMake).ToArray();
            ClipKind Or(ClipKind kind) => kinds.Contains(kind) ? kind : kinds[0];

            void Add(string file, byte[] data)
            {
                fixtures.Bytes($"animation_data/clips/{file}.hkx.dcx", data = Compress(data));
                results.Add(Describe(file, game, data, values));
            }

            // Everything at once, as in a cutscene. The second to last binding is of a skeleton that isn't there
            Add($"{name}_scene", builder.Build([body, small, camera, alone],
            [
                new("c1000", new ClipSpec(Or(ClipKind.Spline), 6, 2, 21, 11) { Motion = motion, Up = new Vector4(0, 0, 3, 0), Damaged = true }, [2, 0, -1, 4, 0, 90], [1, 0]),
                new("cam0010", new ClipSpec(Or(ClipKind.Quantized), 1, 1, 12, 12), [0], [0], 2),
                new("nobody", null, [], []),
                new("c1000_0001", new ClipSpec(Or(ClipKind.Interleaved), 3, 1, 5, 13), [], [], 1)
            ]));
            foreach (var kind in kinds)
            {
                // One clip with a binding of another name, and one without a binding whose root motion gives no duration
                Add($"{name}_{kind}".ToLowerInvariant(), builder.Build([body],
                    [new("other", new ClipSpec(kind, 4, 1, 7, 14) { Motion = kind == ClipKind.Quantized ? motion : [] }, [6, 5, 1, 2], [], 1)]));
                if (profile == HavokProfile.DS3)
                {
                    Add($"{name}_{kind}_unbound".ToLowerInvariant(), builder.Build([body], [],
                        [new ClipSpec(kind, 9, 3, 6, 15) { Motion = motion[1..3], MotionDuration = 0, Up = Vector4.Zero }]));
                }
            }
        }

        fixtures.Json("animation_data/clips.json", results);
        fixtures.Bytes("animation_data/clips.bin", values.ToArray());
    }

    private static object Describe(string file, ProjectType game, byte[] data, Values values)
    {
        var skeleton = HavokAnimationReader.ReadSkeleton(game, data, null);
        return new
        {
            File = file, Game = game.ToString(), Skeleton = Describe(skeleton), Ragdoll = HavokAnimationReader.ReadRagdollBoneSkeleton(game, data).Name,
            Clip = Describe(HavokAnimationReader.ReadClip(game, data, null, skeleton), skeleton, values),
            Scene = HavokAnimationReader.ReadScene(game, data, null).Select(t => new { Skeleton = Describe(t.Skeleton), Clip = Describe(t.Clip, t.Skeleton, values) })
                .ToArray()
        };
    }

    public static object Describe(HavokSkeletonData skeleton) => new
    {
        skeleton.Name, Bones = Enumerable.Range(0, skeleton.BoneCount).Select(b => $"{skeleton.Names[b]}/{skeleton.Parents[b]}/{Text.Of(skeleton.ReferencePose[b])}"),
        Slots = Enumerable.Range(0, skeleton.FloatSlotCount).Select(s => $"{skeleton.FloatSlots[s]}/{Text.Of(skeleton.ReferenceFloats[s])}")
    };

    public static object Describe(HavokClip clip, HavokSkeletonData skeleton, Values values)
    {
        if (clip == null) return null;
        float[] times = [0, 0.4f, 1, 3.75f, 8, 8.5f, clip.FrameCount - 1.25f, clip.FrameCount - 1, clip.FrameCount + 2.5f, -0.75f, float.NaN];
        foreach (var time in times)
        {
            foreach (var track in clip.BoneToTrack.Where(t => t >= 0))
            {
                var t = clip.Sample(track, time);
                values.Add(t.Translation, t.Rotation, t.Scale);
            }

            for (var slot = 0; slot <= skeleton.FloatSlotCount; slot++) values.Add(clip.SampleSlot(skeleton, slot, time));
        }

        if (clip.RootMotion is { } motion) values.Add(motion.SampleRaw(0.3f));
        return new
        {
            IsSpline = clip is HavokSplineClip, clip.Duration, clip.FrameDuration, clip.FrameCount, clip.BlendMode, BoneToTrack = Text.Of(clip.BoneToTrack),
            SlotToFloatTrack = Text.Of(clip.SlotToFloatTrack), Times = Text.Of(times), RootMotion = clip.RootMotion?.SampleCount,
            Up = clip.RootMotion?.Up is { } up ? Text.Of(up.X, up.Y, up.Z) : null
        };
    }
}

internal static class RootMotions
{
    public static void Write(Fixtures fixtures, int count)
    {
        var numbers = new Numbers(5);
        HavokRootMotionScale[] scales = [HavokRootMotionScale.One, new(1, 1, 0.5f), new(0.5f, 1, 1), new(2, -1, 0)];
        var values = new Values();
        var cases = Enumerable.Range(0, count).Select(i =>
        {
            var samples = Enumerable.Range(0, i switch { 0 => 0, 1 => 1, _ => 2 + numbers.Next(20) }).Select(_ => new Vector4(numbers.Vector(4), numbers.Float(5))).ToArray();
            var duration = i switch { 2 => 0, 3 => float.NaN, _ => MathF.Abs(numbers.Float(3)) };
            var up = numbers.Pick(Vector3.UnitY, Vector3.Zero, numbers.Vector(3), numbers.Vector(1e-4f), numbers.Vector(1.5e-4f));
            float[] times = [0, duration, duration / 2, duration * 0.99f, -1, duration * 3, float.NaN, .. Enumerable.Range(0, 4).Select(_ => MathF.Abs(numbers.Float(duration)))];

            var motion = new HavokRootMotion(samples, duration, up);
            values.Add(motion.Up);
            foreach (var time in times)
            {
                values.Add(motion.SampleRaw(time));
                foreach (var scale in scales) values.Add(motion.Sample(time, scale));
            }

            foreach (var scale in scales)
            {
                for (var s = 0; s < samples.Length; s++) values.Add(motion.GetSamplePosition(s, scale));
            }

            return new { Samples = samples.Select(Text.Of), Duration = Text.Of(duration), Up = Text.Of(up.X, up.Y, up.Z), Times = Text.Of(times) };
        }).ToArray();
        fixtures.Json("animation_data/root_motions.json", new { Scales = scales.Select(s => Text.Of(s.Ground, s.Up, s.Turn)), Motions = cases });
        fixtures.Bytes("animation_data/root_motions.bin", values.ToArray());
    }
}

#endregion

#region Models

/// <summary>Models of random content whose nodes have the names of the bones in <see cref="Poses" />.</summary>
internal static class Models
{
    private static readonly string[] NodeNames = ["Master", "Pelvis", "Dummy", "Spine", "L_Arm", "Weapon", "L_Hand", "Extra", "Pelvis"];

    public static readonly List<(string File, ProjectType Game, string Name)> Written = [];

    public static void Write(Fixtures fixtures, int perVersion)
    {
        var results = new List<object>();
        var values = new Values();

        void Add(string file, ProjectType game, string name, byte[] data)
        {
            fixtures.Bytes($"animation_data/models/{file}.dcx", data = Clips.Compress(data));
            Written.Add((file, game, name));
            results.Add(Describe(file, game, name, ModelRig.Read(game, data, name), values));
        }

        for (var i = 0; i < perVersion; i++)
        {
            var numbers = new Numbers((ulong)i + 50);
            var other = Binders.File(9, "other.flver", Flver2(numbers, 0x20014).Write());
            foreach (var version in new[] { 0x2000D, 0x2000E, 0x20014, 0x2001A })
            {
                // Named after the model, but no model
                var face = Binders.File(1, $"c{version:X}.flver2tri", [1, 2, 3]);
                Add($"{i}_{version:X}", ProjectType.ER, $"C{version:X}", Binders.Write(ProjectType.ER, face, other,
                    Binders.File(2, $"c{version:X}.flver.dcx", Clips.Compress(Flver2(numbers, version).Write()))));
            }

            foreach (var version in new[] { 0x10, 0x15 })
            {
                // Without a model of that name the first one is taken
                Add($"{i}_{version:X}", ProjectType.DES, "c1000", Binders.Write(ProjectType.DES, Binders.File(0, "c1001.FLVER", Flver0(numbers, version).Write()), other));
            }
        }

        Add("none", ProjectType.DS3, "c1000", Binders.Write(ProjectType.DS3, Binders.File(0, "c1000.flver.bak", [1])));
        fixtures.Json("animation_data/models.json", results);
        fixtures.Bytes("animation_data/models.bin", values.ToArray());
    }

    private static object Describe(string file, ProjectType game, string name, ModelRig rig, Values values)
    {
        if (rig == null) return new { File = file, Game = game.ToString(), Name = name };
        foreach (var matrices in (Matrix4x4[][])[rig.NodeLocal, rig.NodeReferenceWorld, rig.NodeInverseReferenceWorld])
        foreach (var matrix in matrices) values.Add(matrix);
        foreach (var dummy in rig.Dummies) values.Add(dummy.Offset);
        return new
        {
            File = file, Game = game.ToString(), Name = name, Nodes = rig.NodeNames.Zip(rig.NodeParents, (n, p) => $"{n}/{p}"), Order = Text.Of(rig.NodeOrder),
            Dummies = rig.Dummies.Select(d => $"{d.ReferenceId}/{d.Node}"),
            Meshes = rig.Meshes.Select(m => new
            {
                m.Mode, m.NodeIndex, Vertices = m.Vertices?.Select(v => $"{v.Indices01:X8} {v.Indices23:X8} {v.Weights:X8} {v.Padding}")
            })
        };
    }

    private static List<FLVER.Node> Nodes(Numbers numbers)
    {
        // Each has a parent that comes before it in a random order, which needn't be that of the file
        var order = Enumerable.Range(0, NodeNames.Length).OrderBy(_ => numbers.Next()).ToArray();
        // None is near 0, where the inverse makes the rounding of the sines much larger
        float Scale() => numbers.Pick(-1, 1) * (0.5f + MathF.Abs(numbers.Float(1.5f)));
        var nodes = NodeNames.Select(name => new FLVER.Node
        {
            Name = name, ParentIndex = -1, FirstChildIndex = -1, NextSiblingIndex = -1, PreviousSiblingIndex = -1, Translation = numbers.Vector(2),
            Rotation = numbers.Vector(4), Scale = numbers.OneIn(4) ? new Vector3(Scale(), Scale(), Scale()) : Vector3.One
        }).ToList();
        for (var i = 1; i < order.Length; i++)
        {
            if (!numbers.OneIn(5)) nodes[order[i]].ParentIndex = (short)order[numbers.Next(i)];
        }

        // Can't be inverted, nor can what is below it. If it were turned, rounding would decide whether they can, which depends on the sines
        nodes[7].Scale = new Vector3(1, 0, 1);
        nodes[7].Rotation = Vector3.Zero;
        nodes[7].ParentIndex = -1;
        return nodes;
    }

    private static List<FLVER.Dummy> Dummies(Numbers numbers)
    {
        Vector3[] odd = [Vector3.Zero, Vector3.UnitY, -Vector3.UnitY, Vector3.UnitX, new(0.001f, 5, 0), new(float.NaN, 0, 1), new(0, 1e-30f, 0), new(1, 0.02f, 0)];
        Vector3 Direction() => numbers.OneIn(2) ? numbers.Pick(odd) : numbers.Vector(2);
        return Enumerable.Range(0, 12).Select(_ => new FLVER.Dummy
        {
            Position = numbers.Vector(3), Forward = Direction(), Upward = Direction(), ReferenceID = (short)(numbers.Next(8) * 8000 - 30000),
            ParentBoneIndex = (short)(numbers.Next(12) - 2), AttachBoneIndex = (short)(numbers.Next(12) - 2), UseUpwardVector = !numbers.OneIn(3)
        }).ToList();
    }

    private static FLVER.LayoutMember Member(LayoutType type, LayoutSemantic semantic) => new(type, semantic, 0, 0, 0);

    private static List<FLVER.Vertex> Vertices(Numbers numbers, int highest) => Enumerable.Range(0, 14).Select(i =>
    {
        var vertex = new FLVER.Vertex { Position = numbers.Vector(3), Normal = Vector3.UnitY, NormalW = numbers.Next(highest) };
        for (var j = 0; j < 4; j++)
        {
            vertex.BoneIndices[j] = numbers.Next(highest);
            // Those of the first vertex are 0. Quarters come out halfway between two numbers
            vertex.BoneWeights[j] = i == 0 || numbers.OneIn(4) ? 0 : i < 6 ? numbers.Next(5) / 4f : MathF.Abs(numbers.Float(1));
        }

        return vertex;
    }).ToList();

    private static FLVER2 Flver2(Numbers numbers, int version)
    {
        FLVER2.Mesh Mesh(bool hasWeights, int layout) => new()
        {
            UseBoneWeights = hasWeights, NodeIndex = numbers.Next(9), BoneIndices = Enumerable.Range(0, 6).Select(_ => numbers.Next(11) - 1).ToList(),
            FaceSets = [new(FLVER2.FaceSet.FSFlags.None, false, true, 0, [0, 1, 2])], VertexBuffers = [new(layout)], Vertices = Vertices(numbers, 11),
            BoundingBox = version >= 0x20014 ? new() : null
        };
        return new FLVER2
        {
            Header = new() { Version = version, Unicode = true, Unk68 = 1 }, Nodes = Nodes(numbers), Dummies = Dummies(numbers),
            Materials = [new() { Name = "a", MTD = "a.mtd", GXIndex = -1, Index = 0 }],
            BufferLayouts =
            [
                [
                    Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.UByte4, LayoutSemantic.Normal), Member(LayoutType.UByte4, LayoutSemantic.BoneIndices),
                    Member(LayoutType.UByte4Norm, LayoutSemantic.BoneWeights)
                ],
                [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.UByte4, LayoutSemantic.Normal)],
                [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Float3, LayoutSemantic.Normal)],
                [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Color, LayoutSemantic.Normal)]
            ],
            Meshes = [Mesh(true, 0), Mesh(true, 1), Mesh(false, 0), Mesh(false, 2), Mesh(false, 3)],
            Skeletons = version >= 0x2001A ? new() : null
        };
    }

    private static FLVER0 Flver0(Numbers numbers, int version)
    {
        FLVER0.Mesh Mesh(byte dynamic, byte material)
        {
            var mesh = new FLVER0.Mesh
            {
                Dynamic = dynamic, MaterialIndex = material, NodeIndex = (short)numbers.Next(9), Indices = [0, 1, 2], Vertices = Vertices(numbers, 9)
            };
            for (var i = 0; i < 7; i++) mesh.BoneIndices[i] = (short)numbers.Next(11);
            return mesh;
        }

        return new FLVER0
        {
            Header = new() { BigEndian = true, Version = version, VertexIndexSize = 16 }, Nodes = Nodes(numbers), Dummies = Dummies(numbers),
            Materials =
            [
                new()
                {
                    Name = "a", MTD = "a.mtd", Textures = [],
                    Layouts =
                    [
                        [
                            Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.UByte4, LayoutSemantic.BoneIndices),
                            Member(LayoutType.UByte4Norm, LayoutSemantic.BoneWeights), Member(LayoutType.UByte4, LayoutSemantic.Normal)
                        ]
                    ]
                },
                new()
                {
                    Name = "b", MTD = "b.mtd", Textures = [], Layouts = [[Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.UByte4, LayoutSemantic.Normal)]]
                }
            ],
            Meshes = [Mesh(0, 0), Mesh(1, 0), Mesh(2, 0), Mesh(0, 1), Mesh(2, 1)]
        };
    }
}

#endregion

#region Poses

/// <summary>Models posed by clips with layers over and under them.</summary>
internal static class Poses
{
    public static void Write(Fixtures fixtures, int models, int posesPerModel, int oddPosesPerModel)
    {
        (string, short)[] bones = [("Master", -1), ("Spine", 2), ("Pelvis", 0), ("L_Arm", 1), ("L_Hand", 3), ("Pelvis", 40), ("Weapon", -1)];
        SkeletonSpec Skeleton(string name) => Clips.Skeleton(name, 20, bones);
        // Thirds, which the way there and back from another bone rounds
        BoneSpec Third(BoneSpec bone) => bone with { Pose = bone.Pose with { Translation = bone.Pose.Translation / 3 } };
        var own = Clips.Skeleton("own", 21, ("L_Hand", 1), ("L_Arm", -1), ("Master", -1), ("Nothing", 2), ("Pelvis", 2), ("Pelvis", 2));

        // The same bones every time, so that each clip fits the first skeleton
        var data = Clips.Compress(new HavokFileBuilder(HavokProfile.DS3).Build(
            [
                Skeleton("normal"), Skeleton("interleaved"), Skeleton("parent space"), Skeleton("child space"), Skeleton("whole body"),
                own with { Bones = own.Bones.Select(Third).ToArray() }
            ],
            [
                new("normal", new ClipSpec(ClipKind.Spline, 4, 0, 20, 30) { Damaged = true }, [0, 4, 3, 2], []),
                new("interleaved", new ClipSpec(ClipKind.Interleaved, 3, 0, 6, 31), [1, 6, 2], []),
                new("parent space", new ClipSpec(ClipKind.Spline, 5, 0, 12, 32), [2, 1, 0, 3, 6], [], 1),
                new("child space", new ClipSpec(ClipKind.Quantized, 6, 0, 9, 33), [], [], 2),
                new("whole body", new ClipSpec(ClipKind.Interleaved, 7, 0, 4, 34), [], [])
            ]));
        fixtures.Bytes("animation_data/poses.hkx.dcx", data);
        var scene = HavokAnimationReader.ReadScene(ProjectType.DS3, data, null);
        var clips = scene.Select(t => t.Clip).Where(c => c != null).ToList();

        Numbers usual = new(6), odd = new(7);
        var values = new Values();
        var results = new List<object>();
        for (var i = 0; i < models; i++)
        {
            var (file, game, name) = Models.Written[i];
            var rig = ModelRig.Read(game, File.ReadAllBytes(Path.Join(fixtures.Directory, $"animation_data/models/{file}.dcx")), name);
            var pose = new ModelPose(rig, scene[0].Skeleton, i % 2 == 1 ? scene[^1].Skeleton : null);
            foreach (var world in pose.NodeWorld) values.Add(world);

            var poses = Enumerable.Range(0, posesPerModel + oddPosesPerModel).Select(p =>
            {
                var isOdd = p >= posesPerModel;
                var numbers = isOdd ? odd : usual;
                var clip = numbers.Next(clips.Count + 1) - 1;
                var frame = isOdd ? numbers.Pick(2, 3.5f, float.NaN, float.PositiveInfinity) : numbers.OneIn(8) ? -0.5f : MathF.Abs(numbers.Float(20));
                float Weight() => isOdd ? numbers.Pick(1, 0.5f, float.NaN, float.PositiveInfinity, 1e-9f) : numbers.Pick(0, 1, 0.5f, 1.75f, -0.25f, numbers.Float(1));
                float BoneWeight() => isOdd ? numbers.Pick(0, 1, 0.5f, float.NaN) : numbers.Pick(0, 1, 0.25f, 2);
                var layers = Enumerable.Range(0, p < 3 ? 0 : 1 + numbers.Next(4)).Select(_ => (Clip: numbers.Next(clips.Count), Layer: new PoseLayer(null,
                    MathF.Abs(numbers.Float(20)), Weight(), numbers.OneIn(2),
                    numbers.OneIn(2) ? null : Enumerable.Range(0, 3 + numbers.Next(6)).Select(_ => BoneWeight()).ToArray(), numbers.OneIn(3)))).ToList();
                pose.Apply(clip < 0 ? null : clips[clip], frame, layers.Select(l => l.Layer with { Clip = clips[l.Clip] }).ToArray());
                foreach (var world in pose.NodeWorld) values.Add(world);
                return new
                {
                    Clip = clip, Frame = Text.Of(frame), Layers = layers.Select(l => new
                    {
                        l.Clip, Frame = Text.Of(l.Layer.Frame), Weight = Text.Of(l.Layer.Weight), l.Layer.Additive, l.Layer.Underlay,
                        BoneWeights = l.Layer.BoneWeights is { } mask ? Text.Of(mask) : null
                    })
                };
            }).ToArray();
            results.Add(new { Model = file, Game = game.ToString(), Name = name, Retarget = i % 2 == 1, pose.MappedNodeCount, Poses = poses });
        }

        fixtures.Json("animation_data/poses.json", results);
        fixtures.Bytes("animation_data/poses.bin", values.ToArray());
    }
}

#endregion

#region Packages

internal static class Binders
{
    public static BinderFile File(int id, string name, byte[] data) => new(Binder.FileFlags.Flag1, id, $@"N:\DATA\chr\{name}", data);

    public static byte[] Write(ProjectType game, params BinderFile[] files) => AnimationPackage.UsesLegacyBinders(game)
        ? new BND3 { Files = files.ToList(), Version = "07D7R6", BigEndian = game == ProjectType.DES, BitBigEndian = game == ProjectType.DES }.Write()
        : new BND4 { Files = files.ToList(), Version = "07D7R6" }.Write();
}

/// <summary>The anibnds of made-up characters and assets, one folder for each game.</summary>
internal static class Packages
{
    private const int First = 1000000000;

    public static void Write(Fixtures fixtures)
    {
        var results = new List<object>();
        var values = new Values();
        void Put(string path, byte[] data) => fixtures.Bytes($"animation_data/anibnds/{path}", path.EndsWith(".dcx") ? Clips.Compress(data) : data);

        void Load(string folder, ProjectType game, AnimatedModelKind kind, string name, string container, string source = null)
        {
            var files = new RealVirtualFileSystem(Path.Join(fixtures.Directory, "animation_data/anibnds", folder), true);
            AppLog.Take();
            var package = AnimationPackage.Load(files, game, kind, name, container, source);
            results.Add(new
            {
                Folder = folder, Game = game.ToString(), Kind = kind, Name = name, Container = container, Source = source,
                Package = package == null
                    ? null
                    : new
                    {
                        package.SourceModel, Skeleton = Clips.Describe(package.Skeleton), Retarget = package.RetargetSkeleton is { } own ? Clips.Describe(own) : null,
                        Animations = package.Animations.Select(a => $"{a.Name}/{a.Id}").ToArray(),
                        Found = Text.Of(new[] { 0, 3000, 3001, 999999, -1 }.Select(id => package.FindAnimation(id) is { } a ? package.Animations.IndexOf(a) : -1)),
                        Clips = package.Animations.Select(a => Clips.Describe(package.GetClip(a), package.Skeleton, values)).ToArray()
                    },
                Log = AppLog.Take()
            });
        }

        var body = Clips.Skeleton("c1000", 40, ("Master", -1), ("Pelvis", 0), ("Spine", 1));
        var own = Clips.Skeleton("own", 41, ("Pelvis", 1), ("Master", -1));
        var coarse = Clips.Skeleton("Ragdoll", 42, ("Ragdoll_Pelvis", -1));
        ClipSpec Clip(ClipKind kind, ulong seed) => new(kind, 2, 0, 4, seed);

        // Demon's Souls: the uncompressed copy of a binder isn't read. Some files are too old, damaged or without a clip
        var des = new HavokFileBuilder(HavokProfile.DES);
        var skeleton = des.Build([body], []);
        var clip = des.Build([], [new("", Clip(ClipKind.Quantized, 1), [], [])]);
        var old = skeleton.ToArray();
        Encoding.ASCII.GetBytes("Havok-4.5.0").CopyTo(old, old.AsSpan().IndexOf("Havok-5.5.0"u8));
        Put("des/chr/c2040.anibnd", Binders.Write(ProjectType.DES, Binders.File(1000000, "skeleton.hkx", des.Build([own], [])), Binders.File(1, "a00_0001.hkx", clip)));
        Put("des/chr/c2040.anibnd.dcx", Binders.Write(ProjectType.DES, Binders.File(999999, "a99_9999.HKX", des.Build([], [new("", Clip(ClipKind.Interleaved, 2), [], [])])),
            Binders.File(1000000, "skeleton.hkx", skeleton), Binders.File(3000, "a00_3000.hkx", old), Binders.File(3001, "a00_3001.hkx", clip[..(clip.Length / 2)]),
            Binders.File(3002, "a00_3002.x.hkx", skeleton), Binders.File(0, "a00_0000.hkx", clip), Binders.File(1000001, "a_out.hkx", clip), Binders.File(5, "hkx.txt", clip)));
        Put("des/chr/c2049.anibnd.dcx", Binders.Write(ProjectType.DES, Binders.File(1000000, "skeleton.hkx", old)));
        Put("des/chr/c9990.anibnd.dcx", Binders.Write(ProjectType.DES, Binders.File(1000000, "skeleton.hkx", old), Binders.File(0, "a00_0000.hkx", old)));
        foreach (var name in new[] { "c2040", "c2049", "c9990", "c1000" })
            Load("des", ProjectType.DES, AnimatedModelKind.Character, name, $"/chr/{name}.chrbnd.dcx");

        // Dark Souls: the variant has a skeleton of its own, and so has a character without clips whose animations it could share
        var ds1 = new HavokFileBuilder(HavokProfile.DS1);
        Put("ds1/chr/c2041.anibnd", Binders.Write(ProjectType.DS1, Binders.File(1000000, "Skeleton.hkx", ds1.Build([own], []))));
        Put("ds1/chr/c2040.anibnd", Binders.Write(ProjectType.DS1, Binders.File(1000000, "Skeleton.hkx", ds1.Build([coarse], []))));
        Put("ds1/chr/c2000.anibnd", Binders.Write(ProjectType.DS1, Binders.File(1000000, "Skeleton.hkx", ds1.Build([body], [])),
            Binders.File(3000, "a00_3000.hkx", ds1.Build([], [new("", Clip(ClipKind.Spline, 3), [1, 0], [])]))));
        Load("ds1", ProjectType.DS1, AnimatedModelKind.Character, "c2041", "chr/c2041.chrbnd");
        Load("ds1", ProjectType.DS1, AnimatedModelKind.Character, "c2000", "chr\\c2000.chrbnd".Replace('\\', '/'));

        // Dark Souls Remastered: a skeleton file without one, and the ragdoll to take its place
        var ds1r = new HavokFileBuilder(HavokProfile.DS1R);
        var ragdoll = ds1r.Build([coarse, body], []);
        Put("ds1r/chr/c3290.anibnd.dcx", Binders.Write(ProjectType.DS1R, Binders.File(1000000, "Skeleton.hkx", ds1r.Build([], [])),
            Binders.File(3000, "a00_3000.hkx", ds1r.Build([], [new("", Clip(ClipKind.Spline, 4), [2, 0], [])]))));
        Put("ds1r/chr/c3290.chrbnd.dcx", Binders.Write(ProjectType.DS1R, Binders.File(200, "c3290.flver", [0]), Binders.File(300, "c3290_a.hkx", ragdoll[..500]),
            Binders.File(301, "c3290_b.hkx", ds1r.Build([], [])), Binders.File(302, "c3290.HKX", ragdoll)));
        // The ragdoll isn't used for the animations of another character, nor by one that has none
        var withRagdoll = Binders.Write(ProjectType.DS1R, Binders.File(300, "ragdoll.hkx", ragdoll));
        Put("ds1r/chr/c3291.chrbnd.dcx", withRagdoll);
        Put("ds1r/chr/c3301.chrbnd.dcx", withRagdoll);
        Put("ds1r/chr/c3301.anibnd.dcx", Binders.Write(ProjectType.DS1R, Binders.File(1, "nothing.txt", [0])));
        Put("ds1r/chr/c3300.anibnd.dcx", Binders.Write(ProjectType.DS1R, Binders.File(1000000, "Skeleton.hkx", ds1r.Build([body], [])),
            Binders.File(3000, "a00_3000.hkx", ds1r.Build([], [new("", Clip(ClipKind.Spline, 15), [], [])]))));
        foreach (var name in new[] { "c3290", "c3291", "c3301", "c3302" }) Load("ds1r", ProjectType.DS1R, AnimatedModelKind.Character, name, $"/chr/{name}.chrbnd.dcx");
        Load("ds1r", ProjectType.DS1R, AnimatedModelKind.Character, "C3290", "/chr/c3290.chrbnd.dcx");

        // Dark Souls III: clips in several binders, the animations of another character, and objects
        var ds3 = new HavokFileBuilder(HavokProfile.DS3);
        BinderFile Animation(int id, string name, ClipKind kind, ulong seed) =>
            Binders.File(First + id, name, ds3.Build([], [new("", Clip(kind, seed) with { Motion = [Vector4.Zero, Vector4.One] }, [], [])]));
        Put("ds3/chr/c2050.anibnd.dcx", Binders.Write(ProjectType.DS3, Binders.File(1000000, "skeleton.hkx", ds3.Build([body], [])), Animation(3001, "a000_003001.hkx", ClipKind.Spline, 5)));
        Put("ds3/chr/c2050_b.anibnd.dcx", Binders.Write(ProjectType.DS3, Binders.File(1000000, "skeleton.hkx", ds3.Build([own], [])), Animation(0, "a000_000000.hkx", ClipKind.Quantized, 6)));
        Put("ds3/chr/c2050_a00.anibnd.dcx", Binders.Write(ProjectType.DS3, Animation(3000, "a000_003000.hkx", ClipKind.Interleaved, 7), Binders.File(3002, "a000_003002.hkx", [])));
        Put("ds3/chr/c20500.anibnd.dcx", [1, 2, 3]);
        Put("ds3/chr/c5000.anibnd.dcx", Binders.Write(ProjectType.DS3, Binders.File(1000000, "skeleton.hkx", ds3.Build([own], [])), Animation(0, "a000_000000.hkx", ClipKind.Spline, 8)));
        Load("ds3", ProjectType.DS3, AnimatedModelKind.Character, "C2050", "/chr/c2050.chrbnd.dcx");
        Load("ds3", ProjectType.DS3, AnimatedModelKind.Character, "c5000", "/chr/c5000.chrbnd.dcx", "C5000");
        Load("ds3", ProjectType.DS3, AnimatedModelKind.Character, "c5000", "/chr/c5000.chrbnd.dcx", "c2051");
        byte[] Anibnd(string name, ulong seed) => Binders.Write(ProjectType.DS3, Binders.File(1000000, "skeleton.hkx", ds3.Build([body with { Name = name }], [])),
            Animation(0, "a000_000000.hkx", ClipKind.Interleaved, seed));
        Put("ds3/asset/o000100.objbnd.dcx", Binders.Write(ProjectType.DS3, Binders.File(200, "o000100.flver", [0]), Binders.File(401, "o000100_1.anibnd", Anibnd("second", 9)),
            Binders.File(400, "o000100.anibnd.dcx", Clips.Compress(Anibnd("first", 10)))));
        foreach (var name in new[] { "O000100", "o000100_1", "o000100_2" })
            Load("ds3", ProjectType.DS3, AnimatedModelKind.Asset, name, "/asset/o000100.objbnd.dcx");
        Load("ds3", ProjectType.DS3, AnimatedModelKind.Asset, "o000200", "/asset/o000200.objbnd.dcx");

        // Sekiro: binders with a version marker have their skeleton elsewhere
        var sdt = new HavokFileBuilder(HavokProfile.SDT);
        Put("sdt/chr/c0000.anibnd.dcx", Binders.Write(ProjectType.SDT, Binders.File(1000000, "old.hkx", sdt.Build([own], [])),
            Binders.File(4000000, "skeleton.hkx", sdt.Build([body], [])), Binders.File(4000000, "second.hkx", sdt.Build([own], [])), Binders.File(First + 3000, "a000_003000.hkx", sdt.Build([], [new("", Clip(ClipKind.Spline, 11), [], [])]))));
        Load("sdt", ProjectType.SDT, AnimatedModelKind.Character, "c0000", "/chr/c0000.chrbnd.dcx");

        // Elden Ring: the types are in a compendium
        var er = new HavokFileBuilder(HavokProfile.ER);
        var (compendium, compendiumData) = er.Compendium(er.Build([body], [new("", Clip(ClipKind.Spline, 12) with { Motion = [Vector4.Zero, Vector4.One] }, [], [])]));
        BinderFile Er(int id, string name, SkeletonSpec[] skeletons, params BindingSpec[] bindings) =>
            Binders.File(id, name, er.Build(skeletons, bindings, null, compendium));
        Put("er/chr/c2000.anibnd.dcx", Binders.Write(ProjectType.ER, Er(1000000, "skeleton.hkt", [body]), Binders.File(7000000, "c2000.compendium", Clips.Compress(compendiumData)),
            Er(First + 3000, "a000_003000.hkx", [], new BindingSpec("", Clip(ClipKind.Spline, 13) with { Motion = [Vector4.Zero, Vector4.One] }, [1, 2], []))));
        // Without the compendium it can't be read
        Put("er/chr/c2000_div00.anibnd.dcx", Binders.Write(ProjectType.ER, Er(First + 3001, "a000_003001.hkx", [], new BindingSpec("", Clip(ClipKind.Spline, 14), [], []))));
        Load("er", ProjectType.ER, AnimatedModelKind.Character, "c2041", "/chr/c2041.chrbnd.dcx");

        fixtures.Json("animation_data/packages.json", results);
        fixtures.Bytes("animation_data/packages.bin", values.ToArray());
    }
}

/// <summary>Which files belong to which model.</summary>
internal static class Names
{
    public static void Write(Fixtures fixtures)
    {
        string[] files =
        [
            "c2010.anibnd.dcx", "c2010_div01.anibnd.dcx", "C2010_Div00.anibnd", "c2010_a.anibnd.dcx", "c2010_B.anibnd.dcx", "c2010_.anibnd", "c20101.anibnd.dcx", "c2010.chrbnd.dcx",
            "c2010.anibnd", "xc2010.anibnd", "c2010x_a.anibnd", "c2010_a.b.anibnd.dcx", "c2010_a_b.anibnd.dcx", "c2010_aab.anibnd.dcx", "c2010.anibnd.dcx.bak", "c0000.anibnd.dcx",
            "c0000_a00_hi.anibnd.dcx", "c0000_a00_lo.anibnd.dcx", "c0000_a100_hi.anibnd.dcx", "c2010_éa.anibnd.dcx", "c2010_ßa.anibnd.dcx", "c2010_ıa.anibnd.dcx", "c2010_ſa.anibnd.dcx", "c2010_\U0001F600.anibnd.dcx",
            "c2010_ａa.anibnd.dcx"
        ];
        var folder = Directory.CreateTempSubdirectory("animation_data").FullName;
        object[] binders;
        try
        {
            Directory.CreateDirectory(Path.Join(folder, "chr", "c2010_folder.anibnd"));
            foreach (var file in files) File.WriteAllBytes(Path.Join(folder, "chr", file), []);
            binders = new[] { "c2010", "C2010", "c0000", "c3000", "c.010" }.Select(model => (object)new
            {
                Model = model, Files = AnimationPackage.FindCharacterBinders(new RealVirtualFileSystem(folder, true), "/chr/c2010.chrbnd.dcx", model).ToArray()
            }).ToArray();
        }
        finally
        {
            Directory.Delete(folder, true);
        }

        string[][] containers =
        [
            [], ["a.flver"], [@"N:\a\AEG001_420_1.anibnd", @"N:\a\aeg001_420.ANIBND.dcx", "x.anibnd"], [@"N:\aeg001_420.anibnd\b.flver", "c.anibnd_old", "aeg001_420.anibnd"], ["AEG001_420.flver", "b.anibnd"]
        ];
        // Some of those that Packages wrote
        (ProjectType Game, string File)[] anibnds =
        [
            (ProjectType.DES, "des/chr/c2040.anibnd.dcx"), (ProjectType.DES, "des/chr/c2049.anibnd.dcx"), (ProjectType.DS1, "ds1/chr/c2000.anibnd"), (ProjectType.DS1, "ds1/chr/c2041.anibnd"),
            (ProjectType.DS3, "ds3/chr/c2050_b.anibnd.dcx"), (ProjectType.DS3, "ds3/asset/o000100.objbnd.dcx")
        ];
        ProjectType[] games = [ProjectType.DES, ProjectType.ER];
        int[] ids = [-1, 0, 999999, 1000000, 999999999, 1000000000, int.MaxValue];
        fixtures.Json("animation_data/names.json", new
        {
            Folder = files, Binders = binders,
            Sets = new[] { "c2041", "C2040", "c2000", "c0000", "c1230", "c123", "c12345", "x1234", "c12a4", "" }.Select(m => new
            {
                Model = m, Character = AnimationPackage.GetAnimationSetNames(AnimatedModelKind.Character, m), Asset = AnimationPackage.GetAnimationSetNames(AnimatedModelKind.Asset, m)
            }),
            Nested = containers.Select(c => new { Files = c, Index = AnimationPackage.FindNestedAnibnd(c, "Aeg001_420") is { } name ? Array.IndexOf(c, name) : -1 }),
            Animations = games.SelectMany(g => ids.SelectMany(id => new[] { "a.hkx", @"N:\x.hkx\a.hkt", "A.HKX.dcx" }.Select(n => new
            {
                Game = g.ToString(), Id = id, Name = n, Is = AnimationPackage.IsAnimationFile(g, id, n)
            }))),
            HasAnimations = anibnds.Select(a => new
            {
                Game = a.Game.ToString(), a.File, Has = AnimationPackage.ListsAnimations(a.Game, File.ReadAllBytes(Path.Join(fixtures.Directory, "animation_data/anibnds", a.File)))
            }),
            SkeletonIds = new[] { AnimationPackage.SkeletonBinderId([1, 4000000, 1000000]), AnimationPackage.SkeletonBinderId([]) },
            Supported = Enum.GetValues<ProjectType>().Where(AnimationPackage.IsSupportedGame).Select(g => g.ToString()),
            Legacy = Enum.GetValues<ProjectType>().Where(AnimationPackage.UsesLegacyBinders).Select(g => g.ToString())
        });
    }
}

#endregion

#region Rumble cameras

internal static class Sibcams
{
    private sealed record Camera(Vector3 Translation, Vector3 Rotation, (int Frame, int Position, int Rotation)[] Keys);

    public static void Write(Fixtures fixtures, int random)
    {
        var results = new List<object>();
        var values = new Values();

        void Add(string name, byte[] data)
        {
            fixtures.Bytes($"animation_data/sibcam/{name}.sibcam", data);
            var camera = SibcamData.Read(data);
            if (camera != null)
            {
                for (var frame = -1f; frame < camera.LastKeyFrame + 3; frame += 0.375f) values.Add(camera.Sample(frame / 30));
                values.Add(camera.Sample(float.NaN));
            }

            results.Add(camera == null
                ? new { File = name }
                : new { File = name, camera.LastFrame, Duration = Text.Of(camera.Duration), camera.KeyCount, camera.LastKeyFrame });
        }

        for (var i = 0; i < random; i++)
        {
            var numbers = new Numbers((ulong)i + 60);
            var points = Enumerable.Range(0, 1 + numbers.Next(8)).Select(_ => numbers.Vector(1.5f)).ToArray();
            var cameras = Enumerable.Range(0, i == 0 ? 1 : numbers.Next(4)).Select(_ =>
            {
                // Some a frame apart, out of order now and then, with flags in the indices and indices past the end
                var keys = Enumerable.Range(0, numbers.Next(7)).Select(k => (numbers.OneIn(6) ? -3 : k * (i % 2 * 4 + 1) + numbers.Next(4), Index(), Index())).ToArray();
                int Index() => numbers.Next(points.Length + 1) | (numbers.OneIn(3) ? numbers.Next(16) << 27 : 0);
                return new Camera(numbers.OneIn(3) ? Vector3.Zero : numbers.Vector(1), numbers.OneIn(3) ? Vector3.Zero : numbers.Vector(1), keys);
            }).ToArray();
            Add($"{i}_le", Build(false, points, cameras));
            Add($"{i}_be", Build(true, points, cameras));
        }

        var file = Build(false, [Vector3.One], []);
        foreach (var (name, at) in ((string, int)[])[("order", 0), ("header_4", 4), ("header_8", 8), ("version", 0xC), ("cameras", 0x18)])
        {
            var other = file.ToArray();
            other[at]++;
            Add(name, other);
        }

        fixtures.Json("animation_data/sibcam.json", results);
        fixtures.Bytes("animation_data/sibcam.bin", values.ToArray());
    }

    private static byte[] Build(bool bigEndian, Vector3[] points, Camera[] cameras)
    {
        var bw = new BinaryWriterEx(bigEndian);
        bw.WriteInt32s([1, 8, 0xC, 0x20051014, 0, 90, 0x84, cameras.Length]);
        bw.ReserveInt32("points");
        bw.WriteInt32s([0, points.Length]);
        bw.WritePattern(0x84 - (int)bw.Position, 0);
        for (var i = 0; i < cameras.Length; i++)
        {
            bw.WriteInt32s([0, 0]);
            bw.WriteInt16s([(short)i, 0]);
            bw.WriteInt32(0);
            bw.WriteInt16s([(short)(i + 1), 0]);
            bw.WriteVector3(cameras[i].Translation);
            bw.WriteVector3(cameras[i].Rotation);
            bw.WriteVector3(Vector3.One);
            bw.ReserveUInt32($"animation{i}");
            bw.WriteInt32s(new int[3 + 43]);
        }

        for (var i = 0; i < cameras.Length; i++)
        {
            bw.FillUInt32($"animation{i}", (uint)bw.Position);
            bw.WriteUInt32((uint)bw.Position + 8);
            bw.WriteInt32(cameras[i].Keys.Length);
            foreach (var (frame, position, rotation) in cameras[i].Keys) bw.WriteInt32s([frame, position, 0, 0, rotation, 0, 0, 0]);
        }

        bw.FillInt32("points", (int)bw.Position);
        foreach (var point in points) bw.WriteVector3(point);
        return bw.FinishBytes();
    }
}

#endregion
