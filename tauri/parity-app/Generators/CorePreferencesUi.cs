using System.ComponentModel.DataAnnotations;
using System.Reflection;
using StudioCore.Application;
using StudioCore.Preferences;
using StudioCore.Utilities.MCP;

namespace Smithbox.Parity.CorePreferencesUi;

/// <summary>What the Preferences window lists: the settings of each tab by section, and what the enums among them are called.</summary>
public sealed class CorePreferencesUi : IFixtureGenerator
{
    public string Crate => "ed-project";

    public void Generate(Fixtures fixtures)
    {
        var menu = new PreferencesMenu();
        var tabs = new SortedDictionary<string, object>(StringComparer.Ordinal);

        foreach (var field in typeof(PreferencesMenu).GetFields(BindingFlags.Instance | BindingFlags.NonPublic)
                     .Where(field => field.FieldType == typeof(List<PreferenceItem>)))
        {
            var sections = ((List<PreferenceItem>)field.GetValue(menu)).GroupBy(item => item.Section).ToList();

            tabs[field.Name.Replace("PrefList", "")] = sections
                .Where(section => section.Key == SectionCategory.General)
                .Concat(sections.Where(section => section.Key != SectionCategory.General))
                .Select(section => new
                {
                    title = DisplayName(section.Key),
                    items = section.OrderBy(item => item.OrderID).Select(item => new
                    {
                        title = item.Title,
                        tip = item.Description,
                        games = item.DisplayRestrictions.Where(game => game != ProjectType.Undefined)
                            .Select(game => game.ToString())
                    })
                });
        }

        var choices = new SortedDictionary<string, object>(StringComparer.Ordinal);
        foreach (var group in typeof(CFG).GetFields(BindingFlags.Instance | BindingFlags.Public)
                     .Where(field => field.FieldType.IsClass && field.FieldType != typeof(string)))
        {
            foreach (var field in group.FieldType.GetFields(BindingFlags.Instance | BindingFlags.Public)
                         .Where(field => field.FieldType.IsEnum))
            {
                choices[field.Name] = Enum.GetValues(field.FieldType).Cast<Enum>().Select(DisplayName);
            }
        }

        fixtures.Json("preferences_ui/preferences.json", new
        {
            tabs,
            choices,
            filters = Enum.GetValues<StudioCore.Renderer.RenderFilter>().Select(filter => DisplayName(filter)),
            toolGroups = McpToolGroups.Groups.Select(group => new { group.Key, group.LocKey })
        });
    }

    private static string DisplayName(Enum value)
        => value.GetType().GetField(value.ToString())?.GetCustomAttribute<DisplayAttribute>()?.Name ?? value.ToString();
}
