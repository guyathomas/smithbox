using StudioCore.Application;
using System.Reflection;

namespace Smithbox.Parity;

/// <summary>Version parsing is independent of the native window and the network.</summary>
public sealed class CoreUpdaterRelease : IFixtureGenerator
{
    public string Crate => "../packaging";

    public void Generate(Fixtures fixtures)
    {
        var parse = typeof(ProgramUpdater).GetMethod("TryParseVersion", BindingFlags.NonPublic | BindingFlags.Static)!;
        List<object> examples = [];
        foreach (var tag in new[]
        {
            "", "v", "3", " V3 ", "v3.0", "3.0.0", "v3.0.0.0", "vvV3.004.01", "3.10", "3.1.0.13",
            "3.2.1-rc", "3..2", "2147483647.0", "3.2147483648", "3.1.0.0.1", "1.2.-1", "4.0+build",
            "V 4.1", "2.+1", "1. 2.3", "1.02.3.004", "v1/2", "v3.", "3.0-beta.1"
        })
        {
            object[] args = [tag, null];
            var ok = (bool)parse.Invoke(null, args)!;
            int[] numbers = null;
            if (ok)
            {
                var value = (Version)args[1]!;
                numbers = [value.Major, value.Minor, value.Build, value.Revision];
            }
            examples.Add(new { Tag = tag, Numbers = numbers });
        }
        fixtures.Json("versions.json", examples);
    }
}
