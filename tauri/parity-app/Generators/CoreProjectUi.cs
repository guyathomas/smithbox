using System.Reflection;
using System.Text;
using System.Text.Json;
using StudioCore.Application;

namespace Smithbox.Parity.CoreProjectUiFixtures;

/// <summary>
/// The file of a project made in the Project Editor: ProjectConfigureMenu.SetupForCreation, then ProjectOrchestrator.CreateProject.
/// </summary>
public sealed class CoreProjectUi : IFixtureGenerator
{
    public string Crate => "ed-project";

    public void Generate(Fixtures fixtures)
    {
        var context = typeof(ProjectDescriptor).Assembly.GetType("StudioCore.Application.ProjectJsonSerializerContext");
        var instance = context.GetProperty("Default", BindingFlags.Public | BindingFlags.Static).GetValue(null);
        var options = (JsonSerializerOptions)context.GetProperty("Options").GetValue(instance);

        var form = new ProjectDescriptor { ProjectType = ProjectType.Undefined };
        form.EnableAllEditors();
        form.ProjectType = ProjectType.ER;
        form.ProjectName = "  Zoë's \"mod\" ";
        form.ProjectPath = "PROJECT";
        form.DataPath = "DATA";
        form.FolderTag = "a+b";
        form.EnableSoundEditor = false;

        var created = ProjectDescriptor.CreateNew(form);
        created.ProjectName = created.ProjectName.Trim();
        // The test puts in the id and the folders
        created.ProjectGUID = Guid.Empty;
        fixtures.Bytes("project_ui/created.json", Encoding.UTF8.GetBytes(JsonSerializer.Serialize(created, options)));
    }
}
