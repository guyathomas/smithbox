using System.ComponentModel.DataAnnotations;
using System.Globalization;
using System.Reflection;
using System.Text.RegularExpressions;
using StudioCore.Application;
using StudioCore.Preferences;
using StudioCore.Utilities.MCP;

namespace Smithbox.Parity.CorePreferencesUi;

/// <summary>What the Preferences window lists: the settings of each tab by section, and what the enums among them are called.</summary>
public sealed partial class CorePreferencesUi : IFixtureGenerator
{
    public string Crate => "ed-project";

    public void Generate(Fixtures fixtures)
    {
        var menu = new PreferencesMenu();
        var source = ReadDefinitions(fixtures.Directory);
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
                            .Select(game => game.ToString()),
                        settings = source.Settings.GetValueOrDefault((field.Name.Replace("PrefList", ""), item.Section.ToString(), item.OrderID, item.Title), [])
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
            numbers = source.Numbers,
            filters = Enum.GetValues<StudioCore.Renderer.RenderFilter>().Select(filter => DisplayName(filter)),
            toolGroups = McpToolGroups.Groups.Select(group => new { group.Key, group.LocKey })
        });
    }

    /// <summary>
    /// What the definitions say about each setting, which only their text shows: the settings that an item reads or changes, by
    /// tab, section, place and title, and the widget of each number with the arguments after the value (speed, minimum, maximum).
    /// </summary>
    private static (Dictionary<(string, string, int, string), string[]> Settings, SortedDictionary<string, object> Numbers) ReadDefinitions(
        string fixtures)
    {
        var folder = Path.Join(fixtures, "../../../../../src/Smithbox.Program/Preferences/Definitions");
        var settings = new Dictionary<(string, string, int, string), string[]>();
        var numbers = new SortedDictionary<string, object>(StringComparer.Ordinal);

        foreach (var file in Directory.GetFiles(folder, "*Prefs.cs"))
        {
            var methods = Method().Split(File.ReadAllText(file)).Skip(1).ToList();
            var helpers = methods.Where(method => !method.StartsWith("PreferenceItem"))
                .ToDictionary(method => Name().Match(method).Groups[1].Value);

            foreach (var item in methods.Where(method => method.StartsWith("PreferenceItem")))
            {
                // What it calls, and what that calls
                var left = new Dictionary<string, string>(helpers);
                var text = item;
                for (var round = 0; round < 3; round++)
                {
                    foreach (var (name, helper) in left.Where(helper => text.Contains($"{helper.Key}(")).ToList())
                    {
                        text += helper;
                        left.Remove(name);
                    }
                }

                var key = (Path.GetFileName(file).Replace("Prefs.cs", ""), Section().Match(item).Groups[1].Value,
                    int.Parse(Order().Match(item).Groups[1].Value), Title().Match(item).Groups[1].Value);
                settings[key] = Setting().Matches(text).Select(match => match.Groups[1].Value).Distinct().ToArray();

                foreach (Match match in Number().Matches(text))
                {
                    var values = match.Groups[3].Value.Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries)
                        .TakeWhile(value => !value.StartsWith('"')).Select(Value);
                    numbers[match.Groups[2].Value] = new { widget = match.Groups[1].Value, values };
                }
            }
        }

        return (settings, numbers);
    }

    private static double Value(string text)
    {
        if (text.StartsWith("CFG."))
        {
            var constant = typeof(CFG).GetField(text[4..], BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic);
            text = Convert.ToString(constant!.GetValue(null), CultureInfo.InvariantCulture);
        }
        return double.Parse(text.TrimEnd('f'), CultureInfo.InvariantCulture);
    }

    [GeneratedRegex(@"^    (?:public|private|internal) static (?:async )?(?=[\w<>(),\[\] ]+ \w+\()", RegexOptions.Multiline)]
    private static partial Regex Method();

    [GeneratedRegex(@"(\w+)\(")]
    private static partial Regex Name();

    [GeneratedRegex(@"Title = ""(\w+)""")]
    private static partial Regex Title();

    [GeneratedRegex(@"Section = SectionCategory\.(\w+)")]
    private static partial Regex Section();

    [GeneratedRegex(@"OrderID = (\d+)")]
    private static partial Regex Order();

    [GeneratedRegex(@"CFG\.Current\.\w+\.(\w+)\b(?!\()")]
    private static partial Regex Setting();

    [GeneratedRegex(@"\b(\w*(?:Slider|Drag|Input)(?:Float3?|Int|Uint))\([^;]*?ref CFG\.Current\.\w+\.(\w+)((?:,\s*[^,()]+)*)\)")]
    private static partial Regex Number();

    private static string DisplayName(Enum value)
        => value.GetType().GetField(value.ToString())?.GetCustomAttribute<DisplayAttribute>()?.Name ?? value.ToString();
}
