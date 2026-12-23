using System.Globalization;
using System.Reflection;
using Microsoft.Extensions.Logging;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;

namespace Smithbox.Parity.CoreReferenceHelpersFixtures;

/// <summary>Which values of a field are ids, and the letter of each type of sound.</summary>
public sealed class CoreReferenceHelpers : IFixtureGenerator
{
    public string Crate => "sb-core";

    private enum Named
    {
        Zero = 0,
        Hundred = 100,
    }

    private static readonly object[] Values =
    [
        true, false, (sbyte)-1, (sbyte)127, (byte)0, (byte)255, (short)-32768, (ushort)65535, 0, 1, -1, 100, int.MaxValue, int.MinValue,
        0u, 1u, (uint)int.MaxValue, (uint)int.MaxValue + 1, uint.MaxValue, 0L, (long)int.MaxValue + 1, long.MaxValue, long.MinValue, 5UL,
        (ulong)long.MaxValue, (ulong)long.MaxValue + 1, ulong.MaxValue,
        0f, -0f, 1f, -1f, 0.5f, 1.5f, 2.5f, -0.5f, 100f, 16777216f, 123456792f, 999999936f, 1e9f, 2147483520f, 2147483648f, 9.223371e18f, 9.223372e18f,
        -9.223372e18f, 1e30f, float.NaN, float.PositiveInfinity, float.Epsilon,
        0d, -0d, 1d, 0.5d, 1.5d, 2.5d, 0.49999999999999994d, 100.25d, 2147483647d, 2147483647.5d, 2147483648d, -2147483648d, 9223372036854774784d,
        9223372036854775808d, -9223372036854775808d, double.NaN, double.NegativeInfinity,
        "", " ", "0", "1", "-1", "+5", " 42 ", "\t42\r\n", "4 2", "1.0", "1,000", "0x10", "1e3", "- 5", "(5)", "abc", "2147483648", "9223372036854775807",
        "9223372036854775808", "\u00a07", "\u0665", "007", "--1", "+",
        Named.Hundred, Named.Zero, (Named)7,
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;

        // The application reads its assets beside the program
        var project = typeof(CoreReferenceHelpers).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(assets))
            Directory.CreateSymbolicLink(assets, Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data", "Assets")));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        fixtures.Json("reference_helpers/ids.json", Values.Select(value => new
        {
            Type = value is Named ? "Enum" : value.GetType().Name,
            // As bits, so that the test has the same number
            Value = value switch
            {
                float f => BitConverter.SingleToUInt32Bits(f).ToString(),
                double d => BitConverter.DoubleToUInt64Bits(d).ToString(),
                Named n => ((int)n).ToString(),
                _ => $"{value}",
            },
            Effect = FxReferenceHelper.TryGetId(value, out var effect) ? effect : (int?)null,
            Sound = SoundReferenceHelper.TryGetId(value, out var sound) ? sound : null,
            Script = EsdReferenceHelper.TryGetId(value, false, out var script) ? script : (int?)null,
            Gimmick = EsdReferenceHelper.TryGetId(value, true, out var gimmick) ? gimmick : (int?)null,
            // ParamReferenceResolver
            Row = int.TryParse($"{value}", out var row) ? row : (int?)null,
        }));

        fixtures.Json("reference_helpers/sound_letters.json", Enum.GetValues<ProjectType>().Distinct().ToDictionary(game => game.ToString(), game =>
        {
            var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
            return string.Concat(Enumerable.Range(-1, 40).Select(type => SoundReferenceHelper.TypeLetter(entry, type) ?? "."));
        }));
    }
}
