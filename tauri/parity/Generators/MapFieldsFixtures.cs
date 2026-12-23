using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>The properties that the Map Editor finds by reflection in the light files of a map, except the compression.</summary>
public sealed class MapLightFieldsFixtures : IFixtureGenerator
{
    public string Crate => "sb-assets";

    public void Generate(Fixtures fixtures)
    {
        MapFields.Write(fixtures, "btl", new BTL());
        MapFields.Write(fixtures, "btab", new BTAB());
    }
}

/// <summary>The same for the smaller files beside an MSB.</summary>
public sealed class MapFileFieldsFixtures : IFixtureGenerator
{
    public string Crate => "sb-mapfiles";

    public void Generate(Fixtures fixtures)
    {
        // Has no block or list before it is read
        MapFields.Write(fixtures, "aip", AIP.Read((byte[])[.. "FPIA"u8, .. new byte[12]]));
        MapFields.Write(fixtures, "mpw", new MPW());
        MapFields.Write(fixtures, "msld", new MSLD());
        MapFields.Write(fixtures, "fvb", new FVB());
        MapFields.Write(fixtures, "btpb", new BTPB());

        var guid = new Guid(Enumerable.Range(0xA0, 16).Select(b => (byte)b).ToArray());
        fixtures.Json("map_fields/guid.json", guid.ToString());
    }
}

/// <summary>The same for navigation files.</summary>
public sealed class NavFieldsFixtures : IFixtureGenerator
{
    public string Crate => "sb-nav";

    public void Generate(Fixtures fixtures)
    {
        MapFields.Write(fixtures, "nva", new NVA());
        MapFields.Write(fixtures, "nvc", new NVC());
        MapFields.Write(fixtures, "ngp", new NGP());
        MapFields.Write(fixtures, "mcp", new MCP());
        MapFields.Write(fixtures, "mcg", new MCG());

        // An NVM has fields and no properties, so only their names matter
        Type[] nvm = [typeof(NVM), typeof(NVM.Triangle), typeof(NVM.Box), typeof(NVM.Entity)];
        if (nvm.SelectMany(t => t.GetProperties(MapFields.Public)).Any(p => nvm.Contains(p.DeclaringType)))
            throw new InvalidOperationException("NVM has properties now");
        fixtures.Json("map_fields/nvm.json", nvm.ToDictionary(t => t.FullName,
            t => t.GetFields(MapFields.Public).OrderBy(f => f.MetadataToken).Select(f => f.Name)));
    }
}

file static class MapFields
{
    public const BindingFlags Public = BindingFlags.Instance | BindingFlags.Public;

    /// <summary>
    /// Every type of the library that can be reached from this file, and every enum, in alphabetical order, with the values
    /// that a new one has.
    /// </summary>
    public static void Write(Fixtures fixtures, string name, object file)
    {
        var types = new SortedDictionary<string, object>(StringComparer.Ordinal);
        var enums = new SortedDictionary<string, object>(StringComparer.Ordinal);
        // New ones of types without a public constructor that takes nothing, from the objects that have them
        var known = new Dictionary<Type, object> { [file.GetType()] = file };
        var queue = new Queue<Type>([file.GetType()]);

        while (queue.TryDequeue(out var type))
        {
            if (type.IsArray)
                queue.Enqueue(type.GetElementType());
            else if (type.IsGenericType)
                queue.Enqueue(type.GetGenericArguments()[0]);
            else if (type.Assembly != typeof(BTL).Assembly || types.ContainsKey(type.FullName))
                continue;
            else if (type.IsEnum)
                enums[type.FullName] = Enum(type);
            else
            {
                var properties = Properties(type);
                var canCreate = type.GetConstructor(Type.EmptyTypes) != null;
                var made = known.GetValueOrDefault(type) ?? (canCreate ? Activator.CreateInstance(type) : Make(type));

                foreach (var property in properties)
                {
                    if (property.GetValue(made) is { } value)
                        known.TryAdd(value.GetType(), value);
                    queue.Enqueue(property.PropertyType);
                }

                var item = Items(type);
                if (item != null)
                    queue.Enqueue(item);

                types[type.FullName] = new
                {
                    Base = (string)null,
                    Items = item == null ? null : Name(item, null),
                    type.IsAbstract,
                    CanCreate = canCreate,
                    Fields = properties.Select(p => Describe(p, p.GetValue(made)))
                };
            }
        }

        fixtures.Json($"map_fields/{name}.json", new { Types = types, Enums = enums });
    }

    private static object Enum(Type type) => new
    {
        Type = Name(type.GetEnumUnderlyingType(), null),
        Flags = type.IsDefined(typeof(FlagsAttribute)),
        Options = type.GetFields(BindingFlags.Static | BindingFlags.Public)
            .Select(f => new { f.Name, Value = Convert.ToInt64(f.GetRawConstantValue()) })
    };

    private static object Describe(PropertyInfo property, object value)
    {
        // Each new light has another ID
        var isUnique = property.DeclaringType == typeof(BTL.Light) && property.Name.StartsWith("UniqueId");

        return new
        {
            property.Name,
            Type = Name(property.PropertyType, value),
            Set = property.GetSetMethod() != null ? "Public" : property.SetMethod != null ? "Private" : "None",
            IsNull = value == null,
            Default = isUnique ? "(unique)" : Text(value),
            Attributes = property.GetCustomAttributesData().Where(a => a.AttributeType.Assembly == typeof(BTL).Assembly).Select(Attribute)
        };
    }

    /// <summary>With the arguments by the name of the property they set.</summary>
    private static string Attribute(CustomAttributeData attribute)
    {
        if (attribute.NamedArguments.Count > 0)
            throw new NotSupportedException($"Arguments of {attribute}");

        var arguments = attribute.Constructor.GetParameters().Zip(attribute.ConstructorArguments,
            (p, a) => $"{char.ToUpperInvariant(p.Name[0])}{p.Name[1..]} = {a.Value}");
        return $"{attribute.AttributeType.Name.Replace("Attribute", "")}({string.Join(", ", arguments)})";
    }

    /// <summary>From zeros.</summary>
    private static object Make(Type type)
    {
        var constructor = type.GetConstructors(Public)
            .Where(c => c.GetParameters().All(p => p.ParameterType.IsValueType))
            .OrderBy(c => c.GetParameters().Length)
            .First();

        return constructor.Invoke(constructor.GetParameters()
            .Select(p => RuntimeHelpers.GetUninitializedObject(p.ParameterType)).ToArray());
    }

    private static Type Items(Type type)
    {
        for (var parent = type.BaseType; parent != null; parent = parent.BaseType)
        {
            if (parent.IsGenericType && parent.GetGenericTypeDefinition() == typeof(List<>))
                return parent.GetGenericArguments()[0];
        }
        return null;
    }

    private static List<PropertyInfo> Properties(Type type)
    {
        // Not those of SoulsFile (Compression) and List
        return type.GetProperties(Public)
            .Where(p => p.DeclaringType.Assembly == type.Assembly)
            .Where(p => !p.DeclaringType.IsGenericType || p.DeclaringType.GetGenericTypeDefinition() != typeof(SoulsFile<>))
            .Where(p => p.GetIndexParameters().Length == 0)
            .OrderBy(p => p.MetadataToken)
            .ToList();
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
        if (type == typeof(long)) return "long";
        if (type == typeof(float)) return "float";
        if (type == typeof(string)) return "string";
        // Text in Rust
        if (type == typeof(Guid)) return "string";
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
        string or System.Enum => value.ToString(),
        Array { Length: > 0 } v => $"[{string.Join(", ", v.Cast<object>().Select(Text))}]",
        ICollection v when v.GetType().Assembly != typeof(BTL).Assembly => v.Count.ToString(),
        IFormattable v => v.ToString(null, CultureInfo.InvariantCulture),
        _ => null
    };

    private static string Join(params object[] values) =>
        string.Join(", ", values.Select(v => Convert.ToString(v, CultureInfo.InvariantCulture)));
}
