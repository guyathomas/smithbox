using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.RegularExpressions;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: every value of the rules of each game, by its name, with one line for each game.</summary>
public sealed class GameReadProfiles : IFixtureGenerator
{
    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        var options = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
        var games = Enum.GetValues<Game>().Select(game => $"\"{game}\": {JsonSerializer.Serialize(Value(GameReadProfile.For(game)), options)}");
        fixtures.Bytes("profiles.json", Encoding.UTF8.GetBytes($"{{\n{string.Join(",\n", games)}\n}}\n"));
    }

    private static object Value(object value) => value switch
    {
        null or bool or string or byte or int or uint => value,
        Enum => value.ToString(),
        Regex regex => regex.ToString(),
        ITuple tuple => Enumerable.Range(0, tuple.Length).Select(i => Value(tuple[i])).ToArray(),
        IEnumerable list => list.Cast<object>().Select(Value).ToArray(),
        // The Havok builds are told apart by the fields that hold them
        _ when value.GetType().Name == "HkxHavok" => value.GetType().GetFields().Single(f => f.IsStatic && f.GetValue(null) == value).Name,
        _ => Properties(value),
    };

    private static Dictionary<string, object> Properties(object value) =>
        value.GetType().GetProperties(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)
            // What the rules of effects have as a dictionary comes from their table
            .Where(p => p.Name is not ("EqualityContract" or "Actions"))
            .OrderBy(p => p.Name, StringComparer.Ordinal)
            .ToDictionary(p => p.Name, p => Value(p.GetValue(value)));
}
