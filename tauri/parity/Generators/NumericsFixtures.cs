using System.Numerics;
using System.Runtime.CompilerServices;

namespace Smithbox.Parity;

/// <summary>
/// The System.Numerics functions the C# app builds geometry with. numerics.bin: the number of cases, of input and
/// of output floats per case, then each case's inputs and outputs. crates/sb-io/tests/numerics.rs names them.
/// </summary>
public sealed class NumericsFixtures : IFixtureGenerator
{
    private const int Inputs = 4 * 4 + 2 * 16 + 2 * 4 + 1;
    private const int Cases = 240;

    public string Crate => "sb-io";

    public void Generate(Fixtures fixtures)
    {
        var inputs = CreateInputs();
        var cold = inputs.Select(Compute).ToList();

        // The JIT recompiles these methods once they run often. Both versions must round the same way
        for (int round = 0; round < 40; round++)
        {
            for (int i = 0; i < inputs.Count; i++)
            {
                if (!Compute(inputs[i]).AsSpan().SequenceEqual(cold[i]))
                    throw new InvalidDataException($"Case {i} changed in round {round}.");
            }
            Thread.Sleep(25);
        }

        var stream = new MemoryStream();
        var writer = new BinaryWriter(stream);
        writer.Write(inputs.Count);
        writer.Write(Inputs);
        writer.Write(cold[0].Length);
        for (int i = 0; i < inputs.Count; i++)
        {
            foreach (var value in inputs[i].Concat(cold[i]))
                writer.Write(value);
        }
        fixtures.Bytes("numerics.bin", stream.ToArray());
    }

    private static List<float[]> CreateInputs()
    {
        var random = new Random(20261223);
        float[] special = [0f, -0f, 1f, -1f, 0.5f, float.NaN, float.PositiveInfinity, float.NegativeInfinity, float.Epsilon, float.MaxValue, 1e-20f];

        var result = new List<float[]>();
        for (int c = 0; c < Cases; c++)
        {
            // A third plain values, a third with mixed magnitudes, and the rest with special values between them
            float Next()
            {
                var value = (float)(random.NextDouble() * 2 - 1);
                return (c % 3) switch
                {
                    0 => value * 4,
                    1 => value * MathF.Pow(2, random.Next(-14, 14)),
                    _ => random.Next(4) == 0 ? special[random.Next(special.Length)] : value,
                };
            }

            var values = new float[Inputs];
            for (int i = 0; i < Inputs; i++)
                values[i] = Next();

            // Rotations and affine matrices, which is what real code passes
            if (c % 3 != 2)
            {
                var q1 = Quaternion.Normalize(new Quaternion(values[48], values[49], values[50], values[51]));
                var q2 = c % 6 == 0 ? new Quaternion(q1.X, q1.Y, q1.Z + 1e-4f, q1.W) : new Quaternion(values[52], values[53], values[54], values[55]);
                q2 = Quaternion.Normalize(q2);
                Write(values, 48, q1);
                Write(values, 52, q2);

                if (c % 2 == 0)
                {
                    var affine = Matrix4x4.CreateScale(values[0], values[1], values[2]) * Matrix4x4.CreateFromQuaternion(q1);
                    affine.Translation = new Vector3(values[4], values[5], values[6]);
                    Write(values, 16, affine);
                }
                values[56] = (float)random.NextDouble();
            }

            // Degenerate scales for Decompose, and a singular matrix for Invert
            if (c % 24 == 1)
                Write(values, 16, Matrix4x4.CreateScale(c % 48 == 1 ? 0 : 2, c % 5, c % 7 == 0 ? 0 : 3));
            result.Add(values);
        }
        return result;
    }

    private static void Write(float[] values, int at, Quaternion q) => new[] { q.X, q.Y, q.Z, q.W }.CopyTo(values, at);

    private static void Write(float[] values, int at, Matrix4x4 m)
    {
        for (int i = 0; i < 16; i++)
            values[at + i] = m[i / 4, i % 4];
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static float[] Compute(float[] f)
    {
        var r = new List<float>();
        void Add1(float v) => r.Add(v);
        void Add2(Vector2 v) => r.AddRange([v.X, v.Y]);
        void Add3(Vector3 v) => r.AddRange([v.X, v.Y, v.Z]);
        void Add4(Vector4 v) => r.AddRange([v.X, v.Y, v.Z, v.W]);
        void AddQ(Quaternion v) => r.AddRange([v.X, v.Y, v.Z, v.W]);
        void AddM(Matrix4x4 v)
        {
            for (int i = 0; i < 16; i++)
                r.Add(v[i / 4, i % 4]);
        }

        var a4 = new Vector4(f[0], f[1], f[2], f[3]);
        var b4 = new Vector4(f[4], f[5], f[6], f[7]);
        var a3 = new Vector3(f[8], f[9], f[10]);
        var b3 = new Vector3(f[12], f[13], f[14]);
        var a2 = new Vector2(f[0], f[1]);
        var b2 = new Vector2(f[4], f[5]);
        var m = new Matrix4x4(f[16], f[17], f[18], f[19], f[20], f[21], f[22], f[23], f[24], f[25], f[26], f[27], f[28], f[29], f[30], f[31]);
        var n = new Matrix4x4(f[32], f[33], f[34], f[35], f[36], f[37], f[38], f[39], f[40], f[41], f[42], f[43], f[44], f[45], f[46], f[47]);
        var p = new Quaternion(f[48], f[49], f[50], f[51]);
        var q = new Quaternion(f[52], f[53], f[54], f[55]);
        var t = f[56];

        // Vector3
        Add1(Vector3.Dot(a3, b3));
        Add3(Vector3.Cross(a3, b3));
        Add1(a3.Length());
        Add1(a3.LengthSquared());
        Add3(Vector3.Normalize(a3));
        Add1(Vector3.Distance(a3, b3));
        Add1(Vector3.DistanceSquared(a3, b3));
        Add3(Vector3.Min(a3, b3));
        Add3(Vector3.Max(a3, b3));
        Add3(Vector3.Clamp(a3, b3, Vector3.One));
        Add3(Vector3.Abs(a3));
        Add3(Vector3.Lerp(a3, b3, t));
        Add3(Vector3.Transform(a3, m));
        Add3(Vector3.TransformNormal(a3, m));
        Add3(Vector3.Transform(a3, p));
        Add3(Vector3.Reflect(a3, b3));
        Add3(a3 + b3);
        Add3(a3 - b3);
        Add3(a3 * b3);
        Add3(a3 / b3);
        Add3(a3 * t);
        Add3(a3 / t);
        Add3(-a3);
        Add4(Vector4.Transform(a3, m));

        // Vector2
        Add1(Vector2.Dot(a2, b2));
        Add1(Vector2.Cross(a2, b2));
        Add1(a2.Length());
        Add2(Vector2.Normalize(a2));
        Add1(Vector2.Distance(a2, b2));
        Add2(Vector2.Min(a2, b2));
        Add2(Vector2.Max(a2, b2));
        Add2(Vector2.Lerp(a2, b2, t));
        Add2(Vector2.Transform(a2, m));

        // Vector4
        Add1(Vector4.Dot(a4, b4));
        Add1(a4.Length());
        Add4(Vector4.Normalize(a4));
        Add4(Vector4.Lerp(a4, b4, t));
        Add4(Vector4.Transform(a4, m));
        Add4(Vector4.Transform(a4, p));

        // Quaternion
        Add1(Quaternion.Dot(p, q));
        AddQ(Quaternion.Normalize(p));
        AddQ(Quaternion.Conjugate(p));
        AddQ(Quaternion.Inverse(p));
        AddQ(p * q);
        AddQ(Quaternion.Concatenate(p, q));
        AddQ(Quaternion.Lerp(p, q, t));
        AddQ(Quaternion.CreateFromYawPitchRoll(a3.X, a3.Y, a3.Z));
        AddQ(Quaternion.CreateFromYawPitchRoll(t * 0.001f, t * 0.002f, 0));
        AddQ(Quaternion.CreateFromRotationMatrix(m));

        // Matrix4x4
        AddM(m * n);
        AddM(Matrix4x4.CreateFromQuaternion(p));
        AddM(Matrix4x4.CreateTranslation(a3));
        AddM(Matrix4x4.CreateScale(a3));
        AddM(Matrix4x4.Transpose(m));
        Add1(m.GetDeterminant());
        Add1(Matrix4x4.Invert(m, out var inverse) ? 1 : 0);
        AddM(inverse);
        Add1(Matrix4x4.Decompose(m, out var scale, out var rotation, out var translation) ? 1 : 0);
        Add3(scale);
        AddQ(rotation);
        Add3(translation);

        // From here on the results come from the C runtime, so other platforms may differ in the last bits
        AddQ(Quaternion.Slerp(p, q, t));
        AddQ(Quaternion.CreateFromAxisAngle(Vector3.Normalize(a3), t));
        AddM(Matrix4x4.CreateRotationX(t));
        AddM(Matrix4x4.CreateRotationY(t));
        AddM(Matrix4x4.CreateRotationZ(t));
        AddM(Matrix4x4.CreateFromAxisAngle(Vector3.UnitY, t));
        return [.. r];
    }
}
