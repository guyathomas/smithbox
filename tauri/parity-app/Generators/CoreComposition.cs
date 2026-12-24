using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.FaceGenEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Renderer;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Smithbox.Parity.CoreCompositionFixtures;

/// <summary>
/// The models that characters and faces are made of, for made-up params and the real file lists of the games, how weapons are held,
/// what the sliders of a face do and the lists of models. Each game is a .json with the params and all answers, and the two files
/// that are read: the skeleton and the FaceGen files.
/// </summary>
public sealed class CoreComposition : IFixtureGenerator
{
    public string Crate => "ed-preview";

    private static readonly ProjectType[] Games =
    [
        ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.DS2S, ProjectType.BB, ProjectType.DS3, ProjectType.SDT, ProjectType.ER,
        ProjectType.AC6, ProjectType.NR
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(CoreComposition).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        foreach (var game in Games)
        {
            var temp = Directory.CreateTempSubdirectory("CoreComposition").FullName;
            try
            {
                new Game(fixtures, game, temp).Write();
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
    }
}

/// <summary>A project of one game</summary>
internal sealed class Game(Fixtures fixtures, ProjectType game, string temp)
{
    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;

    private readonly Random _random = new((int)game * 31 + 7);
    private readonly Dictionary<string, Param> _params = [];
    private readonly Dictionary<string, object> _written = [];
    private readonly Dictionary<string, string> _files = [];
    private ProjectEntry _project;
    private string[] _parts;

    private static readonly int[] Dummies = [20, 21, 22, 30, 31, 100, 101, 102];

    public void Write()
    {
        Directory.CreateDirectory(Path.Join(temp, "project"));
        Files();
        _project = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        _project.VFS = new ProjectVFS(_project);
        _project.VFS.Initialize();
        _project.Locator = new ProjectFileLocator(_project);
        _project.Locator.Initialize(null, true).Wait();
        _project.Handler = new ProjectEditorHandler(_project);
        _project.Handler.ProjectData = new ProjectData(_project);
        _parts = _project.Locator.PartFiles.Entries.Select(e => e.Filename.ToLower()).Distinct().ToArray();
        Params();
        var data = _project.Handler.ParamData = new ParamData(_project);
        data.PrimaryBank = new("Primary", _project, _project.VFS.FS);
        data.PrimaryBank._params = _params;

        var answers = new
        {
            Game = game.ToString(),
            Files = _files,
            Params = _written,
            Rows = Rows().ToArray(),
            Loadouts = Loadouts().ToArray(),
            Bare = Sexes.Select(s => Masks(CharacterComposition.GetBareMasks(_project, s))).ToArray(),
            Slots = Enum.GetValues<CharacterSlot>().Select(s => Summary(CharacterComposition.GetSlotParts(_project, s))).ToArray(),
            CommonTextures = CharacterComposition.GetCommonTexture(_project) != null,
            Weapons = Weapons().ToArray(),
            DummyPlaces = game == ProjectType.DES ? null : Dummies.Append(999).Select(d => Place(CharacterComposition.GetWeaponPlacementAtDummy(_project, d))).ToArray(),
            Faces = Faces().ToArray(),
            Choices = Choices().ToArray(),
            SliderValues = SliderValues().ToArray(),
            Models = Models().ToArray()
        };
        // A line for each, as they are long
        var options = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping, NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals };
        var lines = answers.GetType().GetProperties().Select(p => $"\"{p.Name}\": {JsonSerializer.Serialize(p.GetValue(answers), options)}");
        fixtures.Bytes($"composition/{game}.json", Encoding.UTF8.GetBytes("{\n" + string.Join(",\n", lines) + "\n}\n"));
    }

    private static readonly string[] Sexes = [null, "m", "f"];

    // ---- Files

    private void Add(string path, byte[] data)
    {
        var name = $"{game}.{Path.GetFileName(path)}";
        fixtures.Bytes($"composition/{name}", data);
        _files[path] = name;
        var full = Path.Join(temp, "game", path);
        Directory.CreateDirectory(Path.GetDirectoryName(full));
        File.WriteAllBytes(full, data);
    }

    private static readonly ProjectType[] Old = [ProjectType.DES, ProjectType.DS1, ProjectType.DS1R];

    private byte[] Binder(params (string Name, byte[] Data)[] files)
    {
        var all = files.Select((f, i) => new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, i, $@"N:\GAME\data\{f.Name}", f.Data)).ToList();
        return Old.Contains(game) ? new BND3 { Files = all }.Write() : new BND4 { Files = all }.Write();
    }

    private float Float() => (float)(_random.NextDouble() * 2 - 1);

    private Vector3 Vector() => new(Float(), Float(), Float());

    private void Files()
    {
        // Demon's Souls has another kind of model, whose bones the C# reads but not its dummy polys
        if (game is not (ProjectType.DES or ProjectType.DS2S))
        {
            string[] names = ["Master", "Pelvis", "R_Hand", "R_Weapon", "L_Hand", "L_Weapon", "Spine"];
            short[] parents = [-1, 0, 1, 2, 1, 4, 1];
            var flver = new FLVER2 { Header = { Version = game == ProjectType.DS1 || game == ProjectType.DS1R ? 0x2000C : 0x20014 } };
            for (var i = 0; i < names.Length; i++)
                flver.Nodes.Add(new FLVER.Node
                {
                    Name = names[i], ParentIndex = parents[i], FirstChildIndex = -1, NextSiblingIndex = -1, PreviousSiblingIndex = -1, Translation = Vector(),
                    Rotation = Vector() * 3, Scale = i == 6 ? Vector3.Zero : Vector3.One + Vector() * 0.1f
                });
            foreach (var (id, i) in Dummies.Select((id, i) => (id, i)))
                flver.Dummies.Add(new FLVER.Dummy
                {
                    ReferenceID = (short)id, Position = Vector(), Forward = i == 5 ? Vector3.Zero : Vector(), Upward = i == 1 ? Vector3.Zero : Vector(), UseUpwardVector = i % 3 != 0,
                    // One at a bone that can't be inverted, one at none, one at one that isn't there
                    AttachBoneIndex = (short)(i == 6 ? 6 : i % 2 == 0 ? 3 : i == 3 ? 40 : -1), ParentBoneIndex = (short)(i == 7 ? -1 : i % 4 + 1)
                });
            // The first of several counts
            flver.Dummies.Add(new FLVER.Dummy { ReferenceID = (short)Dummies[0], Forward = Vector3.UnitX, ParentBoneIndex = 1 });
            Add(game is ProjectType.DS1 or ProjectType.DS1R && game == ProjectType.DS1 ? "chr/c0000.chrbnd" : "chr/c0000.chrbnd.dcx", Binder(("c0000.flver", flver.Write())));
        }

        if (game is ProjectType.NR or ProjectType.AC6 or ProjectType.DS2S)
            return;
        var ctl = Ctl();
        var files = new List<(string, byte[])> { ("si.ctl", ctl.Write()), ("Face.bmp", Bmp(5, 3)), ("face_M.bmp", Bmp(2, -4)), ("deep.bmp", [.. Bmp(5, 3)[..28], 32, .. Bmp(5, 3)[29..]]) };
        // C# takes a file that is missing for an empty one, so all have it
        files.Add(("face.flver", [1, 2, 3]));
        Add(game == ProjectType.DS1R ? "facegen/facegen.fgbnd" : "facegen/facegen.fgbnd.dcx", Binder([.. files]));
    }

    private byte[] Bmp(int width, int height)
    {
        var stride = (width * 3 + 3) & ~3;
        var data = new byte[54 + stride * Math.Abs(height)];
        _random.NextBytes(data.AsSpan(54));
        "BM"u8.CopyTo(data);
        BitConverter.TryWriteBytes(data.AsSpan(10), 54);
        BitConverter.TryWriteBytes(data.AsSpan(18), width);
        BitConverter.TryWriteBytes(data.AsSpan(22), height);
        data[28] = 24;
        return data;
    }

    private CTL Ctl()
    {
        const int gs = 12, ts = 7;
        float[] Floats(int count, float size = 1) => Enumerable.Range(0, count).Select(_ => Float() * size).ToArray();
        float[] Unit(int count)
        {
            var v = Floats(count);
            var length = MathF.Sqrt(v.Sum(x => x * x));
            return v.Select(x => x / length).ToArray();
        }
        // Like those of the games: mostly the scale of each mode
        float[] Density(int count) => Enumerable.Range(0, count * count).Select(i => (i % (count + 1) == 0 ? 1 : 0) + Float() * 0.05f).ToArray();
        List<CTL.LinearControl> Controls(int modes, int count, string kind) =>
            Enumerable.Range(0, count).Select(i => new CTL.LinearControl { Coefficients = Unit(modes), Label = $"{kind} {i} - less / more" }).ToList();
        CTL.OffsetControl Offset(float middle) => new()
        {
            GeometryCoefficients = Floats(gs, 2), GeometryOffset = middle, TextureCoefficients = Floats(ts, 2), TextureOffset = middle + 1
        };
        return new CTL
        {
            GeometryBasisVersion = 1, TextureBasisVersion = 2, GeometrySymmetricModes = gs, TextureSymmetricModes = ts, GeometrySymmetricControls = Controls(gs, 61, "Shape"),
            GeometryAsymmetricControls = [], TextureSymmetricControls = Controls(ts, 36, "Texture"), TextureAsymmetricControls = [],
            Races = Enumerable.Range(0, 5).Select(_ => new CTL.Race
            {
                Age = Offset(30), Gender = Offset(0),
                Morphs = Enumerable.Range(0, 4).Select(_ => new CTL.RaceMorph { GeometryCoefficients = Floats(gs), TextureCoefficients = Floats(ts), Offset = Float() }).ToList(),
                GeometryMean = Floats(gs, 0.2f), TextureMean = Floats(ts, 0.2f), CombinedDensity = Floats((gs + ts) * (gs + ts)), GeometryDensity = Density(gs), TextureDensity = Density(ts)
            }).ToList()
        };
    }

    // ---- Params

    private T Any<T>(IReadOnlyList<T> of) => of[_random.Next(of.Count)];

    /// <summary>A param of the game with rows that have only these fields set, those that the game has</summary>
    private void Table(string name, IEnumerable<(int Id, string Name, (string Field, double Value)[] Fields)> rows)
    {
        var path = Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", game.ToString(), "Defs", $"{name}.xml");
        if (!File.Exists(path))
            return;
        var param = new Param(PARAMDEF.XmlDeserialize(path, true), false, ulong.MaxValue);
        var written = new List<object>();
        foreach (var (id, rowName, fields) in rows)
        {
            var row = new Param.Row(id, rowName, param);
            row.SetRawData(new byte[param.RowSize]);
            param.AddRow(row);
            var set = new Dictionary<string, double>();
            foreach (var (field, value) in fields)
            {
                var column = param.Columns.FirstOrDefault(c => c.Def.InternalName.Equals(field, StringComparison.OrdinalIgnoreCase));
                if (column == null)
                    continue;
                column.SetValue(row, Convert.ChangeType(value, column.ValueType));
                set[column.Def.InternalName] = value;
            }
            written.Add(new { Id = id, Name = rowName, Fields = set });
        }
        _params[name] = param;
        _written[name] = written;
    }

    private static readonly (string Field, string Prefix)[] Slots = [("headEquip", "hd"), ("bodyEquip", "bd"), ("armEquip", "am"), ("legEquip", "lg")];

    private int[] Numbers(string prefix) => _parts.Where(p => p.StartsWith(prefix + "_") && p.Length == 9 && int.TryParse(p[5..], out _)).Select(p => int.Parse(p[5..])).Distinct().ToArray();

    private (string, double)[] Hidden_(int count)
    {
        // The names of the three ways that games have
        string[] names = [.. Enumerable.Range(0, 97).SelectMany(i => new[] { $"invisibleFlag{i:D2}", $"invisibleFlag_SexVer{i:D2}", $"Mask{i}", $"Mask{i:D2}" })];
        return Enumerable.Range(0, count).Select(_ =>
        {
            var name = Any(names);
            return (name, name.StartsWith("Mask") || name.Contains("SexVer") ? _random.Next(1, 4) : 1.0);
        }).DistinctBy(f => f.Item1.ToLowerInvariant()).ToArray();
    }

    private void Params()
    {
        // Bits that can't hold 2 and 3 are left out below
        var definitions = Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", game.ToString(), "Defs", "EquipParamProtector.xml");
        var wide = File.Exists(definitions)
            ? PARAMDEF.XmlDeserialize(definitions, true).Fields.Where(f => f.BitSize is -1 or > 1).Select(f => f.InternalName).ToHashSet(StringComparer.OrdinalIgnoreCase) : [];
        (string, double)[] Hides(int count) => Hidden_(count).Select(f => (f.Item1, wide.Contains(f.Item1) ? f.Item2 : 1)).ToArray();

        var protectors = new List<(int, string, (string, double)[])>();
        if (game == ProjectType.SDT)
        {
            for (var i = 0; i < 4; i++)
                protectors.Add((100000 + i * 1000, "Wolf", [(Slots[i].Field, 1), ("equipModelId", i == 0 ? 200 : Any(Numbers(Slots[i].Prefix))), ("equipModelGender", i == 0 ? 1 : 4), .. Hides(60)]));
        }
        else if (game != ProjectType.DES)
        {
            // Not for one slot only, so it doesn't count
            protectors.Add((9000, "Both", [("headEquip", 1), ("bodyEquip", 1), .. Hides(60)]));
            for (var i = 0; i < 4; i++)
                protectors.Add((10000 + i * 100, "Bare", [(Slots[i].Field, 1), .. Hides(200)]));
        }
        var armor = new List<int>[4];
        for (var i = 0; i < 4; i++)
        {
            armor[i] = [];
            var numbers = Numbers(Slots[i].Prefix).Append(9876).ToArray();
            var faces = Numbers("fc");
            for (var k = 0; k < 14; k++)
            {
                var id = 1000000 * (i + 1) + k * 10000;
                armor[i].Add(id);
                var model = k == 3 ? 0 : i == 0 && k < 3 && faces.Length > 0 ? Any(faces) : Any(numbers);
                protectors.Add((id, $"Armor {id}", [(Slots[i].Field, 1), ("equipModelId", model), ("equipModelGender", _random.Next(5)), .. Hides(120)]));
            }
        }
        Table("EquipParamProtector", protectors);

        var weapons = Numbers("wp").Append(9876).ToArray();
        Table("EquipParamWeapon", Enumerable.Range(0, 24).Select(i =>
            (i * 10000 + 10000, i % 5 == 0 ? "" : $"Weapon {i}", new (string, double)[] { ("equipModelId", i == 4 ? 0 : Any(weapons)), ("absorpParamId", i % 7 == 6 ? 77 : i) })).ToArray());
        Table("WepAbsorpPosParam", Enumerable.Range(0, 24).Select(i => (i, "", new (string, double)[]
        {
            ("isSkeletonBind", i % 6 == 5 ? 1 : 0), ("wepInvisibleType_0", _random.Next(9)), ("right_0", Any([.. Dummies, 555])), ("left_0", Any([.. Dummies, 555])), ("both_0", Any(Dummies)),
            ("leftBoth_0", Any(Dummies)), ("rightHang_0", Any(Dummies)), ("leftHang_0", Any(Dummies))
        })).ToArray());

        double Armor(int slot) => _random.Next(8) switch { 0 => -1, 1 => 0, 2 => 55, 3 => Any(armor[slot]) + _random.Next(1, 25), 4 => Any(armor[slot]) + _random.Next(1, 99) * 100, _ => Any(armor[slot]) };
        double Weapon() => _random.Next(8) switch { 0 => -1, 1 => 0, 2 => 55, 3 => _random.Next(1, 25) * 10000 + _random.Next(1, 100) * 100, _ => _random.Next(1, 25) * 10000 };
        Table("CharaInitParam", Enumerable.Range(0, 60).Select(i => (i * 10, $"Npc {i}", new (string, double)[]
        {
            ("npcPlayerSex", _random.Next(2)), ("equip_Helm", Armor(0)), ("equip_Armer", Armor(1)), ("equip_Armor", Armor(1)), ("equip_Gaunt", Armor(2)), ("equip_Leg", Armor(3)),
            ("equip_Wep_Right", Weapon()), ("equip_Wep_Left", Weapon())
        })).ToArray());

        foreach (var name in new[] { "FaceParam", "FaceGenParam" })
        {
            var path = Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", game.ToString(), "Defs", $"{name}.xml");
            if (!File.Exists(path))
                continue;
            var fields = PARAMDEF.XmlDeserialize(path, true).Fields.Where(f => f.DisplayType == PARAMDEF.DefType.u8 && f.BitSize == -1).Select(f => f.InternalName).ToArray();
            var pickers = PARAMDEF.XmlDeserialize(path, true).Fields.Select(f => f.InternalName).Where(FaceComposition.IsPartField).ToArray();
            int[] values = [0, 1, 2, 3, 5, 10, 11, 20, 100, 101, 102, 110, 111, 120, 121, 200, 210, 7];
            Table(name, Enumerable.Range(0, 6).Select(i => (i * 100, $"Face {i}",
                fields.Where(f => !FaceComposition.IsPartField(f)).Select(f => (f, (double)(i == 0 ? 128 : _random.Next(256)))).Concat(pickers.Select(f => (f, (double)Any(values)))).ToArray())).ToArray());
        }
        var range = Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", game.ToString(), "Defs", "FaceRangeParam.xml");
        if (File.Exists(range))
        {
            var fields = PARAMDEF.XmlDeserialize(range, true).Fields.Where(f => f.DisplayType == PARAMDEF.DefType.f32).Select(f => f.InternalName).ToArray();
            Table("FaceRangeParam", new[] { 1, 2 }.Select(id => (id, "", fields.Select((f, i) => (f, i % 4 == 0 ? 0 : id * 0.5 * i)).ToArray())).ToArray());
        }
    }

    // ---- Characters

    private static int[] Masks(int[] masks) => masks?.Select((m, i) => m == 0 ? i : -1).Where(i => i >= 0).ToArray();

    private static object Look(CharacterAppearance a) => new
    {
        Parts = a.Parts.Select(p => $"{p.Name}|{p.AttachNode}|{p.EquipParamId}|{p.Container}").ToArray(), Hidden = Masks(a.Masks), a.Head
    };

    private IEnumerable<object> Rows()
    {
        foreach (var id in Enumerable.Range(0, 60).Select(i => i * 10).Append(5).Append(-1))
            yield return new { Id = id, Own = Look(CharacterComposition.Resolve(_project, id)), Female = Look(CharacterComposition.Resolve(_project, id, id % 20 == 0)), IsFemale = id % 20 == 0 };
    }

    private IEnumerable<object> Loadouts()
    {
        for (var i = 0; i < 16; i++)
        {
            var loadout = new CharacterLoadout { IsFemale = i % 2 == 1 };
            foreach (var slot in Enum.GetValues<CharacterSlot>())
            {
                var all = CharacterComposition.GetSlotParts(_project, slot);
                if (all.Count > 0 && _random.Next(4) != 0)
                    loadout.Parts[slot] = _random.Next(8) == 0 ? "bd_m_9999" : Any(all);
            }
            // Of a row's armor
            if (i > 8 && _params.TryGetValue("EquipParamProtector", out var protectors))
            {
                var row = Any(protectors.Rows);
                var slot = Array.FindIndex(Slots, s => CharacterComposition.GetValue(row, s.Field) != 0);
                var name = CharacterComposition.GetSlotParts(_project, (CharacterSlot)slot).FirstOrDefault(p => p.EndsWith($"{CharacterComposition.GetValue(row, "equipModelId"):D4}"));
                if (name != null)
                    loadout.Parts[(CharacterSlot)slot] = name;
            }
            var look = CharacterComposition.Resolve(_project, loadout);
            string[] extra = [.. _parts.Where(p => p.StartsWith("fg_") || p.StartsWith("hr_") || p.StartsWith("fc_")).OrderBy(_ => _random.Next()).Take(3), "nothing", "face"];
            // The outfit that the C# takes an armor part from is told by its names
            yield return new
            {
                loadout.IsFemale, Parts = loadout.Parts.ToDictionary(p => p.Key.ToString(), p => p.Value), Look = Look(look), Extra = extra,
                WithExtra = Look(CharacterComposition.Resolve(_project, loadout.IsFemale, extra, look)), BareWithExtra = Look(CharacterComposition.Resolve(_project, loadout.IsFemale, extra)),
                Bare = Look(CharacterComposition.Resolve(_project, loadout.IsFemale, [])), BareRow = Look(CharacterComposition.Resolve(_project, loadout.IsFemale, extra[..1], CharacterComposition.Resolve(_project, i * 10, loadout.IsFemale)))
            };
        }
    }

    // ---- Weapons

    private static float[] Numbers(Matrix4x4 m) => [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];

    private static object Place((string Node, Matrix4x4 Offset)? place) => place is { } p ? new { p.Node, Offset = Numbers(p.Offset) } : null;

    private IEnumerable<object> Weapons()
    {
        var skeleton = typeof(CharacterComposition).GetMethod("GetSkeleton", Hidden).Invoke(null, [_project]);
        var attach = typeof(CharacterComposition).GetMethod("GetWeaponAttachment", Hidden);
        var names = CharacterComposition.GetSlotParts(_project, CharacterSlot.RightHand);
        if (names.Count == 0)
            yield break;
        var known = _params.TryGetValue("EquipParamWeapon", out var weapons)
            ? weapons.Rows.Select(r => $"wp_a_{CharacterComposition.GetValue(r, "equipModelId"):D4}").Where(names.Contains) : [];
        foreach (var name in known.Append(names[0]).Append(names[^1]).Distinct())
            foreach (var left in new[] { false, true })
            {
                var part = CharacterComposition.GetWeaponPart(_project, name, left);
                yield return new
                {
                    Name = name, Left = left, part.EquipParamId, Title = CharacterComposition.GetWeaponName(_project, name), Invisible = CharacterComposition.GetWeaponInvisibleType(_project, part),
                    Held = Place(((string, Matrix4x4))attach.Invoke(null, [_project, part, skeleton])),
                    Places = Enum.GetValues<WeaponLocation>().Select(l => Place(CharacterComposition.GetWeaponPlacement(_project, part, l))).ToArray()
                };
            }
    }

    // ---- Faces

    private static readonly string[] PartFields =
    [
        "face_partsId", "facePartsId", "eye_partsId", "eyeLPartsId", "eyeRPartsId", "eyebrow_partsId", "beard_partsId", "eyelash_partsId", "accessories_partsId", "hair_partsId", "hairStyle", "age"
    ];

    private static string Part(FacePart p) => $"{p.Field}|{p.Value}|{p.Model}|{p.IsFallback}|{p.Body}|{p.Label}";

    private IEnumerable<object> Faces()
    {
        var data = FaceGenModelData.Get(_project);
        foreach (var name in new[] { "FaceParam", "FaceGenParam" })
        {
            if (!_params.TryGetValue(name, out var param))
                continue;
            var rows = param.Rows.Select((row, i) =>
            {
                var shape = FaceGenModel.ShapeCoefficients(_project, param, row);
                var texture = FaceGenModel.TextureCoefficients(_project, param, row);
                var field = param.AppliedParamdef.Fields.First(f => FaceGenParams.ParseFaceGenField(f.InternalName) != null).InternalName;
                var overrides = new Dictionary<string, int> { [field] = 200, ["age"] = 10, ["caricatureTexture"] = 90 };
                var fit = shape != null && i < 3 ? FaceGenModel.SlidersFromCoefficients(_project, param, i == 2 ? shape.Select(s => s * 3).ToArray() : shape, i == 1 ? null : texture) : null;
                return new
                {
                    row.ID, Male = FaceComposition.Resolve(_project, row, false).Select(Part).ToArray(), Female = FaceComposition.Resolve(_project, row, true).Select(Part).ToArray(), Shape = shape, Texture = texture,
                    Overridden = field, ShapeOverridden = FaceGenModel.ShapeCoefficients(_project, param, row, overrides), TextureOverridden = FaceGenModel.TextureCoefficients(_project, param, row, overrides),
                    Fit = fit == null ? null : new { Fields = fit.Fields.Select(f => $"{f.Key}={f.Value}").ToArray(), fit.ShapeRms, fit.TextureRms }
                };
            }).ToArray();
            yield return new
            {
                Param = name, StoresModes = FaceGenParams.StoresModes(param), Rows = rows,
                Ranges = param.AppliedParamdef.Fields.Select(f => f.InternalName).Where(f => f != null).ToDictionary(f => f, f => FaceGenModel.GameRange(_project, param, f) is { } r ? new[] { r.Min, r.Max } : null)
            };
        }
    }

    private IEnumerable<object> Choices()
    {
        foreach (var field in PartFields)
            foreach (var female in new[] { false, true })
                yield return new
                {
                    Field = field, Female = female, All = FaceComposition.GetChoices(_project, field, female).Select(c => $"{c.Value}|{c.Model}").ToArray(),
                    Values = new[] { -1, 0, 3, 45, 99, 100, 110, 121, 152, 250, 1000 }.Select(v => Part(FaceComposition.Resolve(_project, field, v, female))).ToArray()
                };
    }

    private IEnumerable<object> SliderValues()
    {
        var data = FaceGenModelData.Get(_project);
        object Image(string name) => data.Image(name) is { } i ? new { i.Width, i.Height, Rgb = Convert.ToHexString(i.Rgb) } : null;
        yield return new
        {
            Path = data.BinderPath, Labels = new[] { data.GeometryLabel(0), data.GeometryLabel(60), data.GeometryLabel(61), data.TextureLabel(35), data.TextureLabel(-1) },
            Images = new[] { "face.bmp", "face_m.bmp", "deep.bmp", "none.bmp" }.Select(Image).ToArray()
        };
        foreach (var field in new[] { "age", "gender", "caricatureGeometry", "caricatureTexture", "faceGeoData00", "facegeodata21", "faceGeoData60", "faceTexData35", "faceTexData1", "skin" })
            yield return new { Field = field, Id = FaceGenModel.SliderId(field), Values = new[] { 0, 1, 128, 255 }.Select(b => FaceGenModel.SliderValue(_project, field, b)).ToArray() };
    }

    // ---- Lists of models

    /// <summary>The lists are long, and the tests have the same files to make them of</summary>
    private static string Summary(IEnumerable<string> lines)
    {
        var all = lines.ToArray();
        var hash = Encoding.UTF8.GetBytes(string.Join('\n', all)).Aggregate(0xcbf29ce484222325UL, (h, b) => (h ^ b) * 0x100000001b3UL);
        return $"{all.Length} {all.FirstOrDefault()} {all.LastOrDefault()} {hash:x16}";
    }

    private IEnumerable<object> Models()
    {
        _project.Handler.ProjectData.Aliases ??= [];
        ProjectAliasType[] types = [ProjectAliasType.Characters, ProjectAliasType.Assets, ProjectAliasType.MapPieces];
        foreach (var type in types)
        {
            var path = Path.Join(AppContext.BaseDirectory, "Assets", "Aliases", ProjectUtils.GetGameDirectory(_project), $"{type}.json");
            if (File.Exists(path))
                _project.Handler.ProjectData.Aliases[type] = JsonSerializer.Deserialize<List<AliasEntry>>(File.ReadAllText(path));
        }
        static string Line(ModelChoice c) => $"{c.ID}|{c.ModelName}|{c.Alias}|{string.Join(',', c.Tags)}";
        yield return new { Kind = "characters", Summary = Summary(ModelFileChoices.Characters(_project).Select(Line)) };
        yield return new { Kind = "assets", Summary = Summary(ModelFileChoices.Assets(_project).Select(Line)) };
        foreach (var map in _project.Locator.MapFiles.Entries.Select(e => e.Filename).Where(m => m.StartsWith('m')).Distinct().OrderBy(m => m, StringComparer.Ordinal).Where((_, i) => i % 7 == 0).Take(12).Append("m10_01_00_00").Append(""))
            yield return new { Kind = map, Summary = Summary(ModelFileChoices.MapPieces(_project, map).Select(Line)) };
    }
}
