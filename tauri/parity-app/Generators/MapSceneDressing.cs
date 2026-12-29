using Havok;
using Havok.Files;
using Havok.Shared;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.Common;
using StudioCore.Renderer;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using Veldrid.Utilities;

namespace Smithbox.Parity.MapSceneDressingFixtures;

/// <summary>
/// Where grass grows, which triangles walls show, how ledges are drawn, and what the fog in a box is like, for made-up files.
/// </summary>
public sealed class MapSceneDressing : IFixtureGenerator
{
    public string Crate => "ed-map";

    private const BindingFlags All = BindingFlags.Static | BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    private readonly Random Random = new(4711);

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        fixtures.Json("dressing/grass.json", Enumerable.Range(0, 24).Select(Grass).ToArray());
        fixtures.Json("dressing/walls.json", Walls());
        fixtures.Json("dressing/edges.json", Edges());
        fixtures.Json("dressing/fog.json", Fog(fixtures));
        TiltedPatch(fixtures);
    }

    private static void TiltedPatch(Fixtures fixtures)
    {
        var patch = new GRASS();
        foreach (var (point, density) in new[]
        {
            (Vector3.Zero, 0.1f), (new Vector3(6, 1, 0), 0.75f),
            (new Vector3(0, 3, 5), 1.5f), (new Vector3(6, 4, 5), 0.8f)
        })
        {
            var vertex = new GRASS.Vertex { Position = point };
            vertex.GrassDensities[2] = density;
            patch.Vertices.Add(vertex);
        }
        foreach (var (a, b, c) in new[] { (0, 1, 2), (2, 3, 1) })
            patch.Faces.Add(new GRASS.Face { VertexIndexA = a, VertexIndexB = b, VertexIndexC = c, Normal = Vector3.UnitY });

        var type = new GrassType("AEG001_001", 1.8f, 80, 18, 6, 76, 112, 81, 119, -1, -1, 0.78f);
        const string name = "庭_花00";
        const int slot = 2;
        var seed = 17;
        foreach (var c in name) seed = unchecked(seed * 31 + c);
        object Sample(GrassType grass, float density) =>
            new { grass, density, transforms = GrassPlacement.Scatter(patch, slot, grass, density, seed + slot) };
        fixtures.Bytes("scene/scatter.grass", patch.Write());
        fixtures.Json("scene/scatter.json", new
        {
            name, slot,
            samples = new[]
            {
                Sample(type, 0.7f),
                Sample(type with { OrientationAngle = 60, OrientationRange = 30, Spacing = 0 }, 0.33f)
            }
        });
    }

    private float Number(float min, float max) => MathF.Round(min + (max - min) * Random.NextSingle(), 3);
    private Vector3 Point(float size) => new(Number(-size, size), Number(-size, size), Number(-size, size));
    private static float[] Of(Vector2 v) => [v.X, v.Y];
    private static float[] Of(Vector3 v) => [v.X, v.Y, v.Z];
    private static float[] Of(Vector4 v) => [v.X, v.Y, v.Z, v.W];
    private static float[] Of(Matrix4x4 m) => Enumerable.Range(0, 16).Select(i => m[i / 4, i % 4]).ToArray();

    private object Grass(int round)
    {
        var grass = new GRASS();
        for (var i = 0; i < 6; i++)
        {
            var vertex = new GRASS.Vertex { Position = Point(9) };
            for (var slot = 0; slot < 6; slot++)
                vertex.GrassDensities[slot] = Random.Next(4) == 0 ? 0 : Number(0, 1.5f);
            grass.Vertices.Add(vertex);
        }
        for (var i = 0; i < 4; i++)
        {
            // Some have no area
            int a = Random.Next(6), b = Random.Next(6), c = Random.Next(6);
            grass.Faces.Add(new GRASS.Face { VertexIndexA = a, VertexIndexB = b, VertexIndexC = c, Normal = Point(1) });
        }
        var isTurned = Random.Next(2) == 0;
        var type = new GrassType("AEG001_001", Number(0.2f, 1.2f), Random.Next(3) == 0 ? 0 : Number(0, 100), Number(5, 90), Number(0, 30), Number(50, 100), Number(100, 150),
            Number(50, 100), Number(100, 150), isTurned ? Number(0, 180) : -1, isTurned ? Number(-1, 90) : -1, round % 3 == 0 ? 0 : Number(0.2f, 1.5f));
        var density = round % 4 == 0 ? 1 : Number(0.2f, 1.5f);
        var seed = round % 5 == 0 ? -Random.Next() : Random.Next();
        var slot0 = Random.Next(6);
        return new
        {
            Points = grass.Vertices.Select(v => Of(v.Position)),
            Densities = grass.Vertices.Select(v => v.GrassDensities),
            Faces = grass.Faces.Select(f => new[] { f.VertexIndexA, f.VertexIndexB, f.VertexIndexC }),
            Normals = grass.Faces.Select(f => Of(f.Normal)),
            Type = new[] { type.BaseDensity, type.NormalInfluence, type.InclinationMax, type.InclinationJitter, type.ScaleBaseMin, type.ScaleBaseMax, type.ScaleHeightMin,
                type.ScaleHeightMax, type.OrientationAngle, type.OrientationRange, type.Spacing },
            Slot = slot0,
            Density = density,
            Seed = seed,
            Places = GrassPlacement.Scatter(grass, slot0, type, density, seed).Select(Of),
        };
    }

    private object Walls()
    {
        var root = typeof(MapSceneDressing).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var file = Path.Join(root, "..", "crates", "sb-collision", "tests", "fixtures", "shapes", "sdt.hkx");
        var document = HavokFile.Read(File.ReadAllBytes(file), HavokProfile.SDT);
        var body = CollisionGeometry.Bodies(document.Objects).First(b => b.Shape is IHavokCompressedMesh);
        var geometry = WallGeometry.Build((IHavokCompressedMesh)body.Shape, body);

        // Every third triangle is marked in some way, and some that aren't there
        var wall = new WALL { ID = 100 };
        for (var i = 0; i < 12; i++)
            wall.Points.Add(new Vector2(Number(0, 1), Number(0, 1)));
        WALL.CellType Kind() => (WALL.CellType)Random.Next(2);
        ushort Index() => (ushort)Random.Next(17);
        void Fill(WALL.Cell cell, int depth)
        {
            (cell.Index1, cell.Index2, cell.Index3) = depth == 0 ? ((ushort)0, (ushort)1, (ushort)2) : (Index(), Index(), Index());
            cell.Type = Kind();
            cell.CollisionID = Random.Next(3) == 0 ? 200 : 100;
            if (depth < 3 && Random.Next(3) == 0)
            {
                for (var i = 0; i < 2; i++)
                {
                    var child = new WALL.Cell();
                    Fill(child, depth + 1);
                    cell.Children.Add(child);
                }
            }
        }
        foreach (var key in geometry.Keys.Where((_, i) => i % 3 == 0).Append(uint.MaxValue).Order())
        {
            var triangle = new WALL.Triangle { ShapeKey = key };
            Fill(triangle, 0);
            wall.Triangles.Add(triangle);
        }
        var noJump = new NOJUMPWALL();
        noJump.ShapeKeys.AddRange(geometry.Keys.Where((_, i) => i % 5 == 0).Append(uint.MaxValue - 1).Order());

        var type = typeof(WallBank).GetNestedType("MapWalls", All);
        var files = RuntimeHelpers.GetUninitializedObject(type);
        type.GetField("Files").SetValue(files, new Dictionary<string, WALL> { ["h000100"] = wall });
        type.GetField("NoJumpFiles").SetValue(files, new Dictionary<string, NOJUMPWALL> { ["h000100"] = noJump });
        var cells = (WallCells)typeof(WallBank).GetMethod("BuildCells", All).Invoke(null, [files, "h000100", geometry]);
        static IEnumerable<float[]> Triangles(IEnumerable<(Vector3 A, Vector3 B, Vector3 C)> all) => all.Select(t => new[] { Of(t.A), Of(t.B), Of(t.C) }.SelectMany(p => p).ToArray());

        var center = (geometry.Bounds.Min + geometry.Bounds.Max) / 2;
        var size = (geometry.Bounds.Max - geometry.Bounds.Min).Length();
        var rays = Enumerable.Range(0, 60).Select(_ =>
        {
            var origin = center + Vector3.Normalize(Point(1) + new Vector3(0.01f)) * size * 1.5f;
            var target = center + Point(1) * size * 0.4f;
            var direction = Vector3.Normalize(target - origin);
            var found = geometry.RayCast(new Ray(origin, direction), out var key, out var distance);
            return new { Origin = Of(origin), Direction = Of(direction), Key = found ? key : (uint?)null, Distance = found ? distance : 0 };
        }).ToArray();
        return new
        {
            Wall = Convert.ToBase64String(wall.Write()),
            NoJump = Convert.ToBase64String(noJump.Write()),
            geometry.Keys,
            Corners = geometry.Corners.Select(Of),
            Cells = new[] { Triangles(cells.Walls), Triangles(cells.OtherCollisionWalls), Triangles(cells.None), Triangles(cells.NoJump) },
            Rays = rays,
        };
    }

    private object Edges()
    {
        var edge = new EDGE { ID = 500 };
        for (var i = 0; i < 40; i++)
        {
            var start = Point(5);
            var end = Random.Next(5) == 0 ? start : Random.Next(5) == 0 ? start with { Y = start.Y + 1 } : Random.Next(5) == 0 ? start with { Y = start.Y - 1 } : Point(5);
            var pull = Random.Next(3) == 0 ? Vector3.Zero : Random.Next(4) == 0 ? start : Point(5);
            edge.Edges.Add(new EDGE.Edge { V1 = start, V2 = end, V3 = pull, Type = (EDGE.EdgeType)(1 + Random.Next(3)) });
        }
        var viewport = CFG.Current.Viewport;
        var pointSize = Math.Max(viewport.Viewport_Edge_Point_Size, 0.01f);
        var radius = Math.Max(viewport.Viewport_Edge_Segment_Radius, 0.005f);
        return new
        {
            File = Convert.ToBase64String(edge.Write()),
            Selected = 7,
            Markers = EdgeBank.GetMarkers(edge, 7).Markers.Select(marker =>
            {
                // As in MsbEntity.ApplyEdgePoints, which needs a scene
                var grow = marker.Selected ? 1.4f : 1.0f;
                var color = marker.Selected ? viewport.Viewport_Edge_Selected_Color : MsbEntity.GetEdgeColor(marker);
                var local = marker.Kind switch
                {
                    EdgeMarkerKind.Point => Matrix4x4.CreateScale(pointSize * grow) * Matrix4x4.CreateTranslation(marker.A),
                    EdgeMarkerKind.Pull => Matrix4x4.CreateScale(pointSize * 0.6f * grow) * Matrix4x4.CreateTranslation(marker.A),
                    EdgeMarkerKind.Segment => MsbEntity.GetEdgeSegmentTransform(marker.A, marker.B, radius * grow),
                    _ => MsbEntity.GetEdgeSegmentTransform(marker.A, marker.B, radius * 0.4f * grow),
                };
                return new { Kind = marker.Kind.ToString(), marker.Entry, marker.Selected, Color = Of(color), Place = Of(local) };
            }),
        };
    }

    private static readonly string[] Numbers =
    [
        "DrawArea NearFadeMinDistance", "DrawArea NearFadeMaxDistance", "DrawArea FarFadeMinDistance", "DrawArea FarFadeMaxDistance", "DrawArea EdgeFadeDistance",
        "DrawArea EdgeFadeExponent", "DrawArea HeightFallOff", "DrawArea FadeDistanceForHeightMap", "DrawArea MaxInjectingDepth", "RayMarching MaxSampleCount",
        "RayMarching SteppingDistance", "RayMarching SuspendedTransmittance", "Light Overwrite", "Light OctaveNumPerlinNoise", "Light ColorMapTextureIntensity",
        "Light ColorMapTextureUVTiling-x", "Light ColorMapTextureUVTiling-y", "Density Intensity", "PerlinNoise Frequency", "PerlinNoise Lacunarity", "PerlinNoise Gain",
        "PerlinNoise Offset", "Scroll Speed-x", "Scroll Speed-y", "Scroll Speed-z", "Scroll DetailScale",
    ];

    private GPARAM.IField Field<TField, T>(string key, int[] ids, Func<T> value) where TField : GPARAM.Field<T>, new()
    {
        var field = new TField { Key = $"FogVolume {key}", Name = "" };
        foreach (var id in ids.Where(_ => Random.Next(4) != 0))
        {
            // Not in their order
            foreach (var time in new float[] { 18, 0, 6.5f, 12 }.Take(1 + Random.Next(4)))
                field.Values.Add(new GPARAM.FieldValue<T> { ID = id, TimeOfDay = time, Value = value() });
        }
        field.Capacity = (short)field.Values.Count;
        return field;
    }

    private GPARAM.Param FogGroup()
    {
        var group = new GPARAM.Param { Key = "FogVolume ParamEditor", Name = "FogVolume" };
        int[] ids = [0, 1, 2, 1101];
        foreach (var name in Numbers.Where(_ => Random.Next(3) != 0))
        {
            group.Fields.Add(Random.Next(5) switch
            {
                0 => Field<GPARAM.IntField, int>(name, ids, () => Random.Next(-2, 40)),
                1 => Field<GPARAM.UintField, uint>(name, ids, () => (uint)Random.Next(40)),
                2 => Field<GPARAM.BoolField, bool>(name, ids, () => Random.Next(2) == 0),
                _ => Field<GPARAM.FloatField, float>(name, ids, () => Number(-1, 40)),
            });
        }
        group.Fields.Add(Field<GPARAM.Vector2Field, Vector2>("Light DirectionalLightAngle", ids, () => new Vector2(Number(-1, 1), Number(-3, 3))));
        foreach (var name in new[] { "DirectionalLightColor", "DirectionalLightOppositeColor", "AmbientColor" })
        {
            group.Fields.Add(Random.Next(2) == 0
                ? Field<GPARAM.Vector4Field, Vector4>($"Light {name}", ids, () => new Vector4(Point(1), Number(0, 3)))
                : Field<GPARAM.ColorField, System.Drawing.Color>($"Light {name}", ids, () => System.Drawing.Color.FromArgb(Random.Next(256), Random.Next(256), Random.Next(256), Random.Next(256))));
        }
        return group;
    }

    private object Fog(Fixtures fixtures)
    {
        string[] names =
        [
            "m10_00_0000", "m10_00_0001", "m10_00_0002", "M10_00_0100", "m10_00_0000_event", "m10_01_0000", "m60_00_0000", "m60_00_0003", "mapbase", "default",
            "m00_00_0002_weatheroutdoor", "m00_00_0000_weatherbase", "m00_00_0003_weatherbase", "other",
        ];
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = ProjectType.ER } };
        project.Locator = Blank<ProjectFileLocator>();
        project.Locator.GparamFiles = new FileDictionary { Entries = names.Select(name => new FileDictionaryEntry { Filename = name, Path = $"/param/drawparam/{name}.gparam.dcx" }).ToHashSet() };
        project.Handler = Blank<ProjectEditorHandler>();
        project.Handler.MapData = Blank<MapData>();
        project.Handler.MapData.GparamLightingBank = new GparamLightingBank(project);
        var bank = new FogVolumeBank(project);
        var groups = (Dictionary<string, GPARAM.Param>)typeof(FogVolumeBank).GetField("FogGroups", All).GetValue(bank);
        foreach (var name in names)
        {
            var gparam = new GPARAM { Version = GPARAM.GparamVersion.V5, WideStrings = true, Data30 = [], UnkParamExtras = [] };
            // One has none
            if (name != "m10_00_0001")
                gparam.Params.Add(FogGroup());
            var bytes = gparam.Write();
            fixtures.Bytes($"dressing/gparams/{name}.gparam", bytes);
            groups[name] = GPARAM.Read(bytes).Params.FirstOrDefault(p => p.Key == "FogVolume ParamEditor");
        }

        var viewport = CFG.Current.Viewport;
        var cases = new List<object>();
        string[] maps = ["m10_00_00_00", "m10_01_00_00", "m60_42_36_00", "m99_00_00_00", "m10_00"];
        for (var round = 0; round < 60; round++)
        {
            viewport.Viewport_Map_Lighting = Random.Next(4) != 0;
            viewport.Viewport_Map_Lighting_File = new[] { "", "other", "nothing", "m10_01_0000" }[Random.Next(4)];
            viewport.Viewport_Map_Lighting_Weather = new[] { 0, 1, 2, 3, 150 }[Random.Next(5)];
            viewport.Viewport_Map_Lighting_Weather_Outdoor = Random.Next(3) != 0;
            viewport.Viewport_Map_Lighting_Hours = round % 6 == 0 ? new[] { 0, 6.5f, 12, 18, 24, -3 }[Random.Next(6)] : Number(0, 24);
            var map = maps[Random.Next(maps.Length)];
            var id = new[] { 0, 1, 2, 1101, 5 }[Random.Next(5)];
            var s = bank.GetSettings(map, id);
            cases.Add(new
            {
                Lighting = viewport.Viewport_Map_Lighting,
                File = viewport.Viewport_Map_Lighting_File,
                Weather = viewport.Viewport_Map_Lighting_Weather,
                Outdoor = viewport.Viewport_Map_Lighting_Weather_Outdoor,
                Hours = viewport.Viewport_Map_Lighting_Hours,
                Map = map,
                Id = id,
                Found = new object[]
                {
                    s.NearFadeMinDistance, s.NearFadeMaxDistance, s.FarFadeMinDistance, s.FarFadeMaxDistance, s.EdgeFadeDistance, s.EdgeFadeExponent, s.HeightFallOff,
                    s.FadeDistanceForHeightMap, s.MaxInjectingDepth, s.MaxSampleCount, s.SteppingDistance, s.SuspendedTransmittance, s.LightOverwrite ? 1 : 0,
                    s.OctaveNumPerlinNoise, s.ColorMapTextureIntensity, s.ColorMapTextureUVTiling.X, s.ColorMapTextureUVTiling.Y, s.DensityIntensity, s.PerlinNoiseFrequency,
                    s.PerlinNoiseLacunarity, s.PerlinNoiseGain, s.PerlinNoiseOffset, s.ScrollSpeed.X, s.ScrollSpeed.Y, s.ScrollSpeed.Z, s.ScrollDetailScale,
                },
                Angle = Of(s.DirectionalLightAngle),
                Colors = new[] { Of(s.DirectionalLightColor), Of(s.DirectionalLightOppositeColor), Of(s.AmbientColor) },
            });
        }
        CFG.Current = new CFG();
        return cases;
    }

    private static T Blank<T>() where T : class
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }
}
