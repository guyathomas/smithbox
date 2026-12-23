using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The properties that the Model Editor finds in a FLVER2 by reflection.</summary>
public sealed class ModelFieldsFixtures : IFixtureGenerator
{
    public string Crate => "sb-assets";

    public void Generate(Fixtures fixtures) => fixtures.Json("flver_fields.json", ModelFields.Of(typeof(FLVER2)));
}

/// <summary>The same for the files beside a model.</summary>
public sealed class ModelSidecarFieldsFixtures : IFixtureGenerator
{
    public string Crate => "sb-mapfiles";

    public void Generate(Fixtures fixtures) => fixtures.Json("model_fields.json",
        ModelFields.Of(typeof(CLM2), typeof(EDGE), typeof(GRASS), typeof(HKXPWV), typeof(ACB)));
}

file static class ModelFields
{
    private const BindingFlags Public = BindingFlags.Instance | BindingFlags.Public;

    private sealed record Member(string Name, Type Type, bool CanSet, Func<object, object> Get);

    /// <summary>Every type of the library that can be reached from these, and every enum, in alphabetical order.</summary>
    public static object Of(params Type[] roots)
    {
        var types = new SortedDictionary<string, object>(StringComparer.Ordinal);
        var enums = new SortedDictionary<string, object>(StringComparer.Ordinal);
        var queue = new Queue<Type>(roots);

        while (queue.TryDequeue(out var type))
        {
            if (type.IsArray)
                queue.Enqueue(type.GetElementType());
            else if (type.IsGenericType)
                queue.Enqueue(type.GetGenericArguments()[0]);
            else if (type.Assembly != typeof(FLVER2).Assembly || types.ContainsKey(type.FullName))
                continue;
            else if (type.IsEnum)
                enums[type.FullName] = Enum(type);
            else
            {
                var fields = Members(type).ToList();
                types[type.FullName] = Describe(type, fields);
                fields.ForEach(f => queue.Enqueue(f.Type));

                if (type.IsAbstract)
                    foreach (var variant in type.Assembly.GetTypes().Where(t => t.BaseType == type))
                        queue.Enqueue(variant);

                if (Items(type) is { } item)
                    queue.Enqueue(item);
            }
        }

        return new { Types = types, Enums = enums };
    }

    private static object Enum(Type type) => new
    {
        Type = Name(type.GetEnumUnderlyingType(), null),
        Flags = type.IsDefined(typeof(FlagsAttribute)),
        Options = type.GetFields(BindingFlags.Static | BindingFlags.Public)
            .Select(f => new { f.Name, Value = Convert.ToInt64(f.GetRawConstantValue()) })
    };

    private static object Describe(Type type, List<Member> members)
    {
        // Properties of a new one, as when an entry is added to a list
        var canCreate = !type.IsAbstract && (type.IsValueType || type.GetConstructor(Type.EmptyTypes) != null);
        var made = type.IsAbstract ? null : canCreate ? Activator.CreateInstance(type) : Make(type);

        return new
        {
            Base = type.BaseType is { IsAbstract: true } parent && parent.Assembly == type.Assembly && !parent.IsGenericType ? parent.FullName : null,
            Items = Items(type) is { } item ? Name(item, null) : null,
            type.IsAbstract,
            CanCreate = canCreate,
            Fields = members.Select(m =>
            {
                var value = made == null ? null : m.Get(made);
                return new { m.Name, Type = Name(m.Type, value), m.CanSet, Default = Text(value) };
            })
        };
    }

    /// <summary>Those of types without a public constructor that takes nothing: from the others with zeros.</summary>
    private static object Make(Type type)
    {
        var constructor = type.GetConstructors(Public | BindingFlags.NonPublic)
            .Where(c => c.GetParameters().All(p => p.ParameterType.IsValueType))
            .OrderBy(c => c.GetParameters().Length)
            .FirstOrDefault();

        if (constructor == null)
            return null;

        return constructor.Invoke(constructor.GetParameters().Select(p =>
            p.HasDefaultValue ? p.DefaultValue : RuntimeHelpers.GetUninitializedObject(p.ParameterType)).ToArray());
    }

    private static Type Items(Type type) =>
        type.BaseType is { IsGenericType: true } parent && parent.GetGenericTypeDefinition() == typeof(List<>)
            ? parent.GetGenericArguments()[0]
            : null;

    private static IEnumerable<Member> Members(Type type)
    {
        // Not those of SoulsFile and List
        var properties = type.GetProperties(Public)
            .Where(p => p.DeclaringType.Assembly == type.Assembly && !p.DeclaringType.IsGenericType)
            .Where(p => p.GetIndexParameters().Length == 0)
            .OrderBy(p => p.MetadataToken)
            .Select(p => new Member(p.Name, p.PropertyType, p.GetSetMethod() != null, p.GetValue));

        var fields = type.GetFields(Public)
            .OrderBy(f => f.MetadataToken)
            .Select(f => new Member(f.Name, f.FieldType, !f.IsInitOnly, f.GetValue));

        return properties.Concat(fields);
    }

    private static string Name(Type type, object value)
    {
        if (type.IsArray)
            return $"{Name(type.GetElementType(), null)}[{(value as Array)?.Length}]";
        if (type.IsGenericType)
            return $"List<{Name(type.GetGenericArguments()[0], null)}>";
        if (type == typeof(bool)) return "bool";
        if (type == typeof(sbyte)) return "sbyte";
        if (type == typeof(byte)) return "byte";
        if (type == typeof(short)) return "short";
        if (type == typeof(ushort)) return "ushort";
        if (type == typeof(int)) return "int";
        if (type == typeof(uint)) return "uint";
        if (type == typeof(float)) return "float";
        if (type == typeof(string)) return "string";
        if (type == typeof(Color) || type.Namespace == typeof(Vector3).Namespace) return type.Name;
        return type.FullName;
    }

    /// <summary>The way Rust writes the value as text; the count of a list, nothing for an object.</summary>
    private static string Text(object value) => value switch
    {
        bool v => v ? "true" : "false",
        Vector2 v => Join(v.X, v.Y),
        Vector3 v => Join(v.X, v.Y, v.Z),
        Vector4 v => Join(v.X, v.Y, v.Z, v.W),
        Color v => Join(v.R, v.G, v.B, v.A),
        FLVER.VertexBoneWeights v => $"[{Join(v[0], v[1], v[2], v[3])}]",
        FLVER.VertexBoneIndices v => $"[{Join(v[0], v[1], v[2], v[3])}]",
        string or System.Enum => value.ToString(),
        float[] v => $"[{Join(v.Cast<object>().ToArray())}]",
        ICollection v => v.Count.ToString(),
        IFormattable v => v.ToString(null, CultureInfo.InvariantCulture),
        _ => null
    };

    private static string Join(params object[] values) =>
        string.Join(", ", values.Select(v => Convert.ToString(v, CultureInfo.InvariantCulture)));
}
