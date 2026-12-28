using System.Numerics;
using System.Reflection;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity;

/// <summary>Geometry and filtering used by Mass Create and Create at Point.</summary>
public sealed class MaptoolsCreate : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        const BindingFlags instance = BindingFlags.NonPublic | BindingFlags.Instance;
        const BindingFlags statics = BindingFlags.NonPublic | BindingFlags.Static;
        var type = typeof(MassCreateTool);
        var tool = new MassCreateTool(null, null, null);
        var offset = type.GetMethod("GetGridOffset", instance)!;
        var category = type.GetMethod("GetAssetCategory", statics)!;
        var wrap = typeof(CreateAtPointTool).GetMethod("Wrap", statics)!;
        var positions = new List<object>();
        foreach (var (columns, rows, x, z, gap) in new[] { (10,10,5f,5f,10f), (1,1,0f,0f,2f),
            (7,2,-3.75f,8f,1.25f), (3,5,4.5f,-1.2f,0f) })
        {
            type.GetField("RowLength", instance)!.SetValue(tool, columns);
            type.GetField("MaxRows", instance)!.SetValue(tool, rows);
            type.GetField("ColumnSpacing", instance)!.SetValue(tool, x);
            type.GetField("RowSpacing", instance)!.SetValue(tool, z);
            type.GetField("GridGap", instance)!.SetValue(tool, gap);
            foreach (int i in new[] { 0,1,columns-1,columns,columns*rows-1,columns*rows,columns*rows+1,6991 })
            {
                var v = (Vector3)offset.Invoke(tool, [i])!;
                positions.Add(new { columns, rows, x, z, gap, i, point = new[] { v.X,v.Y,v.Z } });
            }
        }
        string[] ids = ["AEG001_001", "aEg012_300", "aeg12_000", "aeg000", "o1234", "C1", "o", "AEG209_123_l"];
        float[] values = [-1080,-360,-181,-180,-179.5f,-1,0,179.5f,180,181,360,720,3601];
        fixtures.Json("create/placement.json", new {
            positions,
            categories = ids.Select(id => new { id, category=category.Invoke(null,[id]) }).ToArray(),
            turns = values.Select(degrees => new { degrees, angle=wrap.Invoke(null,[degrees]) }).ToArray(),
        });
    }
}
