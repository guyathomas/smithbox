using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using System.Reflection;
using System.Text.Json;

namespace Smithbox.Parity;

/// <summary>Real Prefab&lt;T&gt; envelopes for every map format accepted by Prefab.New, using synthetic MSBs.</summary>
public sealed class MaptoolsPrefab : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(MaptoolsPrefab).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .First(a => a.Key == "ProjectDirectory").Value!;
        var maps = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-msb", "tests", "fixtures"));
        (ProjectType game, string source)[] games =
        [
            (ProjectType.DS1, "ds1/full"), (ProjectType.DS1R, "ds1/full-be"),
            (ProjectType.DS2, "ds2/le/full"), (ProjectType.DS2S, "ds2/scholar/full"),
            (ProjectType.BB, "bb/full"), (ProjectType.DS3, "ds3/full"), (ProjectType.SDT, "sdt/full"),
            (ProjectType.ER, "er/full"), (ProjectType.AC6, "ac6/full"), (ProjectType.NR, "nr/full")
        ];
        foreach (var (game, source) in games)
        {
            var original = File.ReadAllBytes(Path.Join(maps, source + ".msb"));
            var map = MsbGameAdapter.For(game).Read(original);
            var closed = typeof(Prefab).Assembly.GetType(typeof(Prefab).FullName + "\u00601", true)!.MakeGenericType(map.GetType());
            var prefab = (Prefab)Activator.CreateInstance(closed)!;
            prefab.Type = game;
            prefab.PrefabName = "Courtyard_" + game;
            prefab.TagList = ["castle", " stone", "", "庭"];
            closed.GetProperty("AssetContainerBytes")!.SetValue(prefab, map.Write(DCX.Type.None));
            var json = JsonSerializer.SerializeToUtf8Bytes(prefab, closed, new JsonSerializerOptions { WriteIndented = true });
            fixtures.Bytes("prefab/" + game + ".json", json);

            // A second pass can also read back the JSON emitted by the Rust tests.
            var readBack = Environment.GetEnvironmentVariable("SMITHBOX_PREFAB_ROUNDTRIP");
            if (string.IsNullOrEmpty(readBack)) continue;
            var path = Path.Combine(readBack, game + ".json");
            var imported = (Prefab)Activator.CreateInstance(closed)!;
            if (!imported.ImportJson(path) || imported.Type != game || imported.PrefabName != prefab.PrefabName ||
                !imported.TagList.SequenceEqual(prefab.TagList) ||
                imported.GetSelectedPrefabObjects().Count != PrefabUtils.GetMapMsbEntries(map).Count())
                throw new InvalidDataException("Failed prefab round trip for " + game);
            Console.WriteLine("Imported " + game + " prefab");
        }
    }
}
