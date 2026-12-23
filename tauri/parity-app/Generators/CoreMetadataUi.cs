using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Editors.ParamEditor;

namespace Smithbox.Parity.CoreMetadataUiFixtures;

/// <summary>
/// What the Aliases and Enums pages save: ProjectAliasMenu.SaveUnsavedLocal and ProjectEnumMenu.SaveUnsavedLocal, with the
/// entries in the order of their Sort buttons.
/// </summary>
public sealed class CoreMetadataUi : IFixtureGenerator
{
    public string Crate => "ed-project";

    private static readonly string[] Ids =
    [
        "c10", "C2", "c1", "m10_00_00_00", "m10_00_00_00_", "m2_0", "", "0011", "9", "10", "a_b", "aC", "ab", "a-b", "é1", "e2", "c003",
        "c01_2", "99999999999999999999", "100000000000000000000", "日本", "x 1", "x  1", "x12y3", "x12Y2", "Z", "_", "~", "123:7", "123:2147483648",
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        // Its texts are their keys
        Startup.Current ??= new Startup { Program_Language = "Test Language" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => { });

        var folder = Directory.CreateTempSubdirectory("smithbox-metadata-").FullName;
        try
        {
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Mod", ProjectType = ProjectType.ER, ProjectPath = folder } };
            project.Handler = new ProjectEditorHandler(project);

            var aliases = Ids.Select((id, index) => new AliasEntry
            {
                ID = id,
                Name = index % 3 == 0 ? "" : $"Zoë's \"{id}\" <&> \\ / + ` \t 😀",
                Description = index % 5 == 0 ? "Höhle" : "",
                Tags = index % 4 == 0 ? ["one", "zwei & drei"] : [],
            }).ToList();
            var option = new ParamEnumEntry { Key = "MY_ENUM", Names = [new("English", "Mine"), new("日本語", "列挙")], Options = [] };
            foreach (var key in new[] { "10", "-1", "9", "+3", " 4 ", "2147483647", "0", "007", "-2147483648" })
                option.Options.Add(new ParamEnumOption { Key = key, Names = [new("English", $"Is {key}"), new("Français", "été")] });
            option.Options[1].Descriptions = [new("English", "Less than <nothing>")];
            var words = new ParamEnumEntry { Key = "WORDS", Names = [], Options = [] };
            foreach (var key in new[] { "b", "A", "a_1", "B2", "a", "é", "f", "1.5", "a-1", "99999999999" })
                words.Options.Add(new ParamEnumOption { Key = key, Names = [] });

            var relaxed = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping, WriteIndented = true };
            fixtures.Bytes("metadata_ui/before.json", Encoding.UTF8.GetBytes(JsonSerializer.Serialize(new { Aliases = aliases, Enums = new[] { option, words } }, relaxed)));

            project.Handler.ProjectData = new ProjectData(project) { Aliases = new AliasStore { [ProjectAliasType.Characters] = aliases } };
            project.UnsavedAliasTypes.Add(ProjectAliasType.Characters);
            new ProjectAliasMenu().SaveUnsavedLocal(project);

            option.Options.Sort();
            words.Options.Sort();
            project.Handler.ParamData = new ParamData(project) { Enums = new ParamEnums { List = [option, words] } };
            project.HasUnsavedEnums = true;
            new ProjectEnumMenu().SaveUnsavedLocal(project);

            var assets = Path.Combine(folder, ".smithbox", "Assets");
            fixtures.Bytes("metadata_ui/Characters.json", File.ReadAllBytes(Path.Combine(assets, "Aliases", "Characters.json")));
            foreach (var name in new[] { "MY_ENUM.json", "WORDS.json" })
                fixtures.Bytes($"metadata_ui/{name}", File.ReadAllBytes(Path.Combine(assets, "PARAM", "ER", "Param Enums", name)));
        }
        finally
        {
            Directory.Delete(folder, true);
        }
    }
}
