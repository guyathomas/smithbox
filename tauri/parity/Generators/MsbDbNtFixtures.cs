using System.Reflection;
using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbDbNtFixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = new MsbFixtures<MSB_DB_NT>
        {
            Complete = entry =>
            {
                if (entry is MSB_DB_NT.Part.EnemyBase enemy)
                    enemy.SceneGparamData ??= new();
                if (entry is MSB_DB_NT.Region.MapConnection connection)
                    connection.ConnectionMapID ??= new sbyte[4];
            },
        };
        maps.WriteNew(fixtures, "db_nt/new");
        maps.Write(fixtures, "db_nt/empty", new MSB_DB_NT());
        maps.Write(fixtures, "db_nt/names", maps.Duplicates());

        // The C# can't write an asset it has read, nor read a model of a prefab
        var full = maps.Full(kind => (kind.Param.Name, kind.List) is not (("Parts", "Assets") or ("Models", "PrefabAssets")));
        MsbFixtures<MSB_DB_NT>.Set(full.Routes.Others[1], "OtherID", 1234);
        maps.Write(fixtures, "db_nt/full", full);

        var assets = new MSB_DB_NT();
        assets.Models.Add(new MSB_DB_NT.Model.Asset { Name = "AEG001_001" });
        assets.Parts.Add(new MSB_DB_NT.Part.Asset { Name = "a" });
        var asset = new MSB_DB_NT.Part.Asset { Name = "b", ModelName = "AEG001_001" };
        Fill(asset, new Random(1));
        assets.Parts.Add(asset);
        maps.Write(fixtures, "db_nt/assets", assets, rewrites: false);

        var versions = new MSB_DB_NT();
        versions.Models.Version = 1;
        versions.Events.Version = -2;
        versions.Regions.Version = 3;
        versions.Routes.Version = 4;
        versions.Layers.Version = 5;
        versions.Parts.Version = 6;
        versions.Regions.Add(new MSB_DB_NT.Region.Other { Shape = new MSB.Shape.Composite() });
        maps.Write(fixtures, "db_nt/versions", versions);
        byte[] none = new byte[8], eight = [8, 0, 0, 0, 0, 0, 0, 0], one = [1, 0, 0, 0];
        MsbFixtures<MSB_DB_NT>.WriteDamaged(fixtures, "db_nt", 400, ["full", "names", "versions"],
        [
            // The offset of a struct that regions don't have here
            ("EntryPoints b", null, 0x68, eight),
            // The value the C# forgets to read, and the last of the same struct
            ("Enemies b", 0x78, 0x2C, one), ("Enemies b", 0x78, 0x5C, one),
            // A part without something it should have, and one with something it shouldn't have
            ("Enemies b", null, 0x58, none), ("Enemies b", null, 0x80, none), ("DummyAssets b", null, 0x58, eight),
            ("MufflingPortalLinks b", null, 0, none),
        ]);
    }

    /// <summary>Puts a different number in every property, also those of the structs in it.</summary>
    private static void Fill(object target, Random random)
    {
        foreach (var property in target.GetType().GetProperties(BindingFlags.Instance | BindingFlags.Public).OrderBy(p => p.MetadataToken))
        {
            var value = property.GetValue(target);
            if (value is Array array)
            {
                for (var i = 0; i < array.Length; i++)
                    array.SetValue(Convert.ChangeType(random.Next(1, 100), array.GetType().GetElementType()), i);
            }
            else if (value is System.Numerics.Vector3)
                property.SetValue(target, new System.Numerics.Vector3(random.Next(100), random.Next(100), random.Next(100)));
            else if (value is bool flag)
                property.SetValue(target, !flag);
            else if (value != null && property.PropertyType.IsPrimitive && property.GetSetMethod() != null)
                property.SetValue(target, Convert.ChangeType(random.Next(1, 100), property.PropertyType));
            else if (value != null && property.PropertyType.IsNested && property.PropertyType.IsClass)
                Fill(value, random);
        }
    }
}
