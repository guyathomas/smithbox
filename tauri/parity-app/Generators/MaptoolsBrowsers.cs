using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using System.Runtime.CompilerServices;

namespace Smithbox.Parity;

/// <summary>Exercise the display tool's numbering, independent of object creation rules.</summary>
public sealed class MaptoolsBrowsers : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        var view = (MapEditorView)RuntimeHelpers.GetUninitializedObject(typeof(MapEditorView));
        GC.SuppressFinalize(view);
        List<object> ranges = [];
        foreach (var game in new[]
        {
            ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.DS2, ProjectType.DS2S,
            ProjectType.BB, ProjectType.DS3, ProjectType.SDT, ProjectType.ER, ProjectType.AC6,
            ProjectType.NR, ProjectType.DB_NT, ProjectType.DB
        })
        {
            view.Project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
            var identifiers = new EntityIdentifierTool(view, view.Project);
            foreach (var map in new[] { "m10_00_00_00", "m12_43_09_02", "m60_44_50_00", "m61_02_04_01" })
                ranges.Add(new { Game = game.ToString(), Map = map, Base = identifiers.GetBaseIdentifier(map) });
        }
        fixtures.Json("browsers/identifier-ranges.json", ranges);
    }
}
