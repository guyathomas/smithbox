using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Editors.Viewport;
using StudioCore.Renderer;
using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.RegularExpressions;

namespace Smithbox.Parity.MapLightingFixtures;

/// <summary>
/// How maps are lit by made-up GPARAMs that have all the fields that are read, at different times of day.
/// </summary>
public sealed class MapLighting : IFixtureGenerator
{
    public string Crate => "ed-map";

    private const BindingFlags All = BindingFlags.Static | BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    private readonly Random Random = new(1907);

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        ProjectType[] games = [ProjectType.ER, ProjectType.SDT, ProjectType.DS3, ProjectType.BB];
        fixtures.Json("lighting/gparams.json", games.SelectMany(game => Game(fixtures, game)).ToArray());
        CFG.Current = new CFG();
        fixtures.Json("lighting/draw-params.json", DrawParams());
        fixtures.Json("lighting/volumes.json", new { Regions = Regions(), Bakes = Bakes(), Probes = Probes() });
        fixtures.Json("lighting/rendering-tool.json", new { Numbers = Numbers(), Medians = Medians() });
    }

    /// <summary>The number formats of the tables in the Rendering tool</summary>
    private object[] Numbers()
    {
        float[] fixedOnes = [0f, 1f, -1f, 0.004f, 1e-05f, 0.06f, 1.23456f, 99.95f, 999.4f, 999.6f, 1234.5f, 0.00012349f, 1.5e-06f, 100f, 0.0005f, -0.0004f, 24f];
        var numbers = fixedOnes.Concat(Enumerable.Range(0, 40).Select(_ => (float)((Random.NextDouble() - 0.3) * Math.Pow(10, Random.Next(-7, 6)))));
        return numbers.Select(n => (object)new
        {
            Bits = BitConverter.SingleToUInt32Bits(n), General = $"{n:G3}", Three = $"{n:0.###}", Color = GparamLightingBank.FormatColor(new Vector4(n, 1, -n, n)),
            Angle = GparamLightingBank.FormatAngle(new Vector2(n, 0.5f))
        }).ToArray();
    }

    /// <summary>Which volume the editors without maps borrow, of made-up ones</summary>
    private object[] Medians()
    {
        var find = typeof(ViewportEnvironment).GetMethod("FindMedianVolume", All)!;
        return Enumerable.Range(0, 30).Select(round =>
        {
            var volumes = new IrradianceVolumeBank.MapVolumes();
            var infos = new List<object>();
            for (var id = Random.Next(3); id < Random.Next(2, 12); id += Random.Next(1, 4))
            {
                foreach (var bake in Enumerable.Range(0, Random.Next(1, 4)))
                {
                    var light = round % 6 == 5 ? 0f : MathF.Round((float)(Random.NextDouble() * 2 - 0.4), 2);
                    volumes.Infos[(id, bake)] = new IVINFO { ShLuminance = new Vector4(0, 0, 0, light) };
                    infos.Add(new { Id = id, Bake = bake, Light = light });
                }
            }
            return (object)new { Infos = infos, Median = (int)find.Invoke(null, [volumes])! };
        }).ToArray();
    }

    private object DrawParams()
    {
        var root = typeof(MapLighting).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The IDs of a map, and one that has none in the area
        int[] ids = [0, 1, 2, 5];
        var rows = new Dictionary<string, SortedDictionary<int, SortedDictionary<string, float>>>();
        var bank = new Dictionary<string, Param>();
        foreach (var name in DrawParamLightingBank.Banks)
        {
            var param = new Param(PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "DES", "Defs", name + ".xml"), true), false, ulong.MaxValue);
            var made = rows[name] = [];
            foreach (var id in ids)
            {
                var row = new Param.Row(id, $"Row {id}", param);
                row.SetRawData(new byte[param.RowSize]);
                var values = made[id] = new(StringComparer.Ordinal);
                foreach (var cell in row.Cells.Where(cell => cell.Value is not byte[]))
                {
                    var field = cell.Def.InternalName;
                    // Some are off, and some are the wrong way round
                    var value = field switch
                    {
                        "fogBeginZ" or "beginDist" => Random.Next(-5, 60),
                        "fogEndZ" or "endDist" or "fadeBeginDist" => Random.Next(4) == 0 ? 0 : Random.Next(20, 90),
                        "fadeDist" => Random.Next(-1, 20),
                        "grayKeyValue" or "minAdaptedLum" or "maxAdapredLum" or "adaptSpeed" => Number(0, 0.6f),
                        _ when field.StartsWith("degRot") || field.StartsWith("lightDeg") => Random.Next(-180, 180),
                        _ when field.StartsWith("env") && !field.Contains("col") => Random.Next(120),
                        _ when field.StartsWith("bright") || field.StartsWith("contrast") || field.StartsWith("satur") => Number(0, 2),
                        _ => Random.Next(5) == 0 ? 0 : Random.Next(cell.Value is sbyte ? 120 : 255),
                    };
                    cell.Value = Convert.ChangeType(value, cell.Value.GetType());
                    values[field] = Convert.ToSingle(cell.Value);
                }
                param.AddRow(row);
            }
            bank[$"m02_{name}"] = param;
        }
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = ProjectType.DES } };
        project.Handler = Blank<ProjectEditorHandler>();
        project.Handler.ParamData = Blank<ParamData>();
        project.Handler.ParamData.PrimaryBank = new("Primary", project, null) { _params = bank };
        var lighting = new DrawParamLightingBank(project);
        var cases = Enumerable.Range(0, 12).Select(round =>
        {
            int Id() => round < 4 ? ids[round] : Random.Next(7);
            var chosen = new DrawParamRows(Id(), Id(), Id(), Id(), Id());
            var found = lighting.Resolve("m02_00_00_00", chosen);
            var angle = found.Shadow.LightAngle;
            return new
            {
                Rows = new[] { chosen.Light, chosen.ToneMap, chosen.Shadow, chosen.ToneCorrect, chosen.Fog },
                found.File,
                found.Sources,
                Scene = Values(found),
                Models = Values(found.Models),
                Angle = angle is { } a ? new[] { a.X, a.Y } : null,
                Textures = found.Env.Enabled ? found.Env.SpecularTextures.Prepend(found.Env.DiffuseTexture).ToArray() : [],
                Env = new[] { found.Env.DiffuseColor, found.Env.SpecularColor }.SelectMany(v => new[] { v.X, v.Y, v.Z, v.W }).ToArray(),
            };
        }).ToArray();
        return new { Banks = rows, Cases = cases };
    }

    private float Number(float min, float max) => MathF.Round(min + (max - min) * Random.NextSingle(), 3);

    private IEnumerable<object> Game(Fixtures fixtures, ProjectType game)
    {
        string[] names = game == ProjectType.ER ? ["m10_00_0000", "m10_00_0002", "m00_00_0002_weatheroutdoor", "m00_00_0000_weatherbase", "mapbase", "default"] : ["m10_00_0000", "mapbase", "default"];
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game } };
        project.Locator = Blank<ProjectFileLocator>();
        project.Locator.GparamFiles = new FileDictionary { Entries = names.Select(name => new FileDictionaryEntry { Filename = name, Path = $"/param/drawparam/{name}.gparam.dcx" }).ToHashSet() };
        project.Handler = Blank<ProjectEditorHandler>();
        var bank = new GparamLightingBank(project);
        typeof(GparamLightingBank).GetField("LutsLoaded", All).SetValue(bank, true);

        var files = (Dictionary<string, GPARAM>)typeof(GparamLightingBank).GetField("Files", All).GetValue(bank);
        foreach (var name in names)
            files[name] = null;

        // What it asks for, and of which type each of that is
        bank.IsRenderedGroup("");
        var asked = (HashSet<(string Group, string Field)>)typeof(GparamLightingBank).GetField("RenderedFields", All).GetValue(bank);
        var kinds = new List<(string Group, string Field, Type Type)>();
        foreach (var (group, field) in asked.OrderBy(f => f.Group, StringComparer.Ordinal).ThenBy(f => f.Field, StringComparer.Ordinal).ToArray())
        {
            foreach (var type in new[] { typeof(Vector4), typeof(Vector3), typeof(Vector2), typeof(float) })
            {
                var probe = new GPARAM { Version = GPARAM.GparamVersion.V5, WideStrings = true, Data30 = [], UnkParamExtras = [] };
                probe.Params.Add(new GPARAM.Param { Key = group, Name = group });
                probe.Params[0].Fields.Add(Field(field, type, [(0, 0, One(type))]));
                bank.FileOverride = name => name == "default" ? probe : null;
                if (bank.Resolve(null, null, 0, 12, 0).Sources.ContainsKey(field))
                {
                    kinds.Add((group, field, type));
                    break;
                }
            }
        }
        if (kinds.Count != asked.Count)
            throw new InvalidOperationException($"{asked.Count - kinds.Count} fields of {game} have no type");
        bank.FileOverride = null;

        foreach (var name in names)
        {
            var gparam = new GPARAM { Version = GPARAM.GparamVersion.V5, WideStrings = true, Data30 = [], UnkParamExtras = [] };
            foreach (var group in kinds.GroupBy(kind => kind.Group))
            {
                var param = new GPARAM.Param { Key = group.Key, Name = group.Key };
                // The more special a file is, the less it has
                foreach (var kind in group.Where(_ => Random.Next(100) < (name == "default" ? 85 : 45)))
                    param.Fields.Add(Field(kind.Field, kind.Type));
                if (param.Fields.Count > 0)
                    gparam.Params.Add(param);
            }
            var bytes = gparam.Write(DCX.Type.DCX_DFLT_10000_44_9);
            fixtures.Bytes($"lighting/{game}/{name}.gparam.dcx", bytes);
            files[name] = GPARAM.Read(bytes);
        }

        var viewport = CFG.Current.Viewport;
        for (var round = 0; round < 6; round++)
        {
            viewport.Viewport_Map_Lighting_File = round % 4 == 3 ? "default" : "";
            viewport.Viewport_Map_Lighting_Weather = game == ProjectType.ER ? new[] { 0, 77, 2 }[round % 3] : 0;
            viewport.Viewport_Map_Lighting_Weather_Outdoor = round % 5 != 0;
            viewport.Viewport_Map_Lighting_Hours = round == 0 ? 12 : Number(-3, 27);
            var lighting = bank.ResolveCached("m10_00_00_00", viewport.Viewport_Map_Lighting_File);
            yield return new
            {
                Game = game.ToString(),
                File = viewport.Viewport_Map_Lighting_File,
                Weather = viewport.Viewport_Map_Lighting_Weather,
                Outdoor = viewport.Viewport_Map_Lighting_Weather_Outdoor,
                Hours = viewport.Viewport_Map_Lighting_Hours,
                Asked = round == 0 ? asked.Select(f => new[] { f.Group, f.Field }).ToArray() : [],
                Chosen = lighting.File,
                Overlays = lighting.WeatherOverlays,
                lighting.Sources,
                Scene = Values(lighting),
                Models = Values(lighting.Models),
            };
        }
    }

    private static object One(Type type) => type == typeof(Vector4) ? Vector4.One : type == typeof(Vector3) ? Vector3.One : type == typeof(Vector2) ? Vector2.One : 1.0f;

    /// Numbers are kept as different types, as in the files
    private GPARAM.IField Field(string name, Type type)
    {
        var isId = name.Contains("Id") || name.Contains("Type") || name.Contains("Mode");
        var kind = type != typeof(float) ? type == typeof(Vector4) && Random.Next(2) == 0 ? typeof(Color) : type
            : isId ? typeof(int)
            : new[] { typeof(float), typeof(float), typeof(float), typeof(int), typeof(bool), typeof(byte), typeof(uint), typeof(short) }[Random.Next(8)];
        var ids = Random.Next(5) switch { 0 => new[] { 0, 100 }, 1 => [100], 2 => [7], _ => [0] };
        var values = new List<(int, float, object)>();
        foreach (var id in ids)
        {
            foreach (var hours in new[] { 0, 4, 8, 12, 15, 21, 22.5f }.Where(_ => Random.Next(3) == 0).DefaultIfEmpty(0))
                values.Add((id, hours, Any(kind, isId)));
        }
        return Field(name, kind, values);
    }

    private object Any(Type type, bool isId)
    {
        if (type == typeof(Vector4))
            return new Vector4(Number(0, 1), Number(0, 1), Number(0, 1), Number(0, 4));
        if (type == typeof(Vector3))
            return new Vector3(Number(0, 9), Number(0, 9), Number(0, 9));
        if (type == typeof(Vector2))
            return new Vector2(Number(-4, 4), Number(-4, 4));
        if (type == typeof(Color))
            return Color.FromArgb(Random.Next(256), Random.Next(256), Random.Next(256), Random.Next(256));
        if (type == typeof(float))
            return Random.Next(6) == 0 ? 0 : Number(-1, 6);
        if (type == typeof(bool))
            return Random.Next(2) == 0;
        return Convert.ChangeType(Random.Next(isId ? 4 : 9), type);
    }

    private static GPARAM.IField Field(string name, Type type, List<(int Id, float Hours, object Value)> values)
    {
        GPARAM.IField Make<T, F>() where F : GPARAM.Field<T>, new()
        {
            var field = new F { Key = name, Name = name, Capacity = (short)values.Count };
            field.Values.AddRange(values.Select(v => new GPARAM.FieldValue<T> { ID = v.Id, TimeOfDay = v.Hours, Value = (T)v.Value }));
            return field;
        }
        return type switch
        {
            _ when type == typeof(Vector4) => Make<Vector4, GPARAM.Vector4Field>(),
            _ when type == typeof(Vector3) => Make<Vector3, GPARAM.Vector3Field>(),
            _ when type == typeof(Vector2) => Make<Vector2, GPARAM.Vector2Field>(),
            _ when type == typeof(Color) => Make<Color, GPARAM.ColorField>(),
            _ when type == typeof(int) => Make<int, GPARAM.IntField>(),
            _ when type == typeof(bool) => Make<bool, GPARAM.BoolField>(),
            _ when type == typeof(byte) => Make<byte, GPARAM.ByteField>(),
            _ when type == typeof(uint) => Make<uint, GPARAM.UintField>(),
            _ when type == typeof(short) => Make<short, GPARAM.ShortField>(),
            _ => Make<float, GPARAM.FloatField>(),
        };
    }

    /// <summary>
    /// Which volume a region shows. The names are such as are in the games, and some that aren't.
    /// </summary>
    private object Regions()
    {
        string[] names = ["GIIVBOX003", "envbox_120", "Volume 9:A", "Volume  -1", "too long_012", "short_1", "Region_/00", "Region_1é5"];
        var found = new List<object>();
        foreach (var game in new[] { ProjectType.ER, ProjectType.NR, ProjectType.AC6 })
        {
            var bank = new IrradianceVolumeBank(new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game } });
            foreach (var name in names)
            {
                foreach (var isBox in new[] { true, false })
                {
                    foreach (var (number, isFixed, uses) in new[] { (-1, -1, 1), (12, -1, 1), (12, 7, 1), (-1, 0, 1), (3, 4, 0) })
                    {
                        MSB.Shape shape = isBox ? new MSB.Shape.Box() : new MSB.Shape.Sphere();
                        object region = game switch
                        {
                            ProjectType.ER => new MSBE.Region.EnvironmentMapEffectBox { Name = name, Shape = shape },
                            ProjectType.NR => new MSB_NR.Region.EnvMapEffectBox { Name = name, Shape = shape },
                            _ => new MSB_AC6.Region.EnvMapEffectBox { Name = name, Shape = shape },
                        };
                        var values = new Dictionary<string, int> { ["EnvMapNumber"] = number };
                        if (game == ProjectType.AC6)
                            (values["FixedEnvMapNumber"], values["UseIrradianceVolume"]) = (isFixed, uses);
                        foreach (var (field, value) in values)
                        {
                            var property = region.GetType().GetProperty(field)!;
                            property.SetValue(region, Convert.ChangeType(value, property.PropertyType));
                        }
                        var volume = bank.ResolveVolumeId(region, out var source);
                        found.Add(new { Game = game.ToString(), Name = name, IsBox = isBox, Values = values, Volume = volume, Source = source.ToString() });
                    }
                }
            }
        }
        return found;
    }

    /// <summary>
    /// The bakes that are shown at a time of day, and when the user chooses them.
    /// </summary>
    private object Bakes()
    {
        var found = new List<object>();
        foreach (var game in new[] { ProjectType.ER, ProjectType.AC6 })
        {
            for (var i = 0; i < 60; i++)
            {
                CFG.Current = new CFG();
                var settings = CFG.Current.Viewport;
                settings.Viewport_Map_Lighting = Random.Next(5) > 0;
                settings.Viewport_Map_Lighting_Follow_Bakes = Random.Next(5) > 0;
                settings.Viewport_Map_Lighting_Hours = i < 25 ? i : Number(0, 24);
                settings.Viewport_GI_Bake = Random.Next(7);
                settings.Viewport_GI_Bake_Blend = Random.Next(2) == 0;
                settings.Viewport_GI_Blend_Bake = Random.Next(7);
                settings.Viewport_GI_Blend_Ratio = Random.Next(4) == 0 ? 0 : Number(0, 1);
                var bank = new IrradianceVolumeBank(new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game } });
                var (from, to, ratio) = bank.ResolveBakes(Array.Empty<string>());
                // As a volume is then drawn
                var blends = to >= 0 && to != from && ratio > 0;
                found.Add(new
                {
                    Game = game.ToString(),
                    settings.Viewport_Map_Lighting,
                    settings.Viewport_Map_Lighting_Follow_Bakes,
                    settings.Viewport_Map_Lighting_Hours,
                    settings.Viewport_GI_Bake,
                    settings.Viewport_GI_Bake_Blend,
                    settings.Viewport_GI_Blend_Bake,
                    settings.Viewport_GI_Blend_Ratio,
                    From = from,
                    To = blends ? to : -1,
                    Ratio = blends ? ratio : 0,
                });
            }
        }
        CFG.Current = new CFG();
        return found;
    }

    /// <summary>
    /// What the shaders get of the light probes of a map that is turned and moved.
    /// </summary>
    private object Probes()
    {
        var bank = typeof(LightProbeGridBank);
        var gridType = bank.GetNestedType("Grid", All)!;
        var build = bank.GetMethod("BuildEntry", All)!;
        var handle = typeof(TexturePool.TextureHandle);
        var number = handle.GetField("<TexHandle>k__BackingField", All)!;
        var found = new List<object>();
        for (var i = 0; i < 8; i++)
        {
            var grid = Activator.CreateInstance(gridType)!;
            void Set(string field, object value) => gridType.GetField(field)!.SetValue(grid, value);
            int[] counts = [Random.Next(1, 12), Random.Next(1, 5), Random.Next(1, 12)];
            var origin = new Vector3(Number(-90, 90), Number(-20, 20), Number(-90, 90));
            var spacing = new Vector3(Number(0.05f, 6), Number(0.05f, 6), Number(0.05f, 6));
            (string, object)[] fields = [("CountX", counts[0]), ("CountY", counts[1]), ("CountZ", counts[2]), ("Origin", origin), ("Spacing", spacing)];
            foreach (var (field, value) in fields)
                Set(field, value);
            var textures = new TexturePool.TextureHandle[4];
            for (var t = 0; t < 4; t++)
            {
                textures[t] = (TexturePool.TextureHandle)RuntimeHelpers.GetUninitializedObject(handle);
                number.SetValue(textures[t], (uint)(i * 4 + t + 1));
            }
            Set("Textures", textures);
            var turned = Matrix4x4.CreateRotationY(Number(-3, 3)) * Matrix4x4.CreateRotationX(Number(-1, 1));
            var world = i == 0 ? Matrix4x4.Identity : turned * Matrix4x4.CreateTranslation(Number(-50, 50), Number(-50, 50), Number(-50, 50));
            var color = new Vector3(Number(0, 2), Number(0, 2), Number(0, 2));
            var record = (IrradianceVolumeData)build.Invoke(null, [grid, world, i, color])!;
            found.Add(new
            {
                Counts = counts,
                Origin = Floats(origin),
                Spacing = Floats(spacing),
                World = Floats(world),
                Color = Floats(color),
                // The last of what the shaders read. The rest of it is empty.
                Record = Floats(record)[..60],
                Textures = Enumerable.Range(i * 4 + 1, 4).ToArray(),
            });
        }
        return found;
    }

    private static float[] Floats<T>(T value) where T : struct
        => System.Runtime.InteropServices.MemoryMarshal.Cast<T, float>(System.Runtime.InteropServices.MemoryMarshal.CreateReadOnlySpan(ref value, 1)).ToArray();

    /// All numbers by their path, as the port calls them
    private static SortedDictionary<string, string> Values(object lighting)
    {
        // Only for the C#, or compared on their own
        string[] left = ["File", "LightSetId", "Hours", "WeatherOverlays", "Models", "Sources", "Env", "Luts", "Slot", "NextSlot", "LightAngle"];
        var found = new SortedDictionary<string, float[]>(StringComparer.Ordinal);
        void Add(object of, string path)
        {
            foreach (var field in of.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public).Where(f => !left.Contains(f.Name)))
            {
                var name = field.Name switch
                {
                    "Enabled" => "is_enabled",
                    "Exponential" => "is_exponential",
                    "FollowCamera" => "follows_camera",
                    "Type" => "kind",
                    var other => Regex.Replace(other, "([a-z0-9])([A-Z])", "$1_$2").ToLowerInvariant(),
                };
                switch (field.GetValue(of))
                {
                    case Vector4 v: found[path + name] = [v.X, v.Y, v.Z, v.W]; break;
                    case Vector3 v: found[path + name] = [v.X, v.Y, v.Z]; break;
                    case Vector2 v: found[path + name] = [v.X, v.Y]; break;
                    case bool b: found[path + name] = [b ? 1 : 0]; break;
                    case int i: found[path + name] = [i]; break;
                    case float f: found[path + name] = [f]; break;
                    case { } deeper when deeper is not IEnumerable: Add(deeper, path + name + "."); break;
                    case var other: throw new InvalidOperationException($"{path}{name}: {other}");
                }
            }
        }
        Add(lighting, "");
        return new(found.ToDictionary(pair => pair.Key, pair => string.Join(" ", pair.Value)), StringComparer.Ordinal);
    }

    private static T Blank<T>() where T : class
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }
}
