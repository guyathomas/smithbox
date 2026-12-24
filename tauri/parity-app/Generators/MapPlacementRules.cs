using Andre.Formats;
using Andre.IO.VFS;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using Veldrid.Utilities;

namespace Smithbox.Parity.MapPlacementRulesFixtures;

/// <summary>
/// Where C# puts the maps of Elden Ring and Nightreign, what it says of connect collisions, and which parts of a map a
/// session of Nightreign has. The maps and params are made up; the params have the fields of the real ones.
/// </summary>
public sealed class MapPlacementRules : IFixtureGenerator
{
    private const BindingFlags All =
        BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    public string Crate => "ed-map";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapPlacementRules).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();
        // Without a renderer the objects make no meshes
        var app = Blank<StudioCore.Smithbox>();
        app.CurrentBackend = RenderingBackend.OpenGL;
        StudioCore.Smithbox.Instance = app;

        fixtures.Json("placement_rules/world.json", new[] { World(ProjectType.ER, 5), World(ProjectType.NR, 6) });
        fixtures.Json("placement_rules/related.json", Related());
        fixtures.Json("placement_rules/connects.json", Connects(fixtures));
        fixtures.Json("placement_rules/sessions.json", Sessions(fixtures));
        fixtures.Json("placement_rules/small_bases.json", SmallBases(fixtures));
    }

    private static T Blank<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));

    private static float[] Values(Vector3 v) => [v.X, v.Y, v.Z];

    ///------------------------------------------------------------
    /// A project
    ///------------------------------------------------------------
    /// <summary>A row with the values that aren't 0.</summary>
    private sealed record Row(int Id, string Name, Dictionary<string, double> Values);

    private static MapEditorView NewView(ProjectType game, IEnumerable<string> maps, Dictionary<string, Row[]> tables = null)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        var entries = maps.Select(name => new FileDictionaryEntry { Filename = name, Path = $"/map/mapstudio/{name}.msb.dcx", Extension = "msb", Folder = "/map/mapstudio" }).ToList();
        project.Locator = new ProjectFileLocator(project);
        project.Locator.MapFiles.Entries = [.. entries];
        project.Handler = Blank<ProjectEditorHandler>();
        project.Handler.ParamEditor = Blank<ParamEditorScreen>();
        project.Handler.MapData = Blank<MapData>();
        var bank = project.Handler.MapData.PrimaryBank = new MapBank("Primary", project, null);
        foreach (var entry in entries)
            bank.Maps.Add(entry, new MapWrapper(project, entry, null));
        project.Handler.ParamData = Blank<ParamData>();
        var made = (tables ?? []).ToDictionary(t => t.Key, t => NewParam(game, t.Key, t.Value));
        var paramBank = project.Handler.ParamData.PrimaryBank = Blank<ParamBank>();
        typeof(ParamBank).GetField("_params", All).SetValue(paramBank, made);

        var view = Blank<MapEditorView>();
        typeof(MapEditorView).GetField("<Project>k__BackingField", All)?.SetValue(view, project);
        typeof(MapEditorView).GetField("Project", All)?.SetValue(view, project);
        view.Selection = new MapSelection(view, project);
        view.ViewportHandler = Blank<MapViewportHandler>();
        view.ViewportHandler.ActiveViewport = Blank<ViewportWrapper>();
        return view;
    }

    private static Param NewParam(ProjectType game, string name, Row[] rows)
    {
        var param = new Param(PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", game.ToString(), "Defs", name + ".xml"), true), false, ulong.MaxValue);
        foreach (var (id, label, values) in rows)
        {
            var row = new Param.Row(id, label, param);
            row.SetRawData(new byte[param.RowSize]);
            foreach (var (field, value) in values)
            {
                var cell = row.Cells.First(c => c.Def.InternalName == field);
                cell.Value = Convert.ChangeType(value, cell.Value.GetType());
            }
            param.AddRow(row);
        }
        return param;
    }

    private static MapContainer Open(MapEditorView view, string name)
    {
        var map = new MapContainer(view, name) { LoadState = MapListType.Loaded };
        view.Project.Handler.MapData.PrimaryBank.Maps.First(e => e.Key.Filename == name).Value.MapContainer = map;
        return map;
    }

    private static object Node(MapContainer map)
    {
        var node = (MapTransformNode)map.RootObject.WrappedObject;
        return new { Position = Values(node.Position), Rotation = Values(node.Rotation), Scale = Values(node.Scale) };
    }

    private static Vector3 Somewhere(Random dice, int range = 2000) =>
        new(dice.Next(-range * 100, range * 100) / 100f, dice.Next(-20000, 20000) / 100f, dice.Next(-range * 100, range * 100) / 100f);

    private static Vector3 Angles(Random dice) => dice.Next(3) == 0
        ? Vector3.Zero
        : new(dice.Next(-8000, 8000) / 100f, dice.Next(-18000, 18000) / 100f, dice.Next(-8000, 8000) / 100f);

    ///------------------------------------------------------------
    /// The world
    ///------------------------------------------------------------
    private static object World(ProjectType game, int seed)
    {
        var dice = new Random(seed);
        int[][] dungeons = [[10, 0], [11, 0], [11, 5], [11, 10], [12, 1], [12, 2], [13, 0], [15, 0], [18, 0], [19, 0], [30, 2], [31, 17], [32, 7], [35, 0]];
        var rows = new List<Row>();
        void Link(int[] from, int[] to, bool isBase)
        {
            var (a, b) = (Somewhere(dice, 200), Somewhere(dice, 200));
            rows.Add(new Row(rows.Count, null, new()
            {
                ["srcAreaNo"] = from[0], ["srcGridXNo"] = from[1], ["srcGridZNo"] = from.ElementAtOrDefault(2),
                ["dstAreaNo"] = to[0], ["dstGridXNo"] = to[1], ["dstGridZNo"] = to.ElementAtOrDefault(2),
                ["srcPosX"] = a.X, ["srcPosY"] = a.Y, ["srcPosZ"] = a.Z, ["dstPosX"] = b.X, ["dstPosY"] = b.Y, ["dstPosZ"] = b.Z,
                ["isBasePoint"] = isBase ? 1 : 0,
            }));
        }
        int[] Tile() => [dice.Next(4) == 0 ? 61 : 60, dice.Next(33, 60), dice.Next(30, 60)];
        // The wrong places come first
        Link([13, 0], [60, 54, 53], true);
        Link([13, 0], [60, 51, 43], true);
        Link([15, 0], [60, 47, 57], true);
        Link([15, 0], [60, 48, 57], true);
        for (var i = 0; i < 40; i++)
        {
            var from = dungeons[dice.Next(dungeons.Length)];
            if (dice.Next(3) == 0)
                Link(from, dungeons[dice.Next(dungeons.Length)], dice.Next(2) == 0);
            else
                Link(from, Tile(), dice.Next(5) > 0);
        }
        string[] maps =
        [
            .. dungeons.Select(d => $"m{d[0]:d2}_{d[1]:d2}_00_00"), "m11_71_00_00", "m45_00_00_00", "m45_01_00_00", "m45_02_00_00", "m60_00_00_00", "m60_00_00_99",
            "m13_00_00_99", "m99_00_00_00", "m60_42_36_00", "m60_42_36_10", "m60_42_37_00", "m60_21_18_01", "m60_10_09_02", "m60_10_08_02", "m61_47_44_00", "m61_11_11_12",
            "m60_54_53_00", "m60_51_43_00", "m60_48_57_00", "m60_42_36_99",
        ];
        typeof(MapConnections_ER).GetField("eldenRingOffsets", All).SetValue(null, null);
        typeof(MapConnections_NR).GetField("NightreignOffsets", All).SetValue(null, null);
        var cases = Enumerable.Range(0, 150).Select(_ =>
        {
            var view = NewView(game, maps, new() { ["WorldMapLegacyConvParam"] = [.. rows] });
            var names = maps.OrderBy(_ => dice.Next()).Take(dice.Next(1, 6)).ToArray();
            var others = names.Skip(1).Select(name =>
            {
                var map = Open(view, name);
                var node = (MapTransformNode)map.RootObject.WrappedObject;
                if (dice.Next(2) == 0)
                    (node.Position, node.Rotation) = (Somewhere(dice), Angles(dice));
                return new { Map = name, Root = Node(map) };
            }).ToArray();
            var place = game == ProjectType.ER ? MapConnections_ER.GetMapTransform(view, names[0]) : MapConnections_NR.GetMapTransform(view, names[0]);
            var opened = Open(view, names[0]);
            if (place is { } transform)
                opened.RootObject.GetUpdateTransformAction(transform).Execute();
            return new { Map = names[0], Others = others, Place = place == null ? null : Node(opened) };
        }).ToArray();
        return new { Game = game.ToString(), Maps = maps, Rows = rows, Cases = cases };
    }

    private static object Related()
    {
        var dice = new Random(8);
        var maps = new SortedSet<string>(StringComparer.Ordinal) { "m10_00_00_00", "m60_00_00_00" };
        for (var i = 0; i < 400; i++)
        {
            var (size, variant) = (dice.Next(3), dice.Next(2));
            maps.Add($"m{60 + dice.Next(2)}_{dice.Next(8 >> size, 16 >> size):d2}_{dice.Next(8 >> size, 16 >> size):d2}_{variant}{size}");
        }
        var view = NewView(ProjectType.ER, maps);
        string[] asked = [.. maps, "m60_08_08_03", "m60_08_08", "x", "m60_255_255_02", "m60_09_09_99"];
        return new
        {
            Maps = maps,
            Related = asked.ToDictionary(map => map, map => string.Join(' ', MapConnections_ER.GetRelatedMaps(view, map).Select(r => $"{r.Key}:{r.Value}"))),
        };
    }

    ///------------------------------------------------------------
    /// Connect collisions
    ///------------------------------------------------------------
    private static byte[] Written(ProjectType game, MapContainer map)
    {
        var adapter = MsbGameAdapter.For(game);
        var msb = game == ProjectType.ER ? (IMsb)new MSBE() : new MSB_NR();
        var original = msb.Write(DCX.Type.None);
        var written = adapter.CreateForWrite(original);
        map.SerializeToMSB(written, game);
        return DCX.Compress(written.Write(DCX.Type.None), DCX.Type.DCX_DFLT_10000_44_9);
    }

    private static MsbEntity Add(MapContainer map, IMsbEntry entry, MsbEntityType type)
    {
        var entity = new MsbEntity(null, map, entry, type);
        map.Objects.Add(entity);
        map.RootObject.AddChild(entity);
        return entity;
    }

    private static MsbEntity AddConnect(Random dice, MapContainer map, string name, string collision, byte[] target)
    {
        var connect = new MSBE.Part.ConnectCollision
        {
            Name = name, ModelName = name[..7], CollisionName = collision, MapID = target, InstanceID = int.Parse(name[^4..]),
            UnkT08 = (byte)dice.Next(0, 31), UnkT0A = ConnectCollisions.WorldStates[dice.Next(6)], UnkT0B = dice.Next(2) == 0
        };
        connect.DisplayGroupStruct.Condition = dice.Next(-1, 260);
        for (var i = 0; i < 8; i++)
            connect.DisplayGroupStruct.DispGroups[i] = dice.Next(2) == 0 ? 0 : (uint)dice.Next();
        return Add(map, connect, MsbEntityType.Part);
    }

    private static object Connects(Fixtures fixtures)
    {
        var dice = new Random(11);
        byte[][] targets = [[60, 41, 38, 255], [60, 41, 38, 0], [10, 255, 0, 0], [255, 255, 255, 255], [128, 0, 0, 0], [12, 0, 255, 255], [12, 0, 0, 1], [61, 127, 128, 2], [0, 0, 0, 0]];
        string[] names = ["m60_41_38_00", "M60_41_38_00", "m10_00_00_00", "m12_00_00_00", "m12_00_00_01", "m61_127_00_02", "m12_00_00", "m60_40_40_00", " m60_40_41_02 ", "x", "", "m60_41_38_300", "m17_00_00_00", "m18_00_00_00"];

        const string name = "m60_40_40_00";
        var view = NewView(ProjectType.ER, [name, "m60_41_38_00"]);
        var map = Open(view, name);
        for (var i = 0; i < 4; i++)
        {
            var collision = new MSBE.Part.Collision { Name = $"h00{i}000_0000", ModelName = $"h00{i}000", Position = Somewhere(dice), Rotation = Angles(dice), EntityID = (uint)(700 + i) };
            for (var g = 0; g < 8; g++)
                (collision.DisplayDataStruct.DisplayGroups[g], collision.DisplayDataStruct.DrawGroups[g]) = ((uint)dice.Next(), (uint)dice.Next());
            Add(map, collision, MsbEntityType.Part);
        }
        for (var i = 0; i < 12; i++)
        {
            // To 14 maps, of 4 other areas
            var target = i < 9 ? new byte[] { 60, (byte)(30 + i), 38, 255 } : [(byte)(10 + i / 2 * 2 - 8), (byte)i, 0, 255];
            var connect = AddConnect(dice, map, $"h00{i % 3}000_{i + 1:d4}", $"h00{i % 3}000_0000", target);
            var part = (MSBE.Part.ConnectCollision)connect.WrappedObject;
            var of = (MSBE.Part.Collision)map.Objects[i % 3].WrappedObject;
            (part.Position, part.Rotation) = (of.Position, of.Rotation);
            if (i % 4 == 0)
                part.Position += new Vector3(dice.Next(3) * 0.0006f, 0, 0);
            if (i % 4 == 1)
                part.Rotation += new Vector3(0, 5, 0);
            if (i == 7)
                part.ModelName = "H001000";
        }
        AddConnect(dice, map, "h003000_0001", "h003000_0000", [60, 40, 40, 255]);
        AddConnect(dice, map, "h003000_0002", "h003000_0000", [255, 255, 255, 255]);
        fixtures.Bytes("placement_rules/connects.msb.dcx", Written(ProjectType.ER, map));

        var connects = ConnectCollisions.ConnectsIn(map).Select(entity =>
        {
            var connect = (MSBE.Part.ConnectCollision)entity.WrappedObject;
            var collision = (MSBE.Part.Collision)map.Objects.First(o => o.Name == connect.CollisionName).WrappedObject;
            return new
            {
                connect.Name, Target = ConnectCollisions.TargetName(connect.MapID), Active = ConnectCollisions.CanBeActive(connect), Groups = ConnectCollisions.GroupCount(connect),
                Level = ConnectCollisions.EffectiveLoadLevel(connect.UnkT08), Fits = ConnectCollisions.MatchesCollision(connect, collision),
                Changes = ConnectCollisions.MatchCollision(entity, collision).Count,
            };
        }).ToArray();
        object Limits()
        {
            var (maps, areas) = ConnectCollisions.Usage(map);
            return new { Maps = maps.Order(StringComparer.Ordinal).ToArray(), Areas = areas.ToArray(), Problems = names.Select(n => ConnectCollisions.CannotConnect(map, n)).ToArray() };
        }
        var few = Limits();
        // New ones up to the limit
        string[] wanted = ["m60_41_38_00", "m60_42_38_00", "m60_42_38_02", "m16_00_00_00", "m60_43_38_00", "m60_43_39_00", "m60_44_39_00"];
        var created = wanted.Select((target, i) =>
        {
            var problem = ConnectCollisions.CannotConnect(map, target);
            var of = (MsbEntity)map.Objects[i % 2];
            if (problem == null)
            {
                var connect = ConnectCollisions.Prepare(view, map, of, target);
                map.Objects.Add(connect);
                map.RootObject.AddChild(connect);
            }
            return new { Target = target, Collision = of.Name, Problem = problem };
        }).ToArray();
        fixtures.Bytes("placement_rules/connected.msb.dcx", Written(ProjectType.ER, map));

        var overlap = typeof(ConnectCollisions).GetMethod("OverlapRatio", All);
        BoundingBox Box()
        {
            var min = Somewhere(dice, 1) / 10;
            min.Y = dice.Next(-30, 30) / 10f;
            return new(min, min + new Vector3(dice.Next(0, 60), dice.Next(0, 20), dice.Next(0, 60)) / 10f);
        }
        // Every second box is further away
        var boxes = Enumerable.Range(0, 80).Select(i =>
        {
            var (a, b) = (Box(), Box());
            var away = new Vector3(i % 2 * dice.Next(3, 12), 0, 0);
            b = new(b.Min + away, b.Max + away);
            return new { A = Values(a.Min).Concat(Values(a.Max)), B = Values(b.Min).Concat(Values(b.Max)), Gap = DisplayGroupNeighbours.BoxDistance(a, b), Overlap = overlap.Invoke(null, [a, b]) };
        }).ToArray();
        return new
        {
            Targets = targets.Select(t => new
            {
                Map = t.Select(b => (int)b), Name = ConnectCollisions.TargetName(t),
                Exact = names.Select(n => ConnectCollisions.Matches(t, n, false)), Wild = names.Select(n => ConnectCollisions.Matches(t, n, true))
            }),
            Names = names, Numbers = names.Select(n => ConnectCollisions.MapIdFor(n)?.Select(b => (int)b)), Connects = connects, Few = few, Created = created, Many = Limits(), Boxes = boxes,
        };
    }

    ///------------------------------------------------------------
    /// Sessions of Nightreign
    ///------------------------------------------------------------
    private static object Sessions(Fixtures fixtures)
    {
        var dice = new Random(13);
        string[] maps = ["m16_00_00_00", "m16_10_00_00", "m18_00_00_00", "m19_00_00_00", "m32_10_00_00", "m49_01_00_00", "m50_01_00_00", "m30_00_01_00", "m60_40_40_00", "x"];
        var slots = Enumerable.Range(0, 8).Select(_ => Enumerable.Range(0, 100).Where(_ => dice.Next(2) == 0).ToArray()).ToArray();
        slots[4] = [.. Enumerable.Range(0, 100).Except(slots[1])];
        slots[6] = [.. Enumerable.Range(0, 100)];
        slots[7] = [];
        var rows = slots.Select((s, i) => new Row(100 + i, null, s.ToDictionary(n => $"slot{n}", _ => 1.0))).ToList();
        // The first of two with the same id counts
        rows.Add(new Row(101, null, new() { ["slot5"] = 1 }));
        var lots = Enumerable.Range(0, 60).Select(i => new Row(i, null, new() { ["smallBaseMapId"] = 3000 + dice.Next(5), ["variationId"] = dice.Next(3) })).ToArray();
        var view = NewView(ProjectType.NR, maps, new() { ["RandomAppearParam"] = [.. rows], ["LotResultSmallBaseAndSpot"] = lots });
        var table = RandomAppearTable.Build(view.Project);

        var map = Open(view, maps[0]);
        for (var i = 0; i < 60; i++)
        {
            MSB_NR.Part part = (i % 5) switch
            {
                0 or 1 => new MSB_NR.Part.Asset(), 2 or 3 => new MSB_NR.Part.Enemy(), _ => i % 2 == 0 ? new MSB_NR.Part.MapPiece() : new MSB_NR.Part.DummyEnemy()
            };
            part.Name = $"part {i}";
            part.ModelName = "model";
            var entityData = (MSB_NR.Part.EntityStruct)part.GetType().GetProperty("EntityData").GetValue(part);
            entityData.EntityID = (uint)(dice.Next(2) * (5000 + i));
            entityData.Variation = dice.Next(-1, 13);
            if (dice.Next(3) == 0)
                entityData.Variation = -1;
            entityData.VariationAlsoPlus10 = (byte)dice.Next(2);
            entityData.RandomAppearParamID = dice.Next(3) == 0 ? 0 : 98 + dice.Next(11);
            var data = part.GetType().GetProperty("UnkA8Data")?.GetValue(part) as MSB_NR.Part.UnkA8Struct;
            if (data != null && dice.Next(2) == 0)
                (data.ScenarioPlacementKey0, data.ScenarioPlacementKey1, data.ScenarioPlacementStep) = ((short)dice.Next(4, 7), (short)dice.Next(-1, 2), (short)dice.Next(1, 3));
            Add(map, part, MsbEntityType.Part);
        }
        fixtures.Bytes("placement_rules/session.msb.dcx", Written(ProjectType.NR, map));

        var add = typeof(NrPlacementIndex).GetMethod("AddRecord", All);
        var records = new List<PlacementRecord>();
        foreach (var part in map.Objects)
            add.Invoke(null, [records, map.Name, part.WrappedObject]);
        int?[] variations = [null, 0, 1, 2, 11, 12];
        int?[] drawn = [null, 0, 5, 50, 99];
        var parts = map.Objects.Select(entity =>
        {
            var known = NrPlacementFilter.TryGetFields(entity, out var fields);
            return new
            {
                entity.Name, Known = known,
                // For each map, variation and number
                There = !known ? null : string.Join(' ', new[] { maps[0], maps[4] }.SelectMany(m => variations.Select(v => string.Concat(drawn.Select(s => NrPlacementFilter.IsPlaced(fields, m, v, s, table) ? '1' : '0'))))),
                Variations = !known ? null : string.Join(' ', NrPlacementFilter.MatchingVariations(fields, maps[3])),
            };
        }).ToArray();
        return new
        {
            Rows = rows, Lots = lots,
            LotCounts = NrPlacementFilter.BuildLotCounts(view.Project).Select(c => new[] { c.Key.Map, c.Key.Variation, c.Value }),
            Maps = maps.Select(m => new { Map = m, Varies = NrPlacementFilter.HasSessionVariation(m), Plus10 = NrPlacementFilter.AllowsAlsoPlus10(m), Base = NrPlacementFilter.TryGetSmallBaseId(m, out var id) ? id : (int?)null }),
            Table = Enumerable.Range(99, 10).Select(id => new { Row = id, Count = table.SlotCountOf(id), Complement = table.FindComplement(id), Has = string.Concat(Enumerable.Range(0, 101).Select(s => table.IsSet(id, s) ? '1' : '0')) }),
            Parts = parts,
            Records = records.Select(r => new { r.Name, r.PartType, r.EntityID, r.Fields.Variation, r.Fields.AlsoPlus10, r.Fields.RandomAppearParamID, Scenario = r.HasScenario ? new[] { r.ScenarioKey0, r.ScenarioKey1, r.ScenarioStep } : null }),
        };
    }

    ///------------------------------------------------------------
    /// Small bases of Nightreign
    ///------------------------------------------------------------
    private static object SmallBases(Fixtures fixtures)
    {
        var dice = new Random(17);
        const string small = "m32_10_00_00", tile = "m60_11_09_02";
        var bases = new[] { 3210, 3000, 4401, 0, 3999 };
        var sites = Enumerable.Range(0, 80).Select(i => new Row(1000 + i / 2, null, new()
        {
            ["patternId"] = dice.Next(6), ["attachId"] = 500 + dice.Next(9), ["smallBaseMapId"] = bases[dice.Next(5)], ["variationId"] = dice.Next(4)
        })).ToArray();
        var points = Enumerable.Range(0, 9).Select(i => new Row(500 + i % 8, null, new()
        {
            ["areaNo"] = 60, ["gridXNo"] = 40 + i, ["gridZNo"] = 37 + i, ["mapVariantNo"] = i % 3, ["attachPointEntityId"] = i == 3 ? 0 : 7000 + i / 2
        })).ToArray();
        Row[] names = [new(3210, "Fort", []), new(3000, null, []), new(4401, "Camp", []), new(3210, "Second", [])];
        Row[] infos = [new(32100000, null, new() { ["mapPosOffsetY"] = -1.25 }), new(30000000, null, new() { ["mapPosOffsetY"] = 3 })];
        var view = NewView(ProjectType.NR, [small, tile, "m30_00_00_00"], new()
        {
            ["LotResultSmallBaseAndSpot"] = sites, ["SmallBaseAndSpotAttachPoint"] = points, ["SmallBaseMapVariationParam"] = names, ["MapDefaultInfoParam"] = infos
        });
        static object Text(IEnumerable<NrPatternSites.Site> found) =>
            found.Select(s => $"{s.PatternId}|{s.SiteRowId}|{s.AttachRowId}|{s.AttachEntityId}|{s.BaseMap}|{s.BaseName}|{s.Variation}");

        var map = Open(view, tile);
        var regions = Enumerable.Range(0, 12).Select(i =>
        {
            var region = new MSB_NR.Region.Other { Name = $"attach/{i}", Position = Somewhere(dice), Rotation = Angles(dice) };
            region.Common_EntityID = (uint)(7000 + i / 2);
            Add(map, region, MsbEntityType.Region);
            return region.Name;
        }).ToArray();
        fixtures.Bytes("placement_rules/attach.msb.dcx", Written(ProjectType.NR, map));
        var baseMap = Open(view, small);
        var placement = new NrSmallBasePlacement(view);
        var tileRoot = (MapTransformNode)map.RootObject.WrappedObject;
        var placed = regions.Append("none").Select((region, i) =>
        {
            if (i % 3 == 0)
                (tileRoot.Position, tileRoot.Rotation) = (Somewhere(dice), Angles(dice));
            var error = placement.Place(small, tile, region);
            return new { Region = region, Error = error, Tile = Node(map), Base = Node(baseMap), Offset = placement.Placements[small].OffsetY };
        }).ToArray();
        return new
        {
            Sites = sites, Points = points, Names = names, Infos = infos,
            ByRegion = Enumerable.Range(6999, 8).Append(0).ToDictionary(id => id.ToString(), id => Text(NrPatternSites.AtRegion(view.Project, (uint)id))),
            ByBase = new[] { small, "M32_10_00_00", "m30_00_00_00", "m44_01_00_00", "m39_99_00_00", "x" }.ToDictionary(m => m, m => Text(NrPatternSites.OfBase(view.Project, m))),
            ByPattern = Enumerable.Range(0, 7).ToDictionary(p => p.ToString(), p => Text(NrPatternSites.InPattern(view.Project, p))),
            Tiles = points.Select((_, i) =>
            {
                var row = MapPatternLinks.GetParam(view.Project, "SmallBaseAndSpotAttachPoint").Rows.ElementAt(i);
                MapPatternLinks.TryGetAttachGrid(row, out var area, out var x, out var z, out var variant);
                return NrAttachPointLocator.Candidates(area, x, z, variant);
            }),
            Regions = Enumerable.Range(6999, 8).ToDictionary(id => id.ToString(), id => NrAttachPointLocator.Locate(view.Project, 60, 44, 36, 0, (uint)id)?.RegionName),
            Placed = placed, NotLoaded = placement.Place("m30_00_00_00", tile, regions[0]),
        };
    }
}
