using System.Numerics;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Smithbox.Parity.Nav.Scripts;

/// <summary>FNV-1a over little-endian values.</summary>
internal sealed class Hash
{
    private ulong _value = 0xcbf29ce484222325;

    public Hash Add(ReadOnlySpan<byte> bytes)
    {
        foreach (byte b in bytes)
            _value = (_value ^ b) * 0x100000001b3;
        return this;
    }

    public Hash Add(int value) => Add(BitConverter.GetBytes(value));
    public Hash Add(float value) => Add(BitConverter.SingleToInt32Bits(value));
    public Hash Add(Vector3 v) => Add(v.X).Add(v.Y).Add(v.Z);
    public override string ToString() => _value.ToString("x16");
    public static string Of(string text) => new Hash().Add(Encoding.UTF8.GetBytes(text)).ToString();
}

/// <summary>What the scripts share: seeded random values and the lines.</summary>
internal abstract class Script(string seed)
{
    public static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        IncludeFields = true,
        Converters = { new JsonStringEnumConverter() },
    };

    protected readonly Random Random = new(seed.Aggregate(13, (hash, c) => hash * 31 + c));
    private readonly StringBuilder _lines = new();

    protected float Between(float min, float max) => MathF.Round(min + (max - min) * Random.NextSingle(), 3);
    protected Vector3 Between3(float size) => new(Between(-size, size), Between(-size, size), Between(-size, size));
    protected bool Sometimes(double chance) => Random.NextDouble() < chance;
    protected T Of<T>(IReadOnlyList<T> list) => list[Random.Next(list.Count)];
    protected void Line(object line) => _lines.Append(JsonSerializer.Serialize(line, Options)).Append('\n');
    protected byte[] Lines => Encoding.UTF8.GetBytes(_lines.ToString());

    protected static int[] Matrix(Matrix4x4 m) =>
        new[] { m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44 }.Select(BitConverter.SingleToInt32Bits).ToArray();

    protected static float[] Floats(Vector3 v) => [v.X, v.Y, v.Z];

    /// <summary>Whether a step went through: what C# throws at is left out.</summary>
    protected static bool Try(Action step)
    {
        try
        {
            step();
            return true;
        }
        catch (Exception e) when (e is ArgumentException or IndexOutOfRangeException or InvalidOperationException or NullReferenceException or KeyNotFoundException)
        {
            return false;
        }
    }
}
