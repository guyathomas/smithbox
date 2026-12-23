using System.Reflection;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Smithbox.Parity;

/// <summary>Writes the fixtures for one Rust crate. Must be deterministic: seed any random values.</summary>
public interface IFixtureGenerator
{
    /// <summary>The crate the fixtures belong to, e.g. sb-params</summary>
    string Crate { get; }

    void Generate(Fixtures fixtures);
}

/// <summary>A crate's tests/fixtures folder.</summary>
public sealed class Fixtures
{
    private static readonly JsonSerializerOptions Options = new()
    {
        WriteIndented = true,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        IncludeFields = true,
        Converters = { new JsonStringEnumConverter() }
    };

    public string Directory { get; }

    public int Count { get; private set; }

    public Fixtures(string crate)
    {
        var project = typeof(Fixtures).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .First(a => a.Key == "ProjectDirectory").Value;
        Directory = Path.GetFullPath(Path.Join(project, "..", "crates", crate, "tests", "fixtures"));
    }

    /// <summary>Writes a file as C# wrote it, which Rust must read and write back byte for byte.</summary>
    public void Bytes(string name, ReadOnlySpan<byte> data)
    {
        File.WriteAllBytes(PathFor(name), data);
    }

    /// <summary>Writes the values C# reads from a file, which Rust must read as well.</summary>
    public void Json(string name, object value)
    {
        File.WriteAllText(PathFor(name), JsonSerializer.Serialize(value, Options).ReplaceLineEndings("\n") + "\n");
    }

    private string PathFor(string name)
    {
        var path = Path.Join(Directory, name);
        System.IO.Directory.CreateDirectory(Path.GetDirectoryName(path));
        Count++;
        return path;
    }
}
