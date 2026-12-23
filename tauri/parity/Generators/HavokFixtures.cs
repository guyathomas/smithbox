using System.Buffers.Binary;
using System.Collections;
using System.Drawing;
using System.Numerics;
using System.Reflection;
using System.Text;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;

namespace Smithbox.Parity;

/// <summary>
/// Packfiles and tagfiles of every SDK, their registries, and two tables the crate itself includes.
///
/// Most of it is digests: for every class of every registry, C# writes generated objects and only a hash of the file is
/// kept. The Rust test makes the same objects from the same random numbers (see Filler) and must write the same file.
/// </summary>
public sealed class HavokFixtures : IFixtureGenerator
{
    /// <summary>One per distinct registry: DS2S uses DS3's and DB uses ER's.</summary>
    private static readonly (string Name, HavokProfile Profile)[] Profiles =
    [
        ("des", HavokProfile.DES), ("des_51", HavokProfile.DES_51), ("ds1", HavokProfile.DS1), ("ds2", HavokProfile.DS2),
        ("ds3", HavokProfile.DS3), ("bb", HavokProfile.BB), ("ds1r", HavokProfile.DS1R), ("sdt", HavokProfile.SDT),
        ("er", HavokProfile.ER), ("nr", HavokProfile.NR), ("db_nt", HavokProfile.DB_NT), ("ac6", HavokProfile.AC6)
    ];

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;

    private static readonly List<object> Infos = [];

    public string Crate => "sb-havok";

    public void Generate(Fixtures fixtures)
    {
        Infos.Clear();
        WriteCrateTables(fixtures);
        WriteProfiles(fixtures);
        WriteText(fixtures);
        foreach (var (name, profile) in Profiles)
        {
            WriteRegistry(fixtures, name, profile);
            WriteEveryClass(fixtures, name, profile);
        }

        WritePackfiles(fixtures);
        WriteTagfiles(fixtures);
        WriteInfos(fixtures);
        WriteDamaged(fixtures);
    }

    /// <summary>
    /// What files with a few changed bytes are written back as, or 0 if the library can't read or write them. The Rust test
    /// makes the same changes.
    /// </summary>
    private static void WriteDamaged(Fixtures fixtures)
    {
        // The library recurses until the process ends on some, and takes gigabytes for others
        HashSet<(string, bool, int)> skipped =
        [
            ("tagfile/ds1r", false, 46), ("tagfile/ds1r", true, 33), ("tagfile/ac6", false, 31), ("tagfile/ac6", false, 72),
            ("tagfile/er_uses_compendium", false, 2), ("tagfile/er_uses_compendium", false, 118),
            ("tagfile/er_uses_compendium", true, 24), ("tagfile/er_uses_compendium", true, 38),
            ("tagfile/er_uses_compendium", true, 72)
        ];
        (string File, HavokProfile Profile, int Count)[] files =
        [
            ("packfile/des", HavokProfile.DES, 150), ("packfile/des_types", HavokProfile.DES, 350),
            ("packfile/ds1", HavokProfile.DS1, 150), ("packfile/ds3_big_endian", HavokProfile.DS3, 150),
            ("packfile/ds3_unserialized", HavokProfile.DS3, 150), ("tagfile/ds1r", HavokProfile.DS1R, 150),
            ("tagfile/er", HavokProfile.ER, 150), ("tagfile/er_uses_compendium", HavokProfile.ER, 150),
            ("tagfile/ac6", HavokProfile.AC6, 150)
        ];
        var compendium = HavokFile.ReadCompendium(File.ReadAllBytes(Path.Join(fixtures.Directory, "tagfile/er_compendium.hkx")),
            HavokProfile.ER);
        // Values read from the types of a damaged file would change how the next ones are written
        var extraValues = (System.Collections.Concurrent.ConcurrentDictionary<string, System.Collections.Concurrent.ConcurrentDictionary<string, ulong>>)
            typeof(HavokTagfileSerializer).GetField("MemberExtraValuesBySdk", Hidden).GetValue(null);
        var saved = extraValues.ToDictionary(e => e.Key, e => e.Value.ToArray());

        fixtures.Json("damaged.json", files.Select(f => new { f.File, Bytes = Results(f, false), Words = Results(f, true) }));

        List<string> Results((string File, HavokProfile Profile, int Count) file, bool words)
        {
            var data = File.ReadAllBytes(Path.Join(fixtures.Directory, file.File + ".hkx"));
            var results = new List<string>();
            var state = 1UL;
            for (var i = 0; i < file.Count; i++)
            {
                var damaged = Damage(data, words, ref state);
                uint result = 0;
                if (!skipped.Contains((file.File, words, i)))
                {
                    try
                    {
                        var used = file.File.EndsWith("compendium") ? compendium : null;
                        result = Hash(HavokFile.Write(HavokFile.Read(damaged, file.Profile, used)));
                    }
                    catch (Exception) { }
                }

                results.Add(result.ToString("X"));
                foreach (var (sdk, values) in extraValues)
                {
                    values.Clear();
                    foreach (var (member, value) in saved.GetValueOrDefault(sdk, [])) values[member] = value;
                }
            }

            return results;
        }
    }

    /// <summary>
    /// Changes one to three places: bytes anywhere, or whole words that are replaced by one from a table row nearby, which
    /// mostly gives files that still make sense but whose pointers, counts and types are mixed up.
    /// </summary>
    private static byte[] Damage(byte[] data, bool words, ref ulong state)
    {
        var seed = state;
        var damaged = (byte[])data.Clone();
        var times = 1 + Random(3);
        for (var i = 0; i < times; i++)
        {
            if (words)
            {
                var word = Random(data.Length / 4) * 4;
                var other = word + (Random(2) == 0 ? 8 : 12) * (Random(17) - 8);
                if (other >= 0 && other + 4 <= data.Length) Array.Copy(data, other, damaged, word, 4);
                continue;
            }

            var at = Random(data.Length);
            switch (Random(4))
            {
                case 0: damaged[at] ^= (byte)(1 << Random(8)); break;
                case 1: damaged[at] = new byte[] { 0, 1, 0x7F, 0x80, 0xFF }[Random(5)]; break;
                case 2:
                    at = at / 4 * 4;
                    var from = Random(data.Length) / 4 * 4;
                    Array.Copy(data, from, damaged, at, Math.Min(4, data.Length - Math.Max(at, from)));
                    break;
                default:
                    from = Random(data.Length);
                    Array.Copy(data, from, damaged, at, Math.Min(8, data.Length - Math.Max(at, from)));
                    break;
            }
        }

        state = seed;
        return damaged;

        int Random(int below)
        {
            seed = seed * 6364136223846793005 + 1442695040888963407;
            return (int)((seed >> 33) % (ulong)below);
        }
    }

    #region Tables the crate includes

    private static void WriteCrateTables(Fixtures fixtures)
    {
        var source = Path.GetFullPath(Path.Join(fixtures.Directory, "..", "..", "src"));

        // Types whose C# class also stands for an earlier type
        var versions = new SortedDictionary<string, string>(StringComparer.Ordinal);
        foreach (var (name, profile) in Profiles)
        {
            var registry = HavokFile.ClassSetFor(profile).Registry;
            var text = new StringBuilder();
            foreach (var type in Records(registry))
            {
                if (type.Type != null && registry.GetType(type.Type) is { } first && first != type)
                    text.Append(type.Identity).Append('\t').Append(first.Identity).Append('\n');
            }

            if (!versions.TryAdd(registry.SdkVersion, text.ToString()) && versions[registry.SdkVersion] != text.ToString())
                throw new InvalidDataException($"{name}'s aliases differ from those of another game with its SDK.");
        }

        File.WriteAllText(Path.Join(source, "reflection", "class_aliases.txt"),
            string.Concat(versions.Where(v => v.Value != "").Select(v => $"[{v.Key}]\n{v.Value}")));

        var bestFit = new List<byte>();
        for (var c = 0x100; c < 0x10000; c++)
        {
            if (char.IsSurrogate((char)c)) continue;
            var bytes = Encoding.Latin1.GetBytes(((char)c).ToString());
            if (bytes.Length != 1) throw new InvalidDataException($"U+{c:X4} is {bytes.Length} bytes of Latin-1.");
            if (bytes[0] != '?') bestFit.AddRange([(byte)c, (byte)(c >> 8), bytes[0]]);
        }

        File.WriteAllBytes(Path.Join(source, "packfile", "latin1_best_fit.bin"), bestFit.ToArray());
    }

    private static void WriteText(Fixtures fixtures)
    {
        var text = typeof(HavokPackfileSerializer).Assembly.GetType("Havok.Formats.Packfile.PackfileText", true);
        var encode = text.GetMethod("Encode").CreateDelegate<Func<string, byte[]>>();
        var decodeMethod = text.GetMethod("Decode").CreateDelegate<DecodeText>();
        string[] strings =
        [
            "", "plain", "あ漢字ｱ", "é", "éa", "Ā", "naïve ＡĀ", "a😀b", "\u0080", "\\~", "\u00A5\u203E", "\u3000", "…", "\u0394é", "ÿÿ"
        ];
        byte[][] bytes =
        [
            [0x41, 0x82, 0xA0], [0xE9], [0xE9, 0x61], [0x82], [0x80], [0xA0], [0xFD, 0xFE, 0xFF], [0xB1, 0x41], [0x81, 0xCA],
            [0x87, 0x90], [0xFA, 0x54], [0xF0, 0x40], [0xED, 0x40], [0x85, 0x40], [0x5C, 0x7E, 0x82, 0xA0]
        ];
        fixtures.Json("text.json", new
        {
            Encode = strings.Select(s => new { Text = s, Bytes = encode(s).Select(b => (int)b) }),
            Decode = bytes.Select(b => new { Text = decodeMethod(b), Bytes = b.Select(x => (int)x) }),
            // Everything of one or two bytes and every character, alone and before a letter that can follow it in Shift JIS.
            // One digest for each first byte.
            DecodeAll = Enumerable.Range(0, 256).Select(first => Digest(Enumerable.Range(0, 256).SelectMany(second =>
                Encoding.BigEndianUnicode.GetBytes(decodeMethod([(byte)first, (byte)second]) + decodeMethod([0x82, 0xA0, (byte)first]) + '\n')))),
            EncodeAll = Enumerable.Range(0, 256).Select(high => Digest(Enumerable.Range(high << 8, 256)
                .Where(c => !char.IsSurrogate((char)c))
                .SelectMany(c => encode(((char)c).ToString()).Concat(encode((char)c + "a")).Append((byte)'\n'))))
        });

        string Digest(IEnumerable<byte> data) => Hash(data.ToArray()).ToString("X8");
    }

    /// <summary>
    /// A file with extra values the library doesn't know by itself, and that file with types added. The library keeps
    /// them for the whole process, so they are taken out again for the other fixtures.
    /// </summary>
    private static void WriteExtraValues(Fixtures fixtures, string name, IHavokClassSet set, TagfileDialect dialect,
        object edited)
    {
        var bySdk = (System.Collections.Concurrent.ConcurrentDictionary<string, System.Collections.Concurrent.ConcurrentDictionary<string, ulong>>)
            typeof(HavokTagfileSerializer).GetField("MemberExtraValuesBySdk", Hidden).GetValue(null);
        var values = bySdk[dialect.SdkVersion];
        string[] fields = ["hkaSkeleton.name", "hkaSkeleton.bones", "hkaBone.name"];
        for (int i = 0; i < fields.Length; i++)
            if (!values.TryAdd(fields[i], (ulong)(9 + 200 * i))) throw new InvalidDataException($"{fields[i]} is known.");
        // From objects of its own, since one read from a file is written with that file's types
        object fresh = new Graph(set, "bone").SkeletonRoot();
        fixtures.Bytes($"tagfile/{name}_extra.hkx", new HavokTagfileSerializer(set, dialect).Write(fresh));
        fixtures.Bytes($"tagfile/{name}_extra_edited.hkx", new HavokTagfileSerializer(set, dialect).Write(edited));
        foreach (string field in fields) values.TryRemove(field, out _);
    }

    private static void WriteProfiles(Fixtures fixtures)
    {
        string[] versions =
        [
            "", "Havok-4.5.0-r1", "Havok-5.1.0-r1", "Havok-5.5.0-r1", "hk_2010.2.0-r1", "hk_2011.3.0-r1", "hk_2012.1.0-r1",
            "hk_2013.3.0-r1", "hk_2014.1.0-r1", "20150100", "20160200", "20180100", "20190100", "20200100"
        ];
        fixtures.Json("profiles.json", HavokProfile.All.Append(HavokProfile.DES_51).Select(p => new
        {
            p.Game, p.Sdk, p.DefaultContainer, p.PointerSize, p.BigEndian, p.RegistryFile, p.OverlayFiles, Text = p.ToString(),
            Files = versions.Select(v =>
            {
                var info = new HavokFileInfo { Sdk = HavokSdkExtensions.FromVersionString(v), SdkVersion = v };
                HavokProfile used = null;
                try { used = HavokFile.ProfileFor(p, info); }
                catch (NotSupportedException) { }
                return new { Version = v, info.Sdk, InScope = info.Sdk.IsInScope(), Game = used?.Game, used?.OverlayFiles };
            })
        }));
    }

    private delegate string DecodeText(ReadOnlySpan<byte> bytes);

    #endregion

    #region Registries

    /// <summary>Digests of 32 types each, to keep them small but still show where a difference is.</summary>
    private static void WriteRegistry(Fixtures fixtures, string name, HavokProfile profile)
    {
        var types = HavokFile.ClassSetFor(profile).Registry.Types.ToList();
        var layouts = new List<object>();
        (HavokLayoutRules Rules, bool Infer)[] rules =
        [
            (HavokLayoutRules.Msvc, false), (HavokLayoutRules.Itanium, false), (HavokLayoutRules.Itanium, true),
            (HavokLayoutRules.ItaniumBB, true)
        ];
        foreach (var (rule, infer) in rules)
        {
            var layout = new HavokLayout(profile.PointerSize, rule, infer);
            var digests = Digests(types.Select(t => layout.Get(t)).Select(l =>
                $"{l.Size}|{l.Alignment}|{l.DataSize}|{l.Pod}|{string.Join(',', l.MemberOffsets)}"));
            layouts.Add(new { Rules = rule.Name, Infer = infer, Types = digests, Notes = Digests(layout.Notes) });
        }

        fixtures.Json($"registry/{name}.json", new
        {
            HavokFile.ClassSetFor(profile).Registry.SdkVersion,
            HavokFile.ClassSetFor(profile).Registry.Overlays,
            types.Count,
            Types = Digests(types.Select(Describe)),
            Layouts = layouts
        });
    }

    private static string Describe(HavokType t) => string.Join('|',
        t.Name, t.Identity, t.Size, t.Alignment, t.Format, (int)t.Flags, (int)t.Optionals, t.Version, t.Hash, t.Parent?.Identity,
        t.SubType?.Identity, string.Join(';', t.TemplateParameters.Select(p => $"{p.Name}={p.Value}{p.Type?.Identity}")),
        string.Join(';', t.Interfaces.Select(i => $"{i.Type.Identity}@{i.Offset}")),
        string.Join(';', t.Fields.Select(f => $"{f.Name}:{(int)f.Flags}:{f.Offset}:{f.Type.Identity}")),
        t.Properties.Count, string.Join(';', t.Presets));

    private static List<string> Digests(IEnumerable<string> lines) =>
        lines.Chunk(32).Select(c => Hash(Encoding.UTF8.GetBytes(string.Join('\n', c))).ToString("X8")).ToList();

    /// <summary>FNV-1a, folded to 32 bits.</summary>
    private static uint Hash(ReadOnlySpan<byte> data)
    {
        var hash = LongHash(data);
        return (uint)(hash ^ (hash >> 32));
    }

    private static ulong LongHash(ReadOnlySpan<byte> data)
    {
        var hash = 0xCBF29CE484222325;
        foreach (var b in data) hash = (hash ^ b) * 0x100000001B3;
        return hash;
    }

    private static IEnumerable<HavokType> Records(HavokTypeRegistry registry) =>
        registry.Types.Where(t => t.Kind == HavokType.TypeKind.Record);

    #endregion

    #region Every class

    private static void WriteEveryClass(Fixtures fixtures, string name, HavokProfile profile)
    {
        var set = HavokFile.ClassSetFor(profile);
        var filler = new Filler(set, profile.Sdk <= HavokSdk.Hk2014 ? Filler.PackfileCharacters : Filler.TagfileCharacters);
        var compendium = new HavokCompendium([1], set.Registry.Types.Prepend(null).ToList(), profile.Sdk);
        var digests = new List<byte>();
        var errors = new SortedDictionary<string, int>();

        foreach (var type in Records(set.Registry).Where(t => !filler.Unusable.Contains(t.Identity)))
        {
            Func<byte[]>[] files = profile.Sdk <= HavokSdk.Hk2014
                ?
                [
                    () => WritePackfile(set, set.Instantiate(type).Object, SourceFor(profile)),
                    () => WritePackfile(set, filler.Create(type, 1), SourceFor(profile)),
                    // The other byte order, and the order of pointers that only Havok 5.5 has
                    () => WritePackfile(set, filler.Create(type, 2), SourceFor(profile) is { } s
                        ? s with { BigEndian = !s.BigEndian, GlobalsInMemberOrder = profile.Sdk == HavokSdk.Hk5x }
                        : new Source { Version = 11, PointerSize = 8, BigEndian = true })
                ]
                :
                [
                    () => new HavokTagfileSerializer(set, HavokFile.DialectFor(profile.Sdk)).Write(set.Instantiate(type).Object),
                    () => new HavokTagfileSerializer(set, HavokFile.DialectFor(profile.Sdk)).Write(filler.Create(type, 1)),
                    () =>
                    {
                        var serializer = new HavokTagfileSerializer(set, HavokFile.DialectFor(profile.Sdk));
                        serializer.LoadCompendium(compendium);
                        return serializer.Write(filler.Create(type, 2));
                    }
                ];
            foreach (var file in files)
            {
                // 0 for what C# can't write
                var hash = 0u;
                try
                {
                    hash = Hash(file());
                }
                catch (Exception e)
                {
                    var error = $"{e.GetType().Name}: {e.Message}";
                    if (errors.TryAdd(error[..Math.Min(error.Length, 34)], 0)) Console.WriteLine($"{name} {type.Identity}: {error}");
                    errors[error[..Math.Min(error.Length, 34)]]++;
                }

                digests.AddRange(BitConverter.GetBytes(hash));
            }
        }

        Console.WriteLine($"{name}: {digests.Count / 12} classes; {string.Join(", ", errors.Select(e => $"{e.Value} {e.Key}"))}");
        fixtures.Bytes($"classes/{name}.bin", digests.ToArray());
        fixtures.Json($"classes/{name}.json", new { Unusable = filler.Unusable.Order(StringComparer.Ordinal) });
    }

    /// <summary>Makes objects out of random numbers. tests/filler.rs does the same, number for number.</summary>
    private sealed class Filler
    {
        public const string PackfileCharacters = "abcdefgXYZ_09 あ漢";
        public const string TagfileCharacters = "abcdefgXYZ_09 éÿ";

        private readonly IHavokClassSet _set;
        private readonly string _characters;

        /// <summary>The classes each type of pointer can point to.</summary>
        private readonly Dictionary<string, List<HavokType>> _targets = new();

        /// <summary>Records without a C# class, or with one that can't be created.</summary>
        public readonly HashSet<string> Unusable = [];

        private ulong _state;
        private int _objectsLeft, _elementsLeft;
        private readonly List<(HavokType Type, object Object)> _objects = [];
        private readonly List<string> _strings = [];

        public Filler(IHavokClassSet set, string characters)
        {
            _set = set;
            _characters = characters;
            foreach (var type in Records(set.Registry))
            {
                try
                {
                    if (type.Type == null) throw new InvalidOperationException();
                    set.Instantiate(type);
                }
                catch (Exception)
                {
                    Unusable.Add(type.Identity);
                    continue;
                }

                if (type.Hash == null || set.Registry.GetType(type.Type) != type) continue;
                for (var t = type; t != null; t = t.Parent)
                {
                    if (!_targets.TryGetValue(t.Identity, out var list)) _targets.Add(t.Identity, list = []);
                    list.Add(type);
                }
            }
        }

        public object Create(HavokType type, ulong seed)
        {
            _state = LongHash(Encoding.UTF8.GetBytes(type.Identity)) * seed | 1;
            _objectsLeft = 6;
            _elementsLeft = 200;
            _objects.Clear();
            _strings.Clear();
            return NewObject(type);
        }

        private uint Next()
        {
            _state ^= _state >> 12;
            _state ^= _state << 25;
            _state ^= _state >> 27;
            return (uint)((_state * 0x2545F4914F6CDD1D) >> 32);
        }

        private int Next(int count) => (int)(Next() % (uint)count);

        private float NextFloat() => ((int)(Next() % 255) - 127) * 0.5f;

        private object NewObject(HavokType type)
        {
            var access = _set.Instantiate(type);
            _objects.Add((type, access.Object));
            Fill(access, type);
            return access.Object;
        }

        private void Fill(IHavokFieldAccess access, HavokType type)
        {
            foreach (var field in type.Fields.Where(f => !f.NonSerializable))
            {
                if (Value(field.Type, out var value)) SetField(access, type, field.Name, value);
            }
        }

        /// <returns>False to leave the field as it is</returns>
        private bool Value(HavokType type, out object value)
        {
            value = null;
            switch (type.Kind)
            {
                case HavokType.TypeKind.Bool:
                    value = Next(2) == 1;
                    return true;
                case HavokType.TypeKind.Int:
                    value = Integer(type, (ulong)Next() << 32 | Next());
                    return true;
                case HavokType.TypeKind.Float:
                    var number = NextFloat();
                    value = type.Size == 8 || (type.Size == 16 && type.Format >> 16 == 52) ? (double)number : number;
                    return true;
                case HavokType.TypeKind.String:
                    value = (type.Format & 0x10) != 0 ? NewString(type.Format >> 16, "abcdefghijklmnop") : NextString();
                    return true;
                case HavokType.TypeKind.Pointer:
                    value = Pointer(type.SubType);
                    return true;
                case HavokType.TypeKind.Record:
                    var access = _set.Instantiate(type);
                    Fill(access, type);
                    value = access.Object;
                    return true;
                default:
                    return Array(type, out value);
            }
        }

        private string NewString(int length, string characters)
        {
            var text = new char[length];
            for (var i = 0; i < length; i++) text[i] = characters[Next(16)];
            return new string(text);
        }

        private string NextString()
        {
            switch (Next(4))
            {
                case 0:
                    return null;
                case 1:
                    return _strings.Count == 0 ? null : _strings[Next(_strings.Count)];
                default:
                    _strings.Add(NewString(Next(10), _characters));
                    return _strings[^1];
            }
        }

        private object Pointer(HavokType target)
        {
            var toAny = target is { Kind: HavokType.TypeKind.Void };
            if (!toAny && target is not { Kind: HavokType.TypeKind.Record }) return null;
            var targets = toAny ? [] : _targets.GetValueOrDefault(target.Identity) ?? [];
            switch (Next(4))
            {
                case 0:
                    return null;
                case 1:
                    var existing = _objects.Where(o => toAny || targets.Contains(o.Type)).ToList();
                    return existing.Count == 0 ? null : existing[Next(existing.Count)].Object;
                default:
                    if (targets.Count == 0 || _objectsLeft == 0) return null;
                    _objectsLeft--;
                    return NewObject(targets[Next(targets.Count)]);
            }
        }

        private Vector4 NextVector() => new(NextFloat(), NextFloat(), NextFloat(), NextFloat());

        private Matrix4x4 NextMatrix(int rows)
        {
            var matrix = new Matrix4x4();
            for (var i = 0; i < rows * 4; i++) matrix[i / 4, i % 4] = NextFloat();
            return matrix;
        }

        private bool Array(HavokType type, out object value)
        {
            value = null;
            if (type.Name == "hkPropertyBag") return false;
            if (type.Name == "hkReflect::Any")
            {
                value = Next(2) == 0 ? null : _objects[Next(_objects.Count)].Object;
                return true;
            }

            if (type.Type == typeof(Vector4)) value = NextVector();
            else if (type.Type == typeof(Quaternion)) value = new Quaternion(NextFloat(), NextFloat(), NextFloat(), NextFloat());
            else if (type.Type == typeof(Matrix4x4)) value = NextMatrix(4);
            else if (type.Type != null && type.Type == _set.Matrix3x3Type) value = _set.ToMatrix3x3(NextMatrix(3));
            if (value != null) return true;

            if (type.Name == "T[N]")
            {
                var count = type.Format >> 8;
                if (type.SubType.Name == "T[N]")
                {
                    var inner = type.SubType.Format >> 8;
                    var grid = System.Array.CreateInstance(type.Type.GetElementType(), count, inner);
                    for (var i = 0; i < count * inner; i++) grid.SetValue(Element(type.SubType.SubType, type.Type.GetElementType()), i / inner, i % inner);
                    value = grid;
                    return true;
                }

                var array = System.Array.CreateInstance(type.Type.GetElementType(), count);
                for (var i = 0; i < count; i++) array.SetValue(Element(type.SubType, type.Type.GetElementType()), i);
                value = array;
                return true;
            }

            if (type.Name is not ("hkArray" or "hkSimpleArray" or "hkRelArray" or "hkRelArray32")) return false;
            var list = (IList)Activator.CreateInstance(type.Type);
            var length = Math.Min(Next(4), _elementsLeft);
            _elementsLeft -= length;
            for (var i = 0; i < length; i++) list.Add(Element(type.SubType, type.Type.GetGenericArguments()[0]));
            value = list;
            return true;
        }

        private object Element(HavokType type, Type clrType)
        {
            if (!Value(type, out var value)) return Activator.CreateInstance(clrType);
            return ConvertTo(value, clrType);
        }
    }

    private static object Integer(HavokType type, ulong bits)
    {
        object value = ((type.Format >> 10) / 8, (type.Format & 0x200) != 0) switch
        {
            (1, true) => (sbyte)bits,
            (1, false) => (byte)bits,
            (2, true) => (short)bits,
            (2, false) => (ushort)bits,
            (4, true) => (int)bits,
            (4, false) => (uint)bits,
            (8, true) => (long)bits,
            _ => bits
        };
        return type.Type == typeof(Color) ? Color.FromArgb((int)bits) : value;
    }

    private static object ConvertTo(object value, Type type)
    {
        type = Nullable.GetUnderlyingType(type) ?? type;
        if (value == null || type.IsInstanceOfType(value)) return value;
        return type.IsEnum ? Enum.ToObject(type, value) : Convert.ChangeType(value, type);
    }

    private static void SetField(IHavokFieldAccess access, HavokType type, string name, object value)
    {
        // The accessors take an enum as its stored integer; others (hkUlong) only take the field's own type
        if (access.TrySetField(name, value)) return;
        var field = access.Object.GetType().GetField($"m_{name}")
                    ?? throw new MissingFieldException($"{type.Identity}.{name}");
        field.SetValue(access.Object, ConvertTo(value, field.FieldType));
    }

    #endregion

    #region Packfile sources

    /// <summary>
    /// The serializer only writes 32-bit or big-endian packfiles for objects it has read from one, so the parts it
    /// keeps of a file are made here.
    /// </summary>
    private sealed record Source
    {
        public int Version = 5;
        public string Contents = "Havok-5.5.0-r1";
        public int PointerSize = 4;
        public bool BigEndian;
        public byte[] ClassNames = [];
        public byte[] TypesData = [], TypesLocal = [], TypesGlobal = [], TypesVirtual = [];
        public Dictionary<string, uint> TypeClasses = new();
        public int[] TableLengths = [0, 0, 0];
        public string[] SectionOrder = ["__classnames__", "__types__", "__data__"];
        public bool GlobalsInMemberOrder;

        public byte[] Bytes(params uint[] values)
        {
            var bytes = new byte[values.Length * 4];
            for (var i = 0; i < values.Length; i++)
            {
                if (BigEndian) BinaryPrimitives.WriteUInt32BigEndian(bytes.AsSpan(i * 4), values[i]);
                else BinaryPrimitives.WriteUInt32LittleEndian(bytes.AsSpan(i * 4), values[i]);
            }

            return bytes;
        }

        public byte[] Header()
        {
            var data = (uint)Array.IndexOf(SectionOrder, "__data__");
            var names = (uint)Array.IndexOf(SectionOrder, "__classnames__");
            byte[] version = [.. Encoding.ASCII.GetBytes(Contents), 0];
            byte[] header =
            [
                .. Bytes(0x57E0E057, 0x10C0C010, 0, (uint)Version),
                (byte)PointerSize, (byte)(BigEndian ? 0 : 1), 0, 1,
                .. Bytes(3, data, 0, names, 0),
                .. version.Concat(Enumerable.Repeat((byte)0xFF, 16)).Take(16),
                .. Bytes(0)
            ];
            if (Version < 11) return [.. header, 0xFF, 0xFF, 0xFF, 0xFF];
            // The extended header, whose size is in the last two bytes
            byte[] size = BigEndian ? [0, 21, 0, 16] : [21, 0, 16, 0];
            return [.. header, .. size, .. Bytes(20, 0, 0, 0)];
        }
    }

    private static Source SourceFor(HavokProfile profile) => profile.Sdk switch
    {
        HavokSdk.Hk5x when profile == HavokProfile.DES => new Source { BigEndian = true },
        HavokSdk.Hk5x => new Source
        {
            BigEndian = true, Contents = "Havok-5.1.0-r1", SectionOrder = ["__classnames__", "__data__", "__types__"]
        },
        HavokSdk.Hk2010 => new Source { Version = 8, Contents = "hk_2010.2.0-r1" },
        HavokSdk.Hk2012 => new Source { Version = 9, Contents = "hk_2012.1.0-r1" },
        _ => null
    };

    private static void Attach(object root, Source source)
    {
        var type = typeof(HavokPackfileSerializer).GetNestedType("SourceContainer", BindingFlags.NonPublic);
        var extra = source.Version >= 11 ? Enumerable.Repeat((byte)0xFF, 16).ToArray() : [];
        var container = type.GetConstructors()[0].Invoke(
        [
            source.Header(), extra, source.TypesData, source.TypesLocal, source.TypesGlobal, source.TypesVirtual, source.PointerSize,
            source.BigEndian, source.ClassNames, source.TypeClasses, source.TableLengths, source.SectionOrder, source.GlobalsInMemberOrder
        ]);
        var table = typeof(HavokPackfileSerializer).GetField("SourcesRead", Hidden).GetValue(null);
        table.GetType().GetMethod("AddOrUpdate").Invoke(table, [root, container]);
    }

    private static byte[] WritePackfile(IHavokClassSet set, object root, Source source)
    {
        if (source != null) Attach(root, source);
        return new HavokPackfileSerializer(set).Write(root);
    }

    #endregion

    #region Files to read

    /// <summary>
    /// A small file with some of everything: strings (null, empty, shared), arrays of values, structs, strings and
    /// pointers, inheritance, a pointer cycle, and a shared and a null pointer.
    /// </summary>
    private sealed class Graph(IHavokClassSet set, string text)
    {
        private object New(string identity, params (string Name, object Value)[] fields)
        {
            var type = set.Registry.GetType(identity) ?? throw new InvalidDataException($"No {identity}");
            var access = set.Instantiate(type);
            foreach (var (name, value) in fields)
            {
                var field = type.Fields.LastOrDefault(f => f.Name == name)
                            ?? throw new InvalidDataException($"{set.Name}: no {identity}.{name}");
                var converted = value;
                if (value is object[] items && field.Type.Name is "hkArray" or "hkSimpleArray")
                {
                    var list = (IList)Activator.CreateInstance(field.Type.Type);
                    foreach (var item in (object[])value) list.Add(ConvertTo(item, field.Type.Type.GetGenericArguments()[0]));
                    converted = list;
                }

                SetField(access, type, name, converted);
            }

            return access.Object;
        }

        private object Variant(string name, string className, object target)
        {
            var type = set.Registry.GetType("hkRootLevelContainer::NamedVariant").Fields.Last(f => f.Name == "variant").Type;
            return New("hkRootLevelContainer::NamedVariant", ("name", name), ("className", className),
                ("variant", type.Name == "hkVariant" ? New("hkVariant", ("object", target)) : target));
        }

        public object Skeleton(string name, int bones) => New("hkaSkeleton", ("name", name),
            ("parentIndices", Enumerable.Range(-1, bones).Select(i => (object)(short)i).ToArray()),
            ("bones", Enumerable.Range(0, bones).Select(i => New("hkaBone", ("name", $"{text}{i}"), ("lockTranslation", i % 2 == 0))).ToArray()),
            ("referencePose", Enumerable.Range(0, bones).Select(i => Pose(i)).ToArray()));

        private object Pose(int i)
        {
            var type = set.Registry.GetType("hkaSkeleton").Fields.Last(f => f.Name == "referencePose").Type.SubType;
            if (type.Kind != HavokType.TypeKind.Record) throw new InvalidDataException(type.Identity);
            return New(type.Identity, ("translation", new Vector4(i, 1.5f, -2, 0)), ("rotation", new Quaternion(0, 0, 0.25f * i, 1)),
                ("scale", Vector4.One));
        }

        /// <summary>
        /// Two objects that point at each other: of the first class with a pointer or list of pointers to its own kind,
        /// or else of the first two classes that can point to each other (hk2012 has none that points to itself).
        /// </summary>
        private object Loop(out string className)
        {
            var links = new List<(HavokType Type, HavokType.Member Field, Type Target)>();
            var is55 = set.Registry.GetType("hkVariant") != null;
            foreach (var type in Records(set.Registry).Where(t => t.Type != null && t.Hash != null && set.Registry.GetType(t.Type) == t))
            {
                var ancestor = type;
                while (ancestor.Parent != null) ancestor = ancestor.Parent;
                if ((!is55 && ancestor.Identity != "hkBaseObject") || !type.Serializable || type.Fields.Count > 40) continue;
                try { set.Instantiate(type); }
                catch (Exception) { continue; }

                foreach (var field in type.Fields.Where(f => !f.NonSerializable))
                {
                    var pointer = field.Type.Name == "hkArray" ? field.Type.SubType : field.Type;
                    if (pointer.Kind == HavokType.TypeKind.Pointer && pointer.SubType?.Type is { } target) links.Add((type, field, target));
                }
            }

            var (first, second) = links.Where(l => l.Target.IsAssignableFrom(l.Type.Type)).Select(l => (l, l))
                .Concat(from a in links from b in links where a.Target.IsAssignableFrom(b.Type.Type) && b.Target.IsAssignableFrom(a.Type.Type) select (a, b))
                .FirstOrDefault();
            if (first.Type == null) throw new InvalidDataException($"No classes of {set.Name} can point to each other.");
            className = first.Type.Identity;
            var start = New(first.Type.Identity);
            var end = New(second.Type.Identity, (second.Field.Name, second.Field.Type.Name == "hkArray" ? new[] { start, null } : start));
            var access = set.Access(start, first.Type);
            if (first.Field.Type.Name == "hkArray") ((IList)Get(access, first.Field.Name)).Add(end);
            else SetField(access, first.Type, first.Field.Name, end);
            return start;
        }

        public object Root()
        {
            var skeleton = Skeleton("Master", 3);
            var loop = Loop(out var loopClass);
            // 5.1 has another name for it
            var indices = set.Registry.GetType("hkaAnimationBinding").Fields.First(f => f.Name.EndsWith("TrackToBoneIndices")).Name;
            var binding = New("hkaAnimationBinding", (indices, new object[] { (short)0, (short)-1, (short)300 }), ("blendHint", (sbyte)1));
            var animation = New("hkaAnimationContainer", ("skeletons", new[] { skeleton, Skeleton("", 0), null, skeleton }), ("bindings", new[] { binding }));
            return New("hkRootLevelContainer", ("namedVariants", new[]
            {
                Variant("Merged Animation Container", "hkaAnimationContainer", animation), Variant("Loop", loopClass, loop),
                Variant("Shared", "hkaSkeleton", skeleton), Variant(null, "", null)
            }));
        }

        /// <summary>A small one, whose types lack those that <see cref="Extend" /> adds.</summary>
        public object SkeletonRoot() =>
            New("hkRootLevelContainer", ("namedVariants", new[] { Variant("Skeleton", "hkaSkeleton", Skeleton("Only", 2)) }));

        /// <summary>Adds an object whose array of pointers comes before a pointer: their order in the file tells the SDKs apart.</summary>
        public object WithRagdoll(object root)
        {
            var ragdoll = New("hkaRagdollInstance", ("constraints", new[] { New("hkpConstraintInstance", ("name", "joint")), null }),
                ("boneToRigidBodyMap", new object[] { 1, 2 }), ("skeleton", Skeleton("Ragdoll", 1)));
            var access = set.Access(root, set.Registry.GetType("hkRootLevelContainer"));
            ((IList)Get(access, "namedVariants")).Add(Variant("Ragdoll", "hkaRagdollInstance", ragdoll));
            return root;
        }

        public void Extend(object root)
        {
            var access = set.Access(root, set.Registry.GetType("hkRootLevelContainer"));
            ((IList)Get(access, "namedVariants")).Add(Variant("Added", "hkaAnimationContainer", New("hkaAnimationContainer")));
        }
    }

    private static object Get(IHavokFieldAccess access, string name) =>
        access.TryGetField(name, out var value) ? value : throw new MissingFieldException(name);

    /// <summary>The objects a root leads to, breadth first by field order, with pointers as their index.</summary>
    private static List<object> Dump(IHavokClassSet set, object root)
    {
        var objects = new List<object> { root };
        var ids = new Dictionary<object, int>(ReferenceEqualityComparer.Instance) { [root] = 0 };
        var dumped = new List<object>();

        object Reference(object target)
        {
            if (target == null) return null;
            if (!ids.TryGetValue(target, out var id))
            {
                ids.Add(target, id = objects.Count);
                objects.Add(target);
            }

            return new { Object = id };
        }

        object Value(HavokType type, object value)
        {
            switch (type.Kind)
            {
                case HavokType.TypeKind.Pointer:
                    return Reference(value);
                case HavokType.TypeKind.Record:
                    return Fields(type, value);
                case HavokType.TypeKind.Int:
                    return value is Color color ? (uint)color.ToArgb() : value is Enum e ? Convert.ChangeType(e, e.GetTypeCode()) : value;
                case HavokType.TypeKind.Array:
                    if (value is Vector4 v) return new[] { v.X, v.Y, v.Z, v.W };
                    if (value is Quaternion q) return new[] { q.X, q.Y, q.Z, q.W };
                    if (value != null && value.GetType() == set.Matrix3x3Type) return Rows(set.FromMatrix3x3(value), 3);
                    if (value is Matrix4x4 m) return Rows(m, 4);
                    if (type.Name == "hkReflect::Any") return Reference(value);
                    if (type.Name == "hkPropertyBag") return null;
                    var element = type.SubType.Name == "T[N]" ? type.SubType.SubType : type.SubType;
                    return ((IEnumerable)value ?? Array.Empty<object>()).Cast<object>().Select(x => Value(element, x)).ToList();
                default:
                    return value;
            }
        }

        float[] Rows(Matrix4x4 m, int rows) => Enumerable.Range(0, rows * 4).Select(i => m[i / 4, i % 4]).ToArray();

        object Fields(HavokType type, object value)
        {
            // A struct the class leaves null is written as a new one
            var access = set.Access(value ?? type.Instantiate(), type);
            var fields = new Dictionary<string, object>();
            foreach (var field in type.Fields.Where(f => !f.NonSerializable)) fields[field.Name] = Value(field.Type, Get(access, field.Name));
            return new { Type = type.Identity, Fields = fields };
        }

        for (var i = 0; i < objects.Count; i++) dumped.Add(Fields(set.Registry.GetType(objects[i].GetType()), objects[i]));
        return dumped;
    }

    private static void WriteFile(Fixtures fixtures, string name, HavokProfile profile, byte[] data, object values = null)
    {
        List<string> order = null;
        if (HavokFileInfo.Read(data).Container == HavokContainer.Packfile)
        {
            var set = HavokFile.ClassSetFor(profile);
            var serializer = new HavokPackfileSerializer(set);
            serializer.Read(data);
            order = serializer.LastObjects.OrderBy(o => o.Key).Select(o => set.Registry.GetType(o.Value.GetType()).Identity).ToList();
        }

        fixtures.Bytes($"{name}.hkx", data);
        if (values != null) fixtures.Json($"{name}.json", new { profile.Game, FileOrder = order, Objects = values });
        Infos.Add(new { File = $"{name}.hkx", Info = InfoOf(data) });
    }

    private static object InfoOf(byte[] data)
    {
        var info = HavokFileInfo.Read(data);
        return new
        {
            info.Container, info.Sdk, info.SdkVersion, info.HeaderVersion, info.PointerSize, info.BigEndian, info.UsesCompendium,
            info.CompendiumRef, info.CompendiumIds, info.ClassNames, info.Magic, Text = info.ToString()
        };
    }

    /// <summary>Reads a packfile with C# and writes it again, which must give the same file for it to be a fixture.</summary>
    private static object CheckPackfile(IHavokClassSet set, string name, byte[] data)
    {
        var serializer = new HavokPackfileSerializer(set);
        var root = serializer.Read(data);
        if (!serializer.Write(root).AsSpan().SequenceEqual(data)) throw new InvalidDataException($"C# writes {name} back differently.");
        return root;
    }

    private static void WritePackfiles(Fixtures fixtures)
    {
        foreach (var (name, profile) in Profiles.Where(p => p.Profile.Sdk <= HavokSdk.Hk2014))
        {
            var set = HavokFile.ClassSetFor(profile);
            var root = new Graph(set, "骨").Root();
            var data = WritePackfile(set, root, SourceFor(profile));
            WriteFile(fixtures, $"packfile/{name}", profile, data, Dump(set, root));
            CheckPackfile(set, name, data);
        }

        var ds3 = HavokFile.ClassSetFor(HavokProfile.DS3);
        var des = HavokFile.ClassSetFor(HavokProfile.DES);

        // HKX2's mode: nothing of the file read is kept
        var ds3Root = new Graph(ds3, "bone").Root();
        fixtures.Bytes("packfile/ds3_hkx2.hkx", new HavokPackfileSerializer(ds3) { PreserveSource = false }.Write(ds3Root));

        // A class the source's class names lack, and Latin-1 names
        var small = WritePackfile(ds3, new Graph(ds3, "é").SkeletonRoot(), null);
        WriteFile(fixtures, "packfile/ds3_small", HavokProfile.DS3, small, Dump(ds3, new HavokPackfileSerializer(ds3).Read(small)));
        var edited = CheckPackfile(ds3, "ds3_small", small);
        new Graph(ds3, "").Extend(edited);
        fixtures.Bytes("packfile/ds3_edited.hkx", new HavokPackfileSerializer(ds3).Write(edited));

        // Version 11 without an extended header, big-endian
        var bigEndian = new Source { Version = 11, PointerSize = 8, BigEndian = true, Contents = "hk_2014.1.0-r1" };
        ds3Root = new Graph(ds3, "bone").Root();
        WriteFile(fixtures, "packfile/ds3_big_endian", HavokProfile.DS3, WritePackfile(ds3, ds3Root, bigEndian), Dump(ds3, ds3Root));

        // Havok 5.5: pointers in member order, empty rows after the fixups, class names nothing uses, and hkClass
        // objects in __types__ that hkVariant points at
        var source = new Source { BigEndian = true, GlobalsInMemberOrder = true, TableLengths = [0x400, 0x100, 0x60] };
        var names = new List<byte>();
        foreach (var className in (string[])["hkClass", "hkClassMember", "hkUnusedClass", "hkaSkeleton"])
            names.AddRange([.. source.Bytes((uint)names.Count + 1), 9, .. Encoding.ASCII.GetBytes(className), 0]);
        // Two classes of 0x30 bytes, then their names
        var types = new byte[0x90];
        types[0x20] = 1;
        Encoding.ASCII.GetBytes("hkaSkeleton").CopyTo(types, 0x60);
        Encoding.ASCII.GetBytes("hkaAnimationContainer").CopyTo(types, 0x70);
        source = source with
        {
            ClassNames = names.ToArray(),
            TypesData = types,
            TypesLocal = [.. source.Bytes(0, 0x60, 0x30, 0x70), .. source.Bytes(~0u, ~0u, ~0u, ~0u)],
            TypesGlobal = source.Bytes(4, 1, 0x30, ~0u),
            TypesVirtual = [.. source.Bytes(0, 0, 5, 0x30, 0, 5), .. source.Bytes(~0u, ~0u)],
            TypeClasses = new Dictionary<string, uint> { ["hkaSkeleton"] = 0, ["hkaAnimationContainer"] = 0x30 }
        };
        var desGraph = new Graph(des, "骨");
        var desRoot = desGraph.WithRagdoll(desGraph.Root());
        var desData = WritePackfile(des, desRoot, source);
        WriteFile(fixtures, "packfile/des_types", HavokProfile.DES, desData, Dump(des, desRoot));
        CheckPackfile(des, "des_types", desData);

        // Capacity flags other than the usual ones, and bytes in members that aren't serialized
        var (patchedData, where) = PatchUnserialized(ds3, WritePackfile(ds3, new Graph(ds3, "bone").Root(), null));
        Console.WriteLine($"ds3_unserialized: {where}");
        CheckPackfile(ds3, "ds3_unserialized", patchedData);
        WriteFile(fixtures, "packfile/ds3_unserialized", HavokProfile.DS3, patchedData);
        var patchedRoot = new HavokPackfileSerializer(ds3).Read(patchedData);
        fixtures.Bytes("packfile/ds3_unserialized_hkx2.hkx", new HavokPackfileSerializer(ds3) { PreserveSource = false }.Write(patchedRoot));
    }

    /// <summary>Changes a packfile's objects where the file has bytes for unserialized members and array flags.</summary>
    private static (byte[], string) PatchUnserialized(IHavokClassSet set, byte[] data)
    {
        var serializer = new HavokPackfileSerializer(set);
        serializer.Read(data);
        // The data section is the third; its start is after its tag
        var start = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(0x50 + 2 * 0x40 + 20));
        var patched = new List<string>();
        foreach (var (offset, obj) in serializer.LastObjects.OrderBy(o => o.Key))
        {
            var type = set.Registry.GetType(obj.GetType());
            foreach (var field in type.Fields)
            {
                var at = start + (int)offset + field.Offset;
                if (field.NonSerializable && field.Type.Size > 0)
                {
                    for (var i = 0; i < field.Type.Size; i++) data[at + i] = (byte)(i + 1);
                    patched.Add($"{type.Identity}.{field.Name}");
                }
                else if (field.Type.Name == "hkArray" && data[at + 8] > 0)
                {
                    data[at + 15] = 0xC0;
                }
            }
        }

        if (patched.Count == 0) throw new InvalidDataException("Nothing is unserialized.");
        return (data, string.Join(", ", patched));
    }

    private static void WriteTagfiles(Fixtures fixtures)
    {
        foreach (var (name, profile) in Profiles.Where(p => p.Profile.Sdk > HavokSdk.Hk2014))
        {
            var set = HavokFile.ClassSetFor(profile);
            var dialect = HavokFile.DialectFor(profile.Sdk);
            var root = new Graph(set, "bone é").Root();
            var data = new HavokTagfileSerializer(set, dialect).Write(root);
            WriteFile(fixtures, $"tagfile/{name}", profile, data, Dump(set, root));
            fixtures.Json($"tagfile/{name}_types.json",
                HavokTagfileSerializer.ReadTypeDescriptions(data).Select(t => t == null ? "" : Describe(t)));

            // Types of its own that lack one the edit needs, so they are written out from the registry
            var small = new HavokTagfileSerializer(set, dialect).Write(new Graph(set, "bone").SkeletonRoot());
            WriteFile(fixtures, $"tagfile/{name}_small", profile, small);
            var edited = new HavokTagfileSerializer(set, dialect).Read(small);
            new Graph(set, "").Extend(edited);
            fixtures.Bytes($"tagfile/{name}_edited.hkx", new HavokTagfileSerializer(set, dialect).Write(edited));
            if (dialect.MemberExtraValues) WriteExtraValues(fixtures, name, set, dialect, edited);

            // Files that keep types without bodies, as many 2019 ones do
            var bodies = (byte[])data.Clone();
            var at = bodies.AsSpan().IndexOf(Encoding.ASCII.GetBytes(dialect.TypeBodiesSection));
            var size = (int)(BinaryPrimitives.ReadUInt32BigEndian(bodies.AsSpan(at - 4)) & 0x0FFFFFFF);
            bodies.AsSpan(at + 4, size - 8).Clear();
            WriteFile(fixtures, $"tagfile/{name}_no_bodies", profile, bodies);
            var rewritten = new HavokTagfileSerializer(set, dialect).Read(small);
            if (!new HavokTagfileSerializer(set, dialect).Write(rewritten).AsSpan().SequenceEqual(small))
                throw new InvalidDataException($"C# writes {name}_small back differently.");

            // The types in a compendium
            var types = HavokTagfileSerializer.ReadTypeDescriptions(data).Skip(1).Select(t => set.Registry.GetType(t.Identity)).ToList();
            var compendium = new HavokCompendium([0x1122334455667788, 5], types.Prepend(null).ToList(), profile.Sdk)
            {
                TopLevelTypes = types.Where(t => t.Hash != null).Take(5).ToList()
            };
            var compendiumData = new HavokTagfileSerializer(set, dialect).WriteCompendium(compendium);
            WriteFile(fixtures, $"tagfile/{name}_compendium", profile, compendiumData);
            var serializer = new HavokTagfileSerializer(set, dialect);
            serializer.LoadCompendium(compendiumData);
            if (!serializer.WriteCompendium(serializer.Compendium).AsSpan().SequenceEqual(compendiumData))
                throw new InvalidDataException($"C# writes {name}_compendium back differently.");
            WriteFile(fixtures, $"tagfile/{name}_uses_compendium", profile, serializer.Write(root));

            // A compendium with only the types it was asked for: those they refer to are added
            var partial = new HavokCompendium([7], [null, set.Registry.GetType("hkaSkeleton"), set.Registry.GetType("char")], profile.Sdk)
            {
                TopLevelTypes = [set.Registry.GetType("hkaSkeleton")]
            };
            fixtures.Bytes($"tagfile/{name}_partial_compendium.hkx", new HavokTagfileSerializer(set, dialect).WriteCompendium(partial));
        }

        var er = HavokFile.ClassSetFor(HavokProfile.ER);
        fixtures.Bytes("tagfile/er_legacy.hkx", new HavokTagfileSerializer(er, TagfileDialect.Hk2018Legacy).Write(new Graph(er, "bone é").Root()));
    }

    private static void WriteInfos(Fixtures fixtures)
    {
        byte[] tagfile = [0, 0, 0, 0x20, .. "TAG0"u8, 0x40, 0, 0, 0x10, .. "SDKV20190100"u8, 0x40, 0, 0, 8, .. "DATA"u8];
        byte[] packfile = new Source { Version = 9, Contents = "hk_2011.3.0-r1" }.Header();
        byte[][] files =
        [
            [], [1, 2, 3], [1, 2, 3, 4, 5, 6, 7, 8], "  <?xml version"u8.ToArray(), [0xEF, 0xBB, 0xBF, .. "<hktagfile>"u8],
            [0x1E, 0x0D, 0xB0, 0xCA, 0xCE, 0xFA, 0x11, 0xD0], [0xCA, 0xB0, 0x0D, 0x1E, 0xD0, 0x11, 0xFA, 0xCE],
            tagfile, tagfile[..20], [.. tagfile[..24], 0x40, 0, 0, 4, .. "DATA"u8], packfile, packfile[..0x30],
            new Source { Version = 5, Contents = "Havok-4.5.0-r1", BigEndian = true }.Header()
        ];
        foreach (var file in files) Infos.Add(new { Bytes = file.Select(b => (int)b), Info = InfoOf(file) });
        fixtures.Json("info.json", Infos);
    }

    #endregion
}
