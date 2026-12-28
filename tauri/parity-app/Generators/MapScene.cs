using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;

namespace Smithbox.Parity.MapSceneFixtures;

/// <summary>
/// Which draw groups the objects of maps have, and which shadows they have. The maps are those of MsbFixtures, with random groups, flags
/// and collisions. The random values come from a generator that the test has too, so only results are written.
/// </summary>
public sealed class MapScene : IFixtureGenerator
{
    public string Crate => "ed-map";

    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    private const int Rounds = 4;

    private static readonly (ProjectType Type, string Map, string Name)[] Games =
    [
        (ProjectType.DES, "des/full", "des"), (ProjectType.DS1R, "ds1/full-be", "ds1r"), (ProjectType.DS2S, "ds2/scholar/full", "ds2s"), (ProjectType.BB, "bb/full", "bb"),
        (ProjectType.DS3, "ds3/full", "ds3"), (ProjectType.SDT, "sdt/full", "sdt"), (ProjectType.ER, "er/full", "er"), (ProjectType.NR, "nr/full", "nr"),
        (ProjectType.AC6, "ac6/full", "ac6"), (ProjectType.DB_NT, "db_nt/full", "db_nt"),
    ];

    private static readonly string[] Fields =
    [
        "DrawGroups", "DispGroups", "DisplayGroups", "Condition", "HitFilterID", "CollisionName", "CollisionPartName", "OverrideDirLightShadowSrc", "IsDirLightShadowSrc",
        "IsShadowSrc", "ShadowSource", "OverrideShadowOnly", "IsShadowOnly", "OverrideShadowDest", "IsShadowDest", "ShadowDest",
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapScene).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();
        var before = StudioCore.Smithbox.Instance;
        StudioCore.Smithbox.Instance = Blank<StudioCore.Smithbox>();
        StudioCore.Smithbox.Instance.CurrentBackend = RenderingBackend.OpenGL;
        try
        {
            var maps = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-msb", "tests", "fixtures"));
            var results = new Dictionary<string, object>();
            foreach (var (type, map, name) in Games)
            {
                var rounds = Enumerable.Range(0, Rounds).Select(round => Round(Load(type, MsbGameAdapter.For(type).Read(File.ReadAllBytes(Path.Join(maps, map + ".msb")))), round));
                results[name] = new { Game = type.ToString(), Map = map, Rounds = rounds.ToArray() };
            }
            fixtures.Json("scene/groups.json", results);
        }
        finally
        {
            StudioCore.Smithbox.Instance = before;
        }
    }

    private static T Blank<T>() where T : class
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }

    private sealed class Dice(ulong state)
    {
        public uint Below(uint count)
        {
            state += 0x9E3779B97F4A7C15;
            var mixed = (state ^ (state >> 30)) * 0xBF58476D1CE4E5B9;
            mixed = (mixed ^ (mixed >> 27)) * 0x94D049BB133111EB;
            return (uint)((mixed ^ (mixed >> 31)) % count);
        }
    }

    private static MapContainer Load(ProjectType game, IMsb msb)
    {
        var view = Blank<MapEditorView>();
        view.Project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game } };
        var map = new MapContainer(view, "m24_01_00_00");
        map.LoadMSB(msb);
        foreach (var entity in map.Objects)
            GC.SuppressFinalize(entity);
        return map;
    }

    private static string[] Round(MapContainer map, int round)
    {
        var dice = new Dice((ulong)round);
        var collisions = map.Objects.Where(EntityHelper.IsPartCollision).ToArray();
        foreach (var entity in map.Objects)
        {
            foreach (var name in Fields)
            {
                if (PropFinderUtil.FindProperty(name, entity.WrappedObject) is not { } property || PropFinderUtil.FindPropertyObject(property, entity.WrappedObject) is not { } target)
                    continue;
                switch (property.GetValue(target))
                {
                    case Array words:
                        var isEmpty = dice.Below(3) == 0;
                        for (var i = 0; i < words.Length; i++)
                        {
                            var word = dice.Below(4) == 0 && !isEmpty ? dice.Below(65536) : 0;
                            words.SetValue(words.GetType() == typeof(int[]) ? (int)word : word, i);
                        }
                        break;
                    case bool: property.SetValue(target, dice.Below(2) == 1); break;
                    case byte: property.SetValue(target, (byte)dice.Below(name == "HitFilterID" ? 64u : 3u)); break;
                    case sbyte: property.SetValue(target, (sbyte)dice.Below(64)); break;
                    case int: property.SetValue(target, (int)dice.Below(3)); break;
                    case string or null when property.PropertyType == typeof(string):
                        var index = dice.Below((uint)collisions.Length + 1);
                        property.SetValue(target, index == collisions.Length ? "" : collisions[index].Name);
                        break;
                }
            }
        }
        return map.Objects.Select(entity => $"{Groups(map, entity)} {Shadow(entity)}").ToArray();
    }

    private static string Groups(MapContainer map, Entity entity)
    {
        typeof(Entity).GetMethod("UpdateDispDrawGroups", All).Invoke(entity, []);
        if (!entity.HasRenderGroups)
            return "none";
        static string Words(uint[] words) => words == null ? "-" : string.Join(',', words.Select(word => word.ToString("x")));
        return $"{map.Objects.IndexOf(entity.RenderGroupOwner ?? entity)} {Words(entity.RenderDrawGroups)} {Words(entity.RenderDisplayGroups)}";
    }

    /// <summary>As RefreshShadowFlags has it, which needs a mesh.</summary>
    private static string Shadow(Entity entity)
    {
        if (entity is not MsbEntity { Type: MsbEntityType.Part })
            return "11";
        var read = typeof(MsbEntity).GetMethod("ReadShadowFlag", All);
        bool? Read(string name) => (bool?)read.Invoke(entity, [name]);
        bool? Overridden(string over, string value, bool fallback) => Read(over) is { } on ? on ? Read(value) ?? fallback : fallback : null;
        var source = Overridden("OverrideDirLightShadowSrc", "IsDirLightShadowSrc", true) ?? Read("IsShadowSrc") ?? Read("ShadowSource") ?? true;
        var only = Overridden("OverrideShadowOnly", "IsShadowOnly", false) ?? Read("IsShadowOnly") ?? false;
        var receives = Overridden("OverrideShadowDest", "IsShadowDest", true) ?? Read("IsShadowDest") ?? Read("ShadowDest") ?? true;
        return $"{(source || only ? 1 : 0)}{(receives ? 1 : 0)}";
    }
}
