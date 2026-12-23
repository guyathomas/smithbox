using System.Buffers.Binary;
using System.Collections;
using System.Numerics;
using System.Reflection;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;

namespace Smithbox.Parity;

/// <summary>The game file check: Havok files of each build that the games have, and the tables of these builds.</summary>
public sealed class GameReadHkx : IFixtureGenerator
{
    private const string Animation = "a000_000000.hkx", Skeleton = "skeleton.hkx";

    /// <summary>
    /// The builds, with the ID of one of the game's own compendiums that has the types of the files here, or 0 for types of their own.
    /// </summary>
    private static readonly (string Name, HavokProfile Profile, ulong Compendium, Game[] Games)[] Builds =
    [
        ("2014", HavokProfile.DS3, 0, [Game.DS3, Game.DS2S]), ("2015", HavokProfile.DS1R, 0, [Game.DS1R]),
        ("2016", HavokProfile.SDT, 0x41B6E777D90994DF, [Game.SDT]), ("2018", HavokProfile.ER, 0x45DC5F39AF7EF4FB, [Game.ER, Game.NR]),
        ("2019", HavokProfile.AC6, 0x506DBFA13745D0A1, [Game.AC6])
    ];

    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        fixtures.Json("hkx/tables.json", Tables.All());

        var group = new GameReadFixtures(fixtures, "hkx");
        var files = new Dictionary<string, Layout>();
        Layout Add(string name, HavokProfile profile, ulong compendium, Content.Kind kind, int seeds, params Game[] games)
        {
            var file = files[name] = Write(profile, compendium, kind);
            file.Path = group.File($"{name}.hkx", file.Bytes);
            foreach (var game in games) group.Add<HkxGameReader>("an animation as the Havok library writes it", game, Animation, file.Path, _ => { });
            group.Fuzz<HkxGameReader>(games[0], Animation, file.Path, Seeds(seeds));
            return file;
        }

        foreach (var (name, profile, compendium, games) in Builds)
        {
            Add(name, profile, compendium, Content.Kind.Everything, 140, games);
            Add($"{name}_usual", profile, compendium, Content.Kind.Usual, 80, games);
        }
        Walked(group, Game.ER, files["2018"]);
        Walked(group, Game.DS3, files["2014"]);
        Usual(group, files["2018_usual"]);
        Plain(group, Add("2018_plain", HavokProfile.ER, 0x3C48583554EF7E0B, Content.Kind.Plain, 60, Game.ER));
        Containers(group, files);
        Packfiles(group, files["2014"]);
        Lists(group, files["2014"], Add("2014_plain", HavokProfile.DS3, 0, Content.Kind.Plain, 40, Game.DS3));
        Tagfiles(group);
        group.Save();
    }

    /// <summary>HKX_SEEDS multiplies how many damaged files there are, for a longer search. What it writes isn't for the repository.</summary>
    private static int Seeds(int count) => count * int.Parse(Environment.GetEnvironmentVariable("HKX_SEEDS") ?? "1");

    #region Files of the Havok library

    private static Layout Write(HavokProfile profile, ulong compendium, Content.Kind kind)
    {
        var set = HavokFile.ClassSetFor(profile);
        var root = new Content(set).Root(kind, profile.Sdk == HavokSdk.Hk2014);
        if (profile.Sdk == HavokSdk.Hk2014) return Layout.OfPackfile(set, new HavokPackfileSerializer(set).Write(root));

        var dialect = HavokFile.DialectFor(profile.Sdk);
        var data = new HavokTagfileSerializer(set, dialect).Write(root);
        var types = HavokTagfileSerializer.ReadTypeDescriptions(data);
        if (compendium == 0) return Layout.OfTagfile(FewerTypes(data, types, out var known), known, profile.Sdk == HavokSdk.Hk2015 ? 0x10 : 0x18);

        var serializer = new HavokTagfileSerializer(set, dialect);
        serializer.LoadCompendium(new HavokCompendium([compendium], types.Skip(1).Select(t => set.Registry.GetType(t.Identity)).Prepend(null).ToList(), profile.Sdk));
        data = serializer.Write(root);

        // The library numbers the types as it likes, and the game's own compendium has its own numbers
        var names = Tables.Names(compendium);
        int Number(int type)
        {
            var wanted = serializer.Compendium.Types[type];
            var number = wanted == null ? 0 : Array.IndexOf(names, wanted.Name);
            return number >= 0 ? number : throw new InvalidDataException($"The compendium {compendium:X} has no {wanted.Name}.");
        }
        Renumber(data, Number);
        return Layout.OfTagfile(data, names, 0x18);
    }

    private static void Renumber(byte[] data, Func<int, int> number)
    {
        var (items, itemsEnd) = Layout.Section(data, "ITEM");
        for (var at = items + 12; at < itemsEnd; at += 12) Put(data, at, (I32(data, at) & ~0xFFFFFF) | number(I32(data, at) & 0xFFFFFF));
        // Which type a pointer has doesn't matter for what is checked, as long as there is one
        var (patches, patchesEnd) = Layout.Section(data, "PTCH");
        for (var at = patches; at + 8 < patchesEnd; at += 8 + 4 * I32(data, at + 4)) Put(data, at, 1);
    }

    /// <summary>
    /// The file with only the types of its items, by name and size. The library also writes every type that these use, which is much more, and
    /// sb-havok has such files.
    /// </summary>
    private static byte[] FewerTypes(byte[] data, IReadOnlyList<HavokType> types, out string[] names)
    {
        List<HavokType> used = [null];
        Renumber(data, number =>
        {
            if (!used.Contains(types[number])) used.Add(types[number]);
            return used.IndexOf(types[number]);
        });
        names = used.Select(t => t?.Name).ToArray();

        // A type without a size has that of its parent
        int Size(HavokType type) => type.Size > 0 || type.Parent == null ? type.Size : Size(type.Parent);
        var bodies = used.Skip(1).SelectMany((t, i) => new[] { (byte)(i + 1), (byte)0, (byte)HavokType.Optional.SizeAlign, (byte)(0x80 | Size(t) >> 8), (byte)Size(t), (byte)1 });
        byte[] Filled(params byte[] content) => [.. content, .. new byte[-content.Length & 3]];
        byte[] changed = Small.Section("TYPE",
        [
            .. Small.Section("TPTR", new byte[used.Count * 8]), .. Small.Section("TSTR", Filled(Small.Text(names[1..]))),
            .. Small.Section("TNAM", Filled([(byte)used.Count, .. Enumerable.Range(0, used.Count - 1).SelectMany(i => new[] { (byte)i, (byte)0 })])),
            .. Small.Section("TBOD", Filled([.. bodies]))
        ]);
        var (start, end) = Layout.Section(data, "TYPE");
        return Small.Section("TAG0", [.. data[8..(start - 8)], .. changed, .. data[end..]]);
    }

    /// <summary>The objects of the files, made by the names of their classes and fields because every build has classes of its own.</summary>
    private sealed class Content(IHavokClassSet set)
    {
        public const int Tracks = 8, Floats = 2;

        public enum Kind
        {
            /// <summary>A skeleton and a compressed animation with every kind of curve and root motion</summary>
            Everything,

            /// <summary>A compressed animation like most of the games' own</summary>
            Usual,

            /// <summary>A skeleton and an animation of plain transforms, with two bindings</summary>
            Plain
        }

        private object New(string identity, params (string Name, object Value)[] fields)
        {
            var type = set.Registry.GetType(identity) ?? throw new InvalidDataException($"No {identity}");
            var access = set.Instantiate(type);
            foreach (var (name, value) in fields)
            {
                var field = access.Object.GetType().GetField($"m_{name}") ?? throw new MissingFieldException($"{identity}.{name}");
                var converted = value;
                if (value is IEnumerable values && field.FieldType.IsGenericType)
                {
                    var list = (IList)Activator.CreateInstance(field.FieldType);
                    foreach (var one in values) list.Add(one);
                    converted = list;
                }
                else if (field.FieldType.IsEnum) converted = Enum.ToObject(field.FieldType, value);
                field.SetValue(access.Object, converted);
            }
            return access.Object;
        }

        private object Variant(string name, string className, object target) =>
            New("hkRootLevelContainer::NamedVariant", ("name", name), ("className", className), ("variant", target));

        private object[] Transforms(int count)
        {
            var type = set.Registry.GetType("hkaSkeleton").Fields.Last(f => f.Name == "referencePose").Type.SubType.Identity;
            return Enumerable.Range(0, count).Select(i => New(type, ("translation", new Vector4(i, 1.5f, -2, 0)),
                ("rotation", new Quaternion(0, 0, 0.25f * i, 1)), ("scale", Vector4.One))).ToArray();
        }

        public object Root(Kind kind, bool isPackfile)
        {
            if (kind == Kind.Usual) return Usual(isPackfile);
            var skeleton = New("hkaSkeleton", ("name", "Master"), ("parentIndices", new short[] { -1, 0, 1 }),
                ("bones", Enumerable.Range(0, 3).Select(i => New("hkaBone", ("name", $"Bone{i}"))).ToArray()), ("referencePose", Transforms(3)));
            var motion = New("hkaDefaultAnimatedReferenceFrame", ("up", Vector4.UnitY), ("forward", Vector4.UnitZ), ("duration", 8 / 30f),
                ("referenceFrameSamples", new[] { Vector4.Zero, Vector4.UnitX, Vector4.One }));
            var (blocks, floats) = (new[] { Curves(), new Block(MaskSize, Marks) }, new uint[2]);
            for (var i = 0; i < 2; i++) floats[i] = AddFloats(blocks[i], i == 0 ? "" : "last ");
            FloatsAt = floats[0];
            var spline = New("hkaSplineCompressedAnimation", ("type", 3), ("duration", 8 / 30f), ("numberOfTransformTracks", Tracks),
                ("numberOfFloatTracks", Floats), ("extractedMotion", motion), ("numFrames", 9), ("numBlocks", 2), ("maxFramesPerBlock", 5),
                ("maskAndQuantizationSize", MaskSize), ("blockDuration", 4 / 30f), ("blockInverseDuration", 7.5f), ("frameDuration", 1 / 30f),
                ("blockOffsets", new[] { 0u, (uint)blocks[0].Bytes.Count }), ("floatBlockOffsets", floats), ("data", blocks.SelectMany(b => b.Bytes)));
            var tracks = Enumerable.Range(0, Tracks).Select(i => (short)i).ToArray();
            object animation = spline;
            object[] bindings = [New("hkaAnimationBinding", ("originalSkeletonName", "Master"), ("animation", spline),
                ("transformTrackToBoneIndices", tracks), ("floatTrackToFloatSlotIndices", new short[] { 0, 1 }))];
            if (kind == Kind.Plain)
            {
                animation = New("hkaInterleavedUncompressedAnimation", ("type", 1), ("duration", 1 / 30f), ("numberOfTransformTracks", 2),
                    ("numberOfFloatTracks", 1), ("transforms", Transforms(4)), ("floats", new[] { 0.5f, 1 }));
                bindings = [New("hkaAnimationBinding", ("animation", animation)), New("hkaAnimationBinding", ("animation", animation))];
            }
            var container = New("hkaAnimationContainer", ("skeletons", new[] { skeleton }), ("animations", new[] { animation }), ("bindings", bindings));
            return New("hkRootLevelContainer", ("namedVariants", new[] { Variant("Merged Animation Container", "hkaAnimationContainer", container) }));
        }

        /// <summary>One block without float tracks. Nothing is in it that isn't needed, and the container has no skeleton.</summary>
        private object Usual(bool isPackfile)
        {
            var block = new Block(Tracks * 4, Marks);
            block.Head(1, 0, 1, 0, 0, 0x0F, 0);
            block.Points(5);
            block.Align(4);
            // The numbers of points make the end of formats 2 and 4 depend on their alignment
            foreach (var (format, points, degree) in new[] { (2, 6, 2), (3, 7, 2), (4, 6, 2) })
            {
                block.Head(format, 0, format, 0, 0, 0xF0, 0);
                block.Rotation($"usual {format}", format, points, degree);
            }
            block.Head(5, 0, 1, 0, 0, 0, 0x70);
            block.Knots("usual scale", 5, 2);
            block.Values("usual scale", 6);
            block.Points(15);
            block.Align(4);
            block.Head(6, 0, 1, 0, 0x07, 0xF0, 0);
            block.Values("usual position", 3);
            block.Rotation("usual 1", 1, 9, 3);
            block.Head(7, 0, 1, 0, 0, 0, 0x07);
            block.Values("usual still scale", 3);

            var spline = New("hkaSplineCompressedAnimation", ("type", 3), ("duration", 0.3f), ("numberOfTransformTracks", Tracks), ("numFrames", 10), ("numBlocks", 1),
                ("maxFramesPerBlock", 256), ("maskAndQuantizationSize", Tracks * 4), ("blockDuration", 8.5f), ("blockInverseDuration", 1 / 8.5f), ("frameDuration", 1 / 30f),
                ("blockOffsets", new[] { 0u }), ("floatBlockOffsets", new[] { (uint)block.Bytes.Count }), ("data", block.Bytes));
            var binding = New("hkaAnimationBinding", ("originalSkeletonName", "Master"), ("animation", spline),
                ("transformTrackToBoneIndices", Enumerable.Range(0, Tracks).Select(i => (short)i).ToArray()));
            var container = New("hkaAnimationContainer", ("animations", new[] { spline }), ("bindings", new[] { binding }));
            List<object> variants = [Variant("Merged Animation Container", "hkaAnimationContainer", container)];
            // The compendiums of the other builds don't have this class
            if (isPackfile) variants.Insert(0, Variant("Resource Data", "hkMemoryResourceContainer", New("hkMemoryResourceContainer")));
            return New("hkRootLevelContainer", ("namedVariants", variants));
        }

        // Where things are in the first block. The second has nothing but floats, which are "last .." here.
        public static readonly Dictionary<string, int> Marks = [];
        public static int MaskSize => Tracks * 4 + 4;
        public static uint FloatsAt { get; private set; }

        /// <summary>One block: a track without values, one that doesn't move, and one with curves for each format of rotations.</summary>
        private static Block Curves()
        {
            var block = new Block(MaskSize, Marks);
            block.Head(1, 0, 1, 0, 0x07, 0x0F, 0x07);
            block.Values("still", 3);
            block.Points(5);
            block.Values("still scale", 3);
            block.Align(4);
            for (var format = 0; format < 6; format++)
            {
                // X and z move, y doesn't
                var (points, degree, wide) = (4 + format, 1 + format % 3, format % 2);
                block.Head(2 + format, wide, format, 1 - wide, 0x52, 0xF0, 0x70);
                block.Knots($"position {format}", points, degree);
                block.Values($"position {format}", 5);
                block.Points(points * 2 * (1 + wide));
                block.Align(4);
                block.Rotation($"rotation {format}", format, points, degree);
                block.Knots($"scale {format}", points, degree);
                block.Values($"scale {format}", 6);
                block.Points(points * 3 * (2 - wide));
                block.Align(4);
            }
            return block;
        }

        /// <summary>A float that doesn't change and a curve. Gives where they are.</summary>
        private static uint AddFloats(Block block, string mark)
        {
            var at = (uint)block.Bytes.Count;
            block.Bytes[Tracks * 4] = 0x01;
            block.Bytes[Tracks * 4 + 1] = 0x12;
            block.Values($"{mark}float", 1);
            block.Knots($"{mark}float", 5, 2);
            block.Values($"{mark}float curve", 2);
            block.Points(10);
            block.Align(16);
            return at;
        }
    }

    /// <summary>The curves of one block, behind the bytes that say which ones a track has.</summary>
    private sealed class Block(int headers, Dictionary<string, int> marks)
    {
        private static readonly int[] Sizes = [4, 5, 6, 3, 2, 16], Alignments = [4, 1, 2, 1, 2, 4];

        public readonly List<byte> Bytes = [.. new byte[headers]];

        public void Head(int track, int position, int rotation, int scale, byte positions, byte rotations, byte scales) =>
            (Bytes[track * 4], Bytes[track * 4 + 1], Bytes[track * 4 + 2], Bytes[track * 4 + 3]) =
            ((byte)(position | rotation << 2 | scale << 6), positions, rotations, scales);

        public void Align(int to) { while (Bytes.Count % to != 0) Bytes.Add(0); }

        public void Knots(string mark, int points, int degree)
        {
            Mark($"{mark} points");
            Bytes.AddRange([(byte)(points - 1), 0, (byte)degree]);
            Mark($"{mark} knots");
            for (var i = 0; i < points + degree + 1; i++) Bytes.Add((byte)Math.Clamp(i - degree, 0, points - degree));
        }

        public void Values(string mark, int count)
        {
            Align(4);
            Mark($"{mark} values");
            for (var i = 0; i < count; i++) Bytes.AddRange(BitConverter.GetBytes(i + 0.5f));
        }

        public void Points(int count) { for (var i = 0; i < count; i++) Bytes.Add((byte)(i * 37)); }

        public void Rotation(string mark, int format, int points, int degree)
        {
            Knots(mark, points, degree);
            Align(Alignments[format]);
            Points(points * Sizes[format]);
            Align(4);
        }

        private void Mark(string mark) => marks[mark] = Bytes.Count;
    }

    /// <summary>Where the objects of a file are, to change them. Positions are from the start of the file.</summary>
    private sealed class Layout
    {
        public string Path;
        public byte[] Bytes;
        public bool Packfile;
        public int Base;

        /// <summary>Where the objects start</summary>
        public int Data;

        /// <summary>Every object, and the lists of a tagfile, with their class</summary>
        public List<(string Class, int At)> Objects;

        /// <summary>The list of items, or the first list of pointers of a packfile</summary>
        public int Items;

        public static Layout OfTagfile(byte[] data, string[] types, int baseSize)
        {
            var layout = new Layout { Bytes = data, Base = baseSize, Data = Section(data, "DATA").Start, Items = Section(data, "ITEM").Start };
            layout.Objects = Enumerable.Range(0, (Section(data, "ITEM").End - layout.Items) / 12).Select(i =>
                (types[I32(data, layout.Items + i * 12) & 0xFFFFFF], layout.Data + I32(data, layout.Items + i * 12 + 4))).ToList();
            return layout;
        }

        public static Layout OfPackfile(IHavokClassSet set, byte[] data)
        {
            var serializer = new HavokPackfileSerializer(set);
            serializer.Read(data);
            var header = Header(data, I32(data, 0x18));
            var start = I32(data, header + 0x14);
            return new Layout
            {
                Bytes = data, Packfile = true, Base = 0x10, Data = start, Items = start + I32(data, header + 0x18),
                Objects = serializer.LastObjects.OrderBy(o => o.Key).Select(o => (set.Registry.GetType(o.Value.GetType()).Name, start + (int)o.Key)).ToList()
            };
        }

        /// <summary>Where the header of a packfile's section is</summary>
        public static int Header(byte[] data, int section) => 0x40 + BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(0x3E)) + section * 0x40;

        /// <summary>The content of a tagfile's section, which can be inside another</summary>
        public static (int Start, int End) Section(byte[] data, string id)
        {
            for (var at = 0;;)
            {
                var found = Encoding.ASCII.GetString(data, at + 4, 4);
                if (found == id) return (at + 8, at + (int)(BinaryPrimitives.ReadUInt32BigEndian(data.AsSpan(at)) & 0x3FFFFFFF));
                at = found is "TAG0" or "INDX" ? at + 8 : at + (int)(BinaryPrimitives.ReadUInt32BigEndian(data.AsSpan(at)) & 0x3FFFFFFF);
            }
        }

        public int Object(string type) => Objects.First(o => o.Class == type).At;

        /// <summary>A field behind hkReferencedObject</summary>
        public int Field(string type, int at) => Object(type) + Base + at;

        /// <summary>What the pointer or list at a position leads to</summary>
        public int Target(int at) => Packfile ? Data + I32(Bytes, Entry(at) + (IsLocal(at) ? 4 : 8)) : Data + I32(Bytes, Item(at) + 4);

        private int Item(int at) => Items + 12 * I32(Bytes, at);

        /// <summary>Changes how many a list has</summary>
        public void Count(byte[] data, int at, int count) => Put(data, Packfile ? at + 8 : Item(at) + 8, count);

        /// <summary>Changes where a pointer or list leads to</summary>
        public void Move(byte[] data, int at, int by)
        {
            var place = Packfile ? Entry(at) + (IsLocal(at) ? 4 : 8) : Item(at) + 4;
            Put(data, place, I32(data, place) + by);
        }

        /// <summary>Moves a list to the end of a packfile's objects, where it only just fits, or goes past it by some bytes</summary>
        public void Last(byte[] data, int at, int size, int past = 0)
        {
            var end = I32(Bytes, Header(Bytes, I32(Bytes, 0x18)) + 0x18);
            Put(data, Entry(at) + (IsLocal(at) ? 4 : 8), end - I32(Bytes, at + 8) * size + past);
        }

        /// <summary>Takes a pointer away</summary>
        public void Clear(byte[] data, int at)
        {
            if (!Packfile)
            {
                Put(data, at, 0);
                return;
            }
            Put(data, Entry(at), -1);
        }

        /// <summary>Takes the content of a list away</summary>
        public void Empty(byte[] data, int at)
        {
            Clear(data, at);
            if (Packfile) Count(data, at, 0);
        }

        /// <summary>Leaves a number where the file doesn't say that there is a pointer</summary>
        public void Unlist(byte[] data, int at)
        {
            if (Packfile) Put(data, Entry(at), -1);
            else Put(data, Entry(at), I32(data, Entry(Object("hkRootLevelContainer"))));
            Put(data, at, 5);
        }

        private bool IsLocal(int at)
        {
            var header = Header(Bytes, I32(Bytes, 0x18));
            return Entry(at) < Data + I32(Bytes, header + 0x1C);
        }

        /// <summary>Where the file lists the pointer</summary>
        public int Entry(int at)
        {
            if (!Packfile)
            {
                var (patches, end) = Section(Bytes, "PTCH");
                for (var block = patches; block + 8 < end;)
                {
                    var count = I32(Bytes, block + 4);
                    for (block += 8; count > 0; count--, block += 4)
                        if (I32(Bytes, block) == at - Data) return block;
                }
            }
            else
            {
                var header = Header(Bytes, I32(Bytes, 0x18));
                for (var entry = Items; entry < Data + I32(Bytes, header + 0x1C); entry += 8)
                    if (I32(Bytes, entry) == at - Data) return entry;
                for (var entry = Data + I32(Bytes, header + 0x1C); entry < Data + I32(Bytes, header + 0x20); entry += 12)
                    if (I32(Bytes, entry) == at - Data) return entry;
            }
            throw new InvalidDataException($"No pointer at {at:X}");
        }
    }

    private static int I32(byte[] data, int at) => BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(at));

    private static void Put(byte[] data, int at, int value) => BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(at), value);

    private static void Put(byte[] data, int at, float value) => BinaryPrimitives.WriteSingleLittleEndian(data.AsSpan(at), value);

    #endregion

    #region Skeletons and animations

    /// <summary>
    /// What the game follows inside a file. The rules are the same for each build, so a packfile only gets those that need its pointers, or that
    /// its game has in another way.
    /// </summary>
    private static void Walked(GameReadFixtures group, Game game, Layout file)
    {
        const string root = "hkRootLevelContainer", container = "hkaAnimationContainer", skeleton = "hkaSkeleton", binding = "hkaAnimationBinding",
            spline = "hkaSplineCompressedAnimation", motion = "hkaDefaultAnimatedReferenceFrame";
        void As(string name, string saveAs, Action<byte[]> edit) => group.Add<HkxGameReader>(name, game, saveAs, file.Path, edit);
        void Both(string name, Action<byte[]> edit) => As(name, Animation, edit);
        void Tag(string name, Action<byte[]> edit) { if (!file.Packfile) As(name, Animation, edit); }
        int skeletons = file.Field(container, 0), animations = file.Field(container, 0x10), bindings = file.Field(container, 0x20);

        void OtherRoot(byte[] d)
        {
            if (file.Packfile) Put(d, 0x1C, file.Object(container) - file.Data);
            else d.AsSpan(file.Items + 12 * file.Objects.FindIndex(o => o.Class == container), 12).CopyTo(d.AsSpan(file.Items + 12));
        }
        var variants = file.Object(root);
        foreach (var name in file.Packfile ? new[] { Animation } : [Animation, Skeleton, "h000000.hkx"])
        {
            As("another first object", name, OtherRoot);
            As("no container", name, d => file.Count(d, variants, 0));
        }
        Tag("a variant without an object", d => file.Clear(d, file.Target(variants) + 0x10));
        As("no skeleton", Skeleton, d => file.Empty(d, skeletons));
        As("an empty skeleton", Skeleton, d => file.Clear(d, file.Target(skeletons)));
        Both("no animation and no skeleton", d => { file.Empty(d, animations); file.Empty(d, skeletons); });
        Both("an empty animation", d => file.Clear(d, file.Target(animations)));
        Both("no binding", d => file.Empty(d, bindings));
        Both("an empty binding", d => file.Clear(d, file.Target(bindings)));
        if (!file.Packfile) As("an empty binding", "h000000.hkx", d => file.Clear(d, file.Target(bindings)));
        Both("a pointer that the file doesn't list", d => file.Unlist(d, file.Target(bindings)));

        int parents = file.Field(skeleton, 0x08), bones = file.Field(skeleton, 0x18), pose = file.Field(skeleton, 0x28);
        Tag("no bones, and transforms that aren't aligned", d => { file.Count(d, bones, 0); file.Move(d, pose, -8); });
        Tag("fewer parents and transforms than bones", d => { file.Count(d, parents, 2); file.Count(d, pose, 1); d[file.Target(parents) + 4] = 2; });
        Tag("transforms that aren't aligned", d => file.Move(d, pose, -8));
        Tag("a bone before its parent, and one that is its own", d => d[file.Target(parents) + 2] = d[file.Target(parents) + 4] = 2);

        // The first binding with the compressed animation
        Both("a binding without animation", d => file.Clear(d, file.Field(binding, 0x08)));
        Tag("fewer bones and slots than tracks", d => { file.Count(d, file.Field(binding, 0x10), 1); file.Count(d, file.Field(binding, 0x20), 1); });
        Tag("no bones for the tracks", d => file.Count(d, file.Field(binding, 0x10), 0));
        // Half a frame and 0.001 more or less than the frames take is fine
        foreach (var seconds in new[] { float.NaN, 0.2838f, 0.2853f, float.PositiveInfinity, -1e-9f })
            Tag($"{seconds} seconds", d => Put(d, file.Field(spline, 0x04), seconds));
        Tag("marked as quantized", d => Put(d, file.Field(spline, 0), 4));
        Tag("a negative number of tracks", d => { Put(d, file.Field(spline, 0x08), -1); Put(d, file.Field(spline, 0x0C), int.MinValue); });
        Tag("a negative number of float tracks", d => Put(d, file.Field(spline, 0x0C), -1));

        int samples = file.Object(motion) + 0x48, length = file.Object(motion) + 0x40;
        void MoveMotion(byte[] d)
        {
            Array.Copy(d, file.Object(motion), d, file.Object(motion) + 8, 0x58);
            file.Move(d, file.Field(spline, 0x10), 8);
            Put(d, file.Entry(samples), samples - file.Data + 8);
        }
        Tag("root motion without samples, which isn't aligned", d => { MoveMotion(d); file.Count(d, samples, 0); file.Move(d, samples, -4); });
        Tag("root motion with one sample, whose object isn't aligned", d => { Put(d, length, 0.05f); MoveMotion(d); file.Count(d, samples, 1); });
        Tag("root motion with one sample and no length", d => { file.Count(d, samples, 1); Put(d, length, 0); });
        Tag("root motion that isn't aligned", d => file.Move(d, samples, -4));
        Tag("longer root motion with a sample that is no number", d => { Put(d, length, 0.76543f); Put(d, file.Target(samples), float.NaN); });
        // The animation is 0.26667 s long, so 0.00127 s more are fine
        Tag("root motion that is as long, with no number behind it", d => { Put(d, length, 0.26792f); file.Count(d, samples, 2); Put(d, file.Target(samples) + 0x20, float.NaN); });
        Tag("root motion that is a little longer", d => Put(d, length, 0.26796f));

        foreach (var frames in new[] { 0, 1, 2 }) Tag($"{frames} frames", d => Put(d, file.Field(spline, 0x28), frames));
        Tag("the lowest number of frames", d => Put(d, file.Field(spline, 0x28), int.MinValue));
        Tag("more frames than the blocks have", d => Put(d, file.Field(spline, 0x28), 10));
        foreach (var most in new[] { 1, 2, 257, int.MinValue }) Tag($"blocks of {most} frames", d => Put(d, file.Field(spline, 0x30), most));
        Tag("no blocks", d => Put(d, file.Field(spline, 0x2C), 0));
        Tag("more blocks than offsets", d => Put(d, file.Field(spline, 0x2C), 3));
        Tag("fewer float offsets than blocks", d => file.Count(d, file.Field(spline, 0x58), 1));
        Tag("another block duration", d => Put(d, file.Field(spline, 0x3C), 7.4f));
        Tag("no frame duration", d => Put(d, file.Field(spline, 0x40), 0f));
        Tag("a small header of the blocks", d => Put(d, file.Field(spline, 0x34), Content.Tracks * 4 + 1));
        Tag("a block past the end", d => Put(d, file.Target(file.Field(spline, 0x48)) + 4, 0x10000));
        Tag("less than no data", d =>
        {
            // Only an item without a kind can have a wrong count
            var item = file.Items + 12 * I32(d, file.Field(spline, 0x88));
            d[item + 3] = 0;
            Put(d, item + 8, -0x30);
        });

        var data = file.Target(file.Field(spline, 0x88));
        int At(string mark) => data + Content.Marks[mark];
        foreach (var (kind, value) in new[] { ("position", 2), ("rotation", 6 << 2), ("scale", 2 << 6) })
            Tag($"an unknown compression of a {kind}", d => d[data + 8] = (byte)value);
        Tag("an unknown compression of a float", d => d[data + Content.Tracks * 4 + 1] = 0x14);
        Tag("values where there are none", d => d[data + 1] = 0x77);
        Tag("a wrong start of the floats", d => Put(d, file.Target(file.Field(spline, 0x58)), (int)Content.FloatsAt - 0x20));
        Tag("a wrong start of a single float", d => { Put(d, file.Field(spline, 0x0C), 1); Put(d, file.Target(file.Field(spline, 0x58)), (int)Content.FloatsAt - 0x20); });
        Tag("floats that start past the end", d => Put(d, file.Target(file.Field(spline, 0x58)), 0x7FFFFFFF));
        // A value that doesn't change and five points of one byte each, up to the end of the data
        Tag("a float curve of 8 bits", d =>
        {
            var block = I32(d, file.Target(file.Field(spline, 0x48)) + 4);
            d[data + block + Content.Tracks * 4 + 1] = 0x11;
            file.Count(d, file.Field(spline, 0x88), block + Content.Marks["last float curve values"] + 4 + 8);
        });
        Tag("data that ends in the head of a curve", d => file.Count(d, file.Field(spline, 0x88), Content.Marks["rotation 2 points"] + 3));
        Tag("blocks that overlap", d => Put(d, file.Target(file.Field(spline, 0x48)) + 4, (int)Content.FloatsAt + 8));
        Tag("not enough data", d => file.Count(d, file.Field(spline, 0x88), Content.Marks["scale 5 values"] + 8));
        Tag("values that are no numbers", d => { Put(d, At("still values") + 4, float.NegativeInfinity); Put(d, At("float curve values"), float.NaN); });
        Both("a curve of degree 0", d => d[At("rotation 2 points") + 2] = 0);
        Both("a float curve of degree 4", d => d[At("float points") + 2] = 4);
        Tag("a curve with too few points", d => d[At("position 1 points")] = 1);
        Tag("a curve with too many points", d => d[At("scale 4 points") + 1] = 0x10);
        Tag("a rotation with too many points", d => d[At("rotation 5 points") + 1] = 0x01);
        Tag("knots that go backwards", d => d[At("scale 3 knots") + 5] = 0);
    }

    /// <summary>What shows only in an animation with one block, no float tracks and nothing that isn't needed.</summary>
    private static void Usual(GameReadFixtures group, Layout file)
    {
        const string spline = "hkaSplineCompressedAnimation";
        void Add(string name, Action<byte[]> edit) => group.Add<HkxGameReader>($"usual: {name}", Game.ER, Animation, file.Path, edit);
        int data = file.Field(spline, 0x88), size = I32(file.Bytes, file.Items + 12 * I32(file.Bytes, data) + 8);
        foreach (var start in new[] { 0x10, 0x7FFFFFFF }) Add($"floats at 0x{start:X}, but none", d => Put(d, file.Target(file.Field(spline, 0x58)), start));
        Add("the last byte is missing", d => file.Count(d, data, size - 1));
        // Format 3 needs no alignment, which shows only without the padding behind its 7 points of 3 bytes
        Add("data that ends right behind a curve", d => file.Count(d, data, Content.Marks["usual 3 knots"] + 10 + 21));
        Add("nothing behind the head of the block", d => file.Count(d, data, Content.Tracks * 4));
    }

    /// <summary>What the game follows of an animation that isn't compressed</summary>
    private static void Plain(GameReadFixtures group, Layout file)
    {
        const string plain = "hkaInterleavedUncompressedAnimation";
        void Add(string name, Action<byte[]> edit) => group.Add<HkxGameReader>($"plain: {name}", Game.ER, Animation, file.Path, edit);
        int transforms = file.Field(plain, 0x28), floats = file.Field(plain, 0x38);
        Add("one binding", d => file.Count(d, file.Field("hkaAnimationContainer", 0x20), 1));
        Add("no tracks", d => { Put(d, file.Field(plain, 0x08), 0); Put(d, file.Field(plain, 0x0C), 0); });
        Add("one track and no floats", d => { Put(d, file.Field(plain, 0x08), 1); Put(d, file.Field(plain, 0x0C), 0); });
        Add("only floats", d => Put(d, file.Field(plain, 0x08), 0));
        Add("no frames", d => file.Count(d, transforms, 1));
        Add("no frames of floats", d => { Put(d, file.Field(plain, 0x08), 0); Put(d, file.Field(plain, 0x0C), 3); });
        Add("part of a frame and not enough floats", d => { file.Count(d, transforms, 3); Put(d, file.Field(plain, 0x0C), 3); });
        Add("transforms that aren't aligned", d => file.Move(d, transforms, -8));
    }

    /// <summary>What depends on more than the build: the first generation, names, and files that aren't of the game's kind.</summary>
    private static void Containers(GameReadFixtures group, Dictionary<string, Layout> files)
    {
        void Add(string name, Game game, string saveAs, string path, Action<byte[]> edit = null) => group.Add<HkxGameReader>(name, game, saveAs, path, edit ?? (_ => { }));
        var old = files["2015"];
        Add("no container", Game.DS1R, Animation, old.Path, d => old.Count(d, old.Object("hkRootLevelContainer"), 0));
        Add("a curve of degree 0", Game.DS1R, Animation, old.Path, d => d[old.Target(old.Field("hkaSplineCompressedAnimation", 0x88)) + Content.Marks["rotation 2 points"] + 2] = 0);

        // Which names are animations and skeletons
        var er = files["2018"];
        foreach (var name in new[] { "A1_2.HKX", "a1_.hkx", "xa1_2.hkx", "a1_2.hkx.dcx", "a٣_2.hkx", "SKELETON.hkx", "a_skeleton.hkx" })
            Add($"named {name}", Game.ER, name, er.Path, d => er.Count(d, er.Object("hkRootLevelContainer"), 0));

        const string havok = "sb-havok";
        foreach (var name in new[] { Animation, Skeleton, "h000000.hkx" })
            Add("a compendium that isn't one of the game's", Game.ER, name, $"{havok}/tagfile/er_uses_compendium.hkx");
        foreach (var (file, game) in new[] { ("ds1r", Game.DS1R), ("sdt", Game.SDT), ("er", Game.ER), ("ac6", Game.AC6) })
        {
            Add("many classes", game, Skeleton, $"{havok}/tagfile/{file}.hkx");
            Add("types without bodies", game, Skeleton, $"{havok}/tagfile/{file}_no_bodies.hkx");
            Add("a compendium", game, "c0000.compendium", $"{havok}/tagfile/{file}_compendium.hkx");
        }
        Add("extra values of fields", Game.AC6, Skeleton, $"{havok}/tagfile/ac6_extra.hkx");
        // Files of the other builds
        foreach (var (game, build) in new[]
        {
            (Game.ER, "2014"), (Game.SDT, "2015"), (Game.AC6, "2018"), (Game.DS1R, "2014"), (Game.DS3, "2018"), (Game.DS2S, "2015"), (Game.DS2, "2014"), (Game.DS2, "2018")
        })
            Add($"a file of {build}", game, Animation, files[build].Path);
        foreach (var file in new[] { "ds2", "bb", "ds3_big_endian", "ds3_small", "des" })
            Add("another packfile", Game.DS3, Animation, $"{havok}/packfile/{file}.hkx");
        Add("no Havok file", Game.ER, Animation, er.Path, d => d[4] = 0);

        group.Fuzz<HkxGameReader>(Game.SDT, Skeleton, $"{havok}/tagfile/sdt_small.hkx", Seeds(60));
        group.Fuzz<HkxGameReader>(Game.AC6, Skeleton, $"{havok}/tagfile/ac6_extra.hkx", Seeds(60));
        group.Fuzz<HkxGameReader>(Game.NR, "c0000.compendium", $"{havok}/tagfile/nr_partial_compendium.hkx", Seeds(60));
        group.Fuzz<HkxGameReader>(Game.DS3, Skeleton, $"{havok}/packfile/ds3_small.hkx", Seeds(60));
    }

    #endregion

    #region Packfiles

    private static void Packfiles(GameReadFixtures group, Layout file)
    {
        void Add(string name, Action<byte[]> edit) => group.Add<HkxGameReader>(name, Game.DS3, Animation, file.Path, edit);
        foreach (var length in new[] { 8, 0x3F, 0x40 }) group.Add<HkxGameReader>($"the first {length} bytes", Game.DS3, Animation, file.Path, d => d[..length]);
        var header = Layout.Header(file.Bytes, I32(file.Bytes, 0x18));
        var names = Layout.Header(file.Bytes, 0);
        int locals = file.Items, globals = file.Data + I32(file.Bytes, header + 0x1C), classes = file.Data + I32(file.Bytes, header + 0x20);
        int size = locals - file.Data, namesSize = I32(file.Bytes, names + 0x18);
        void Names(byte[] d, int by, params int[] fields) { foreach (var at in fields) Put(d, names + at, I32(d, names + at) + by); }

        Add("another second number", d => d[4] = 0);
        Add("32-bit pointers", d => d[0x10] = 4);
        Add("format version 9", d => d[0x0C] = 9);
        Add("another Havok version and a class that isn't known", d => { d[0x2B] = (byte)'5'; d[I32(d, names + 0x14) + I32(d, classes + 8)] = (byte)'X'; });
        Add("a Havok version without end", d => d.AsSpan(0x28, 0x14).Fill((byte)'9'));
        Add("no sections", d => Put(d, 0x14, 0));
        Add("one section", d => { Put(d, 0x14, 1); Put(d, 0x18, 0); });
        Add("more sections than fit", d => Put(d, 0x14, d.Length / 0x40 + 1));
        Add("objects in a section that isn't there", d => Put(d, 0x18, 3));
        Add("objects in section -1", d => Put(d, 0x18, -1));
        Add("a section past the end", d => Put(d, header + 0x2C, 0x7FFFFFFF));
        Add("parts of a section in another order", d => Put(d, header + 0x1C, 0));
        Add("names that don't fill 16 bytes", d => Names(d, -8, 0x18, 0x1C, 0x20, 0x24, 0x2C));
        Add("names that don't fill 16 bytes, and no objects", d =>
        {
            Names(d, -8, 0x18, 0x1C, 0x20, 0x24, 0x2C);
            d.AsSpan(header + 0x18, 0x18).Clear();
        });
        Add("something behind the names", d => Names(d, -4, 0x18, 0x1C, 0x20, 0x24));
        Add("a list behind the names", d => { Names(d, -16, 0x18, 0x1C); d.AsSpan(I32(d, names + 0x14) + namesSize - 16, 12).Clear(); });
        Add("a name without end", d =>
        {
            Put(d, names + 0x14, d.Length - namesSize);
            Put(d, classes + 8, namesSize - 1);
            d[^1] = (byte)'x';
        });
        Add("the first object at the end", d => Put(d, 0x1C, size));
        Add("pointers at and to the end", d => { Put(d, locals, size - 8); Put(d, locals + 12, size); Put(d, globals + 8, size); });
        Add("a pointer outside", d => Put(d, locals, size - 7));
        Add("a pointer at a negative place", d => Put(d, locals, -2));
        Add("a pointer that leads outside", d => Put(d, locals + 4, size + 1));
        Add("a pointer that leads to -1", d => Put(d, locals + 4, -1));
        Add("a link outside", d => Put(d, globals, 0x100000));
        Add("a link into a section that isn't there", d => Put(d, globals + 4, 3));
        Add("a link into section -1", d => Put(d, globals + 4, -1));
        Add("a link that leads outside", d => Put(d, globals + 8, size + 1));
        Add("an object outside", d => Put(d, classes, 0x100000));
        Add("a class name in a section that isn't there", d => Put(d, classes + 4, 7));
        Add("a class name outside", d => Put(d, classes + 8, namesSize));
        Add("a class the game doesn't have", d => d[I32(d, names + 0x14) + I32(d, classes + 8)] = 0xC3);
        // Nothing is read behind the first wrong entry of a list
        Add("wrong entries in every list", d =>
        {
            foreach (var at in new[] { locals, locals + 8, globals, globals + 12, classes, classes + 12 }) Put(d, at, -2);
            Put(d, 0x1C, size);
        });
        Add("every list leads outside", d => { foreach (var at in new[] { locals + 4, locals + 12, globals + 4, globals + 16, classes + 4, classes + 16 }) Put(d, at, -1); });
        Add("two links into another section", d => { foreach (var at in new[] { globals + 4, globals + 8, globals + 16, globals + 20 }) Put(d, at, 0); });

        // The object is then found by the class name beside it
        var container = file.Object("hkaAnimationContainer");
        var variant = file.Target(file.Object("hkRootLevelContainer"));
        void NoClass(byte[] d)
        {
            for (var at = classes; at < file.Data + I32(d, header + 0x24); at += 12)
                if (I32(d, at) == container - file.Data) Put(d, at, -1);
        }
        Add("a container without class", NoClass);
        Add("a container without class or name of it", d => { NoClass(d); d[file.Target(variant + 8)] = (byte)'x'; });
        Add("a container without class or place for its name", d => { NoClass(d); file.Clear(d, variant + 8); });
        Add("a list without place", d => file.Clear(d, file.Field("hkaAnimationContainer", 0x20)));
        Add("a list with a negative length", d => file.Count(d, file.Field("hkaAnimationContainer", 0x20), -1));
    }

    /// <summary>Lists at the end of a packfile's objects, where they fit or have one entry too many</summary>
    private static void Lists(GameReadFixtures group, Layout everything, Layout plain)
    {
        const string container = "hkaAnimationContainer", skeleton = "hkaSkeleton", spline = "hkaSplineCompressedAnimation",
            transforms = "hkaInterleavedUncompressedAnimation", binding = "hkaAnimationBinding";
        void Add(string name, Layout file, params (int At, int Size)[] lists)
        {
            group.Add<HkxGameReader>($"{name} at the end", Game.DS3, Animation, file.Path, d => { foreach (var (at, size) in lists) file.Last(d, at, size); });
            group.Add<HkxGameReader>($"{name} past the end", Game.DS3, Animation, file.Path, d => { foreach (var (at, size) in lists) file.Last(d, at, size, size); });
        }
        Add("variants", everything, (everything.Object("hkRootLevelContainer"), 0x18));
        Add("the lists of the container", everything, (everything.Field(container, 0), 8), (everything.Field(container, 0x10), 8), (everything.Field(container, 0x20), 8));
        Add("bones and curves", everything, (everything.Field(skeleton, 0x08), 2), (everything.Field(skeleton, 0x18), 0x10), (everything.Field(skeleton, 0x28), 0x30),
            (everything.Field(binding, 0x10), 2), (everything.Field(binding, 0x20), 2), (everything.Object("hkaDefaultAnimatedReferenceFrame") + 0x48, 0x10),
            (everything.Field(spline, 0x48), 4), (everything.Field(spline, 0x58), 4), (everything.Field(spline, 0x88), 1));
        Add("transforms", plain, (plain.Field(transforms, 0x28), 0x30), (plain.Field(transforms, 0x38), 4));
    }

    #endregion

    #region Tagfiles by hand

    /// <summary>A tagfile with one empty hkRootLevelContainer, or a compendium, whose sections can be anything.</summary>
    private sealed record Small(string Version, bool Old = false)
    {
        /// <summary>Filling keeps what follows the types at its place, so that a change of them doesn't change the rest of the file, which would make the fixtures long</summary>
        private const int TypesSize = 0xE8, BeforeIndex = 0x138;

        public string Kind = "TAG0";
        public List<(string Id, byte[] Data)> Top = [], Types = [], Index = [];

        public static byte[] Text(params string[] strings) => Encoding.Latin1.GetBytes(string.Concat(strings.Select(s => s + "\0")));

        public static byte[] Words(params int[] values) => [.. values.SelectMany(BitConverter.GetBytes)];

        /// <summary>With the usual content: four types, their hashes, and three items of which the second is the root.</summary>
        public Small Fill()
        {
            Types =
            [
                ("TSTR", Text("hkRootLevelContainer", "hkArray", "int", "tT", "vN")), ("FSTR", Text("namedVariants", "size")),
                (Old ? "TBOD" : "TBDY", [1, 0, 0x29, 0x10, 16, 8, 1, 0, 0, 0, 2, 2, 0, 0x2B, 0, 3, 16, 8, 1, 1, 0, 0, 3, 3, 0, 0x0D, 0x84, 0x04, 1, 4, 4, 0, 0]),
                (Old ? "TNAM" : "TNA1", [4, 0, 0, 1, 2, 3, 3, 4, 0x81, 0x00, 2, 0]), ("THSH", [1, 3, .. BitConverter.GetBytes(0xF2226812)]), ("TPTR", new byte[4 * 8])
            ];
            Index = [("ITEM", Words(0, 0, 0, 0x10000001, 0, 1, 0x20000002, 16, 1)), ("PTCH", Words(2, 1, 0))];
            Top = [("SDKV", Encoding.ASCII.GetBytes(Version)), ("DATA", Words(2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)), ("TYPE", null), ("INDX", null)];
            return this;
        }

        public byte[] Write()
        {
            var top = Top.Select(s => (s.Id, Data: s.Data ?? (s.Id == "TYPE" ? All(Fill(Types, TypesSize)) : All(Index)))).ToList();
            var index = top.Count > 0 && top[^1].Id == "INDX" ? top[^1..] : [];
            return Section(Kind, All([.. index.Count > 0 ? Fill(top[..^1], BeforeIndex) : top, .. index]));
        }

        private static List<(string Id, byte[] Data)> Fill(List<(string Id, byte[] Data)> sections, int size)
        {
            var left = size - sections.Sum(s => s.Data.Length + 8);
            return left < 8 || sections.Any(s => s.Id == "TPAD") ? sections : [.. sections, ("TPAD", new byte[left - 8])];
        }

        private static byte[] All(IEnumerable<(string Id, byte[] Data)> sections) => [.. sections.SelectMany(s => Section(s.Id, s.Data))];

        public static byte[] Section(string id, byte[] data)
        {
            var header = new byte[8];
            BinaryPrimitives.WriteUInt32BigEndian(header, (uint)data.Length + 8 | 0x40000000);
            Encoding.Latin1.GetBytes(id).CopyTo(header, 4);
            return [.. header, .. data];
        }

        public void Set(string id, params byte[] data)
        {
            foreach (var list in new[] { Top, Types, Index })
                if (list.FindIndex(s => s.Id == id) is var at and >= 0) list[at] = (id, data);
        }

        public void Remove(string id)
        {
            foreach (var list in new[] { Types, Index }) list.RemoveAll(s => s.Id == id);
            // Filling in its place is as good as nothing
            if (Top.FindIndex(s => s.Id == id) is var at and >= 0) Top[at] = ("TPAD", Top[at].Data ?? All(Fill(Types, TypesSize)));
        }
    }

    private static void Tagfiles(GameReadFixtures group)
    {
        Small New(Game game) => game switch
        {
            Game.SDT => new Small("20160200").Fill(),
            Game.DS1R => new Small("20150100", true).Fill(),
            Game.AC6 => new Small("20190100").Fill(),
            _ => new Small("20180100").Fill(),
        };
        Game[] all = [Game.ER, Game.AC6, Game.SDT, Game.DS1R];
        var paths = all.ToDictionary(g => g, g => group.File($"small_{g.ToString().ToLowerInvariant()}.hkx", New(g).Write()));
        string Without(string id, int size)
        {
            var small = New(Game.ER);
            small.Set(id, new byte[size]);
            return group.File($"small_no_{id.ToLowerInvariant()}.hkx", small.Write());
        }
        string[] others = [Without("TBDY", 33), Without("TNA1", 12)];

        void Each(string name, Action<Small> edit, params Game[] games)
        {
            foreach (var game in games)
            {
                var small = New(game);
                edit(small);
                var data = small.Write();
                // The one with fewer places that differ
                int Changes(string path)
                {
                    var file = group.Load(path);
                    bool Differs(int at) => at >= file.Length || file[at] != data[at];
                    return Enumerable.Range(1, data.Length - 1).Count(at => Differs(at) && !Differs(at - 1));
                }
                group.Add<HkxGameReader>(name, game, "h000000.hkx", others.Prepend(paths[game]).MinBy(Changes), _ => data);
            }
        }
        void Er(string name, Action<Small> edit) => Each(name, edit, Game.ER);
        void Bytes(string name, Func<byte[], byte[]> edit) => group.Add<HkxGameReader>(name, Game.ER, "h000000.hkx", paths[Game.ER], edit);

        Each("made by hand", _ => { }, all);
        foreach (var game in all) group.Fuzz<HkxGameReader>(game, Animation, paths[game], Seeds(130));

        // Sections
        Bytes("eight bytes", d => d[..8]);
        Bytes("the end of the last section is missing", d => d[..^4]);
        Er("a section of 4 bytes", s => s.Set("DATA", [.. new byte[44], 0, 0, 0, 4]));
        Bytes("a section that is too long", d => { d[8 + 2] = 1; return d; });
        Bytes("a section that is too short", d => { d[8 + 3] = 7; return d; });
        Bytes("half a header at the end", d => { var longer = new byte[d.Length + 4]; d.CopyTo(longer, 0); longer[3] += 4; return longer; });
        Er("two unknown sections", s => { s.Types.Add(("XXXX", [])); s.Index.Add(("ÄBCD", [])); s.Top.Add(("EFGH", [])); });
        Each("an unknown section in the types", s => s.Types.Add(("TPRO", [])), Game.ER, Game.SDT);
        Each("the later names of the types", s => s.Types.Add(("ASTR", [])), Game.SDT, Game.DS1R);
        Each("a section that is there twice", s => s.Top.Add(("DATA", [1, 2, 3])), Game.ER, Game.SDT);
        foreach (var id in new[] { "DATA", "ITEM", "PTCH", "TPTR", "TNA1", "THSH" }) Er($"no {id}", s => s.Remove(id));
        Er("nothing at all", s => s.Top.Clear());
        Er("the pointers before the items", s => s.Index.Reverse());
        Each("types under their other names", s =>
        {
            foreach (var (from, to) in new[] { ("TSTR", "TST1"), ("FSTR", "FST1") })
                s.Types[s.Types.FindIndex(t => t.Id == from)] = (to, s.Types.First(t => t.Id == from).Data);
        }, Game.ER, Game.AC6);

        // Compendiums
        byte[] known = [.. BitConverter.GetBytes(0x45DC5F39AF7EF4FB), .. new byte[16]];
        Small NewReference(byte[] data)
        {
            var small = New(Game.ER);
            small.Top[2] = ("TCRF", data);
            return small;
        }
        var reference = group.File("small_reference.hkx", NewReference(known).Write());
        void Reference(string name, byte[] data, Action<Small> edit = null) => group.Add<HkxGameReader>($"reference: {name}", Game.ER, "h000000.hkx", reference, _ =>
        {
            var small = NewReference(data);
            edit?.Invoke(small);
            return small.Write();
        });
        Reference("a compendium of the game", known);
        Reference("another compendium", new byte[24]);
        Reference("a type that the compendium doesn't have", known, s => s.Set("ITEM", Small.Words(0, 0, 0, 0x10000001, 0, 1, 0x200000FF, 16, 1)));
        Reference("more objects than fit", known, s => s.Set("ITEM", Small.Words(0, 0, 0, 0x10000001, 0, 1, 0x20000003, 16, 2)));
        Reference("the index before it", known, s => s.Top.Reverse(2, 2));
        Reference("short", new byte[8]);
        foreach (var place in new[] { 8, 16 }) Reference($"in use at {place}", [.. new byte[place], 1, .. new byte[23 - place]]);
        Small NewCompendium()
        {
            var small = New(Game.ER);
            small.Kind = "TCM0";
            small.Top = [("TYPE", null), ("TCID", new byte[16])];
            return small;
        }
        var compendium = group.File("small_compendium.hkx", NewCompendium().Write());
        void Compendium(string name, Action<Small> edit) => group.Add<HkxGameReader>($"compendium: {name}", Game.ER, "c0000.compendium", compendium, _ =>
        {
            var small = NewCompendium();
            edit(small);
            return small.Write();
        });
        Compendium("made by hand", _ => { });
        Compendium("no IDs", s => s.Remove("TCID"));
        Compendium("an empty list of IDs", s => s.Set("TCID"));
        Compendium("half an ID", s => s.Set("TCID", new byte[12]));
        Compendium("neither IDs nor types", s => s.Top.Clear());
        Compendium("no types", s => s.Remove("TYPE"));
        Compendium("a list of objects but none", s => s.Top.Add(("INDX", null)));
        Compendium("objects", s => s.Top.AddRange([("DATA", new byte[32]), ("INDX", null)]));

        // Types
        Each("fewer places for types", s => s.Set("TPTR", new byte[8]), Game.ER, Game.SDT);
        Each("fewer places for types and no hashes", s => { s.Set("TPTR", new byte[8]); s.Remove("THSH"); }, Game.SDT);
        Each("more places for types", s => s.Set("TPTR", new byte[5 * 8]), Game.ER, Game.SDT);
        Er("half a place for a type", s => s.Set("TPTR", new byte[12]));
        Er("a place for a type that is in use", s => s.Set("TPTR", [.. new byte[15], 1, .. new byte[16]]));
        void CutNames(string name, params byte[] names) => Er($"type names: {name}", s => s.Set("TNA1", names));
        void Names(string name, params byte[] names) => CutNames(name, [.. names, .. new byte[Math.Max(12 - names.Length, 0)]]);
        Names("none", 0);
        Names("more than there is room for", 100);
        Names("a number that isn't one", 0xFA);
        Names("a name that isn't there", 2, 5, 0);
        CutNames("cut", 2, 0);
        CutNames("empty");
        Names("a name past 31 bits", 2, 0xF0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        CutNames("parameters that are cut", 2, 0, 5, 4, 1, 4);
        Names("a parameter with another name", 2, 0, 1, 2, 1);
        Names("a parameter without a name", 2, 0, 1, 99, 1);
        Names("a type as parameter that isn't there", 2, 0, 1, 3, 2);
        Names("a type as parameter past 31 bits", 2, 0, 1, 3, 0xF9, 1, 0, 0, 0, 0, 0, 0, 0, 0);
        // Where the name behind them is missing depends on each length
        (byte First, int More)[] lengths = [(0x7F, 0), (0x80, 1), (0xBF, 1), (0xC0, 2), (0xDF, 2), (0xE0, 3), (0xE7, 3), (0xE8, 4), (0xEF, 4), (0xF0, 7), (0xF7, 7), (0xF8, 5), (0xF9, 8)];
        Names("a missing one behind numbers of every length", [3, 0xE8, 0, 0, 0, 0, (byte)lengths.Length, .. lengths.SelectMany(l => new byte[] { 4, l.First }.Concat(Enumerable.Repeat<byte>(0x11, l.More))), 9, 0]);
        Names("only the empty type", 1);
        // The game's own hash is only for the type without them
        Er("a type with a parameter and another hash", s => { s.Set("TNA1", 4, 0, 1, 3, 0, 1, 0, 2, 0, 0, 0, 0); s.Set("THSH", 1, 1, 9, 9, 9, 9); });
        Er("a parameter with an empty name", s => { s.Set("TSTR", Small.Text("hkÄootLevelContainer", "", "kArray", "int", "tT", "vN")); s.Set("TNA1", 2, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0); });
        // Zeros after the last body are filling
        void Bodies(string name, Game[] games, params byte[] body) => Each($"type bodies: {name}", s => s.Set(s.Old ? "TBOD" : "TBDY", [.. body, .. new byte[33 - body.Length]]), games);
        void Body(string name, params byte[] body) => Bodies(name, [Game.ER], body);
        Body("a type that isn't there", 4, 0, 0);
        Body("a parent that isn't there", 1, 4, 0);
        Body("the same type twice", 1, 0, 0, 1, 0, 0);
        Body("a sub type that isn't there", 1, 0, 0x7E, 9, 1, 1, 1, 0, 5, 0, 0);
        Body("flags above 0xFF", 1, 0, 0x81, 0);
        Body("every flag", 1, 0, 0x80, 0xFF, 1, 1, 1, 8, 8, 1, 0, 0, 77);
        Body("a format and no size", 1, 0, 1, 5, 2, 9, 0);
        Body("a field name that isn't there", 1, 0, 0x20, 2, 2, 0, 0, 1);
        Body("a field of a type that isn't there", 1, 0, 0x20, 1, 1, 0, 0, 9);
        Body("interfaces", 1, 0, 0x50, 7, 2, 2, 0, 3, 8, 0, 2, 0, 0);
        Body("an interface that isn't there", 1, 0, 0x40, 2, 4, 0, 3, 8);
        Body("attributes", 1, 0, 0x82, 9, 77, 77, 77);
        // A type without a size has its parent's
        Body("types that are each other's parents", 2, 3, 0, 3, 2, 0);
        Body("a size of the parent", 2, 3, 0, 3, 1, 0, 1, 0, 8, 33, 8);
        Er("type bodies: a size of 0", s => { s.Set("TBDY", [3, 1, 8, 0, 1, 1, 0, 8, 16, 8, .. new byte[23]]); s.Set("ITEM", Small.Words(0, 0, 0, 0x10000001, 0, 1, 0x20000002, 16, 1, 0x20000003, 0, 99)); });
        // The size of type 19 is found for type 4, but not for type 3
        Er("type bodies: a size far away", s =>
        {
            s.Set("TNA1", [20, .. Enumerable.Repeat<byte>(0, 38)]);
            s.Set("TBDY", [.. Enumerable.Range(3, 16).SelectMany(i => new byte[] { (byte)i, (byte)(i + 1), 0 }), 19, 0, 8, 99, 1]);
            s.Remove("TPTR");
            s.Remove("THSH");
            s.Set("ITEM", Small.Words(0, 0, 0, 0x10000001, 0, 1, 0x20000003, 16, 1, 0x20000004, 16, 1));
        });
        Er("type bodies: cut", s => s.Set("TBDY", 1, 0, 8, 1));
        Bodies("a field with one more number", [Game.ER, Game.AC6], 1, 0, 0x20, 1, 0, 0x80, 0x80, 0, 3);
        Bodies("a field without the number", [Game.ER, Game.AC6], 1, 0, 0x20, 1, 0, 0x80, 0x80, 9, 0, 3);
        Bodies("broken", [Game.SDT, Game.DS1R], 9, 9, 9);
        void Hashes(string name, params byte[] hashes) => Er($"type hashes: {name}", s => s.Set("THSH", hashes));
        Hashes("more than there is room for", 2, 3, 0, 0, 0, 0);
        Hashes("a type that isn't there", 1, 4, 0, 0, 0, 0);
        Hashes("the empty type", 1, 0, 0, 0, 0, 0);
        Hashes("none", 0);
        Hashes("cut", 2, 0x80, 0x80, 0x80, 3, 1, 2, 3, 4, 5, 6);
        Hashes("half a hash", 1, 0xE0, 0, 0, 1, 9, 9);
        Hashes("a type with parameters", 1, 2, 1, 2, 3, 4);
        void Version(string version, Game game) => Each($"another hash, from \"{version.Replace("\0", " ")}\"", s =>
        {
            s.Set("SDKV", Encoding.ASCII.GetBytes(version));
            if (version.Length > 8) s.Set("DATA", new byte[56 - version.Length]);
            s.Set("THSH", 2, 1, 1, 0, 0, 0, 3, 2, 0, 0, 0);
        }, game);
        foreach (var game in all) Version(New(game).Version, game);
        Version("20160200\0\0", Game.AC6);
        Version("20150100", Game.AC6);
        Version("20150100", Game.SDT);

        // Items and pointers
        void Items(string name, Game game, params int[] items) => Each($"items: {name}", s => s.Set("ITEM", Small.Words(items)), game);
        Items("one number too many", Game.ER, 0, 0, 0, 0x10000001, 0, 1, 0x20000002, 16, 1, 5);
        Items("one number too many", Game.SDT, 0, 0, 0, 0x10000001, 0, 1, 0x20000002, 16, 1, 5);
        Items("none", Game.ER);
        Items("only the empty one", Game.ER, 0, 0, 0);
        Items("one object", Game.ER, 0, 0, 0, 0x10000001, 0, 1);
        Items("the empty type", Game.ER, 0, 0, 0, 0x10000001, 0, 1, 0x20000000, 16, 1);
        Items("a type that isn't there", Game.ER, 0, 0, 0, 0x10000001, 0, 1, 0x20000004, 16, 1);
        Items("unused ones can be anything", Game.ER, 0, 0, 0, 0x10000001, 0, 1, 0x000000FF, -1, -1);
        Items("outside the data", Game.ER, 0, 0, 0, 0x10000001, 0x7FFFFFFF, 1, 0x20000002, -1, 1, 0x20000003, 48, 1, 0x20000003, 48, 0, 0x20000003, 49, 0, 0x20000003, 44, 1, 0x20000003, 44, -1);
        void Patches(string name, params byte[] patches) => Er($"pointers: {name}", s => s.Set("PTCH", patches));
        Patches("half a number", [.. Small.Words(2, 1, 0), 0, 0]);
        Patches("more than there are", Small.Words(2, 2, 0));
        Patches("a type that isn't there", Small.Words(4, 1, 0, 0, 0, 0));
        Patches("outside the data", Small.Words(2, 4, -1, 41, 40, 0));
        Patches("nothing after the last, whatever its type", Small.Words(2, 1, 0, 99, 0));
        Er("a pointer to an item that isn't there", s => { s.Set("DATA", Small.Words(3, 0, 0, 0, -1, 0, 0, 0, 0, 0, 0, 0)); s.Set("PTCH", Small.Words(2, 2, 0, 16)); });
    }

    #endregion

    #region Tables

    /// <summary>The tables of the check, which are internal.</summary>
    private static class Tables
    {
        private static readonly Assembly Library = typeof(HkxGameReader).Assembly;

        public static object Of(string type, string name) =>
            Library.GetType($"Andre.Formats.GameRead.{type}")?.GetField(name, BindingFlags.Public | BindingFlags.Static)?.GetValue(null);

        /// <summary>The types in one of the game's compendiums</summary>
        public static string[] Names(ulong compendium) =>
            new[] { "", "2016", "2019" }.Select(b => (IDictionary)Of($"HkxKnownTypes{b}", "Compendiums")).Where(c => c.Contains(compendium)).Select(c => Known(c[compendium]).Names).Single();

        public static (string[] Names, int[] Sizes) Known(object compendium)
        {
            object Get(string name) => compendium.GetType().GetProperty(name).GetValue(compendium);
            return ((string[])Get("Names"), (int[])Get("Sizes"));
        }

        public static object All()
        {
            var classes = Digest(((IEnumerable<string>)Of("HkxKnownClasses2014", "Names")).Order(StringComparer.Ordinal));
            return new[] { "V2012", "V2014", "V2015", "V2016", "V2018", "V2019" }.Select(name =>
            {
                var build = Of("HkxHavok", name);
                object Get(string property) => build.GetType().GetProperty(property).GetValue(build);
                var compendiums = ((IDictionary)Get("Compendiums")).Keys.Cast<ulong>().Order().Select(id =>
                {
                    var (names, sizes) = Known(((IDictionary)Get("Compendiums"))[id]);
                    return $"{id:X} {Digest(names.Zip(sizes, (n, size) => $"{n} {size}"))}";
                });
                var hashes = ((IReadOnlyDictionary<string, uint>)Get("Hashes")).OrderBy(h => h.Key, StringComparer.Ordinal);
                return new
                {
                    Version = Get("Version"), TypeSections = string.Join(' ', (IEnumerable<string>)Get("TypeSections")),
                    OlderVersions = string.Join(' ', (IEnumerable<string>)Get("OlderVersions")),
                    Flags = string.Join(' ', new[] { "FieldExtras", "Streamed", "Packfile", "SkipsBadDegree", "Unread" }.Where(f => (bool)Get(f))),
                    BaseSize = Get("BaseSize"), Compendiums = compendiums, Hashes = Digest(hashes.Select(h => $"{h.Key} {h.Value:X8}")), Classes = classes,
                };
            });
        }

        /// <summary>The number of lines, and FNV-1a over them</summary>
        private static string Digest(IEnumerable<string> lines)
        {
            var (count, hash) = (0, 0xCBF29CE484222325);
            foreach (var line in lines)
            {
                count++;
                foreach (var b in Encoding.UTF8.GetBytes(line + "\n")) hash = unchecked((hash ^ b) * 0x100000001B3);
            }
            return $"{count} {hash:X}";
        }
    }


    #endregion
}
