using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.RegularExpressions;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>
/// Makes maps of any game by reflection: every kind of entry, with a different value in every property that the C# can
/// write and read back. Says on the console which properties can't have one.
/// </summary>
public sealed class MsbFixtures<T> where T : SoulsFile<T>, new()
{
    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    /// <summary>A list of entries of one kind, in a param or, with no <c>InParam</c>, instead of one.</summary>
    public sealed record Kind(PropertyInfo Param, PropertyInfo InParam, Type Entry)
    {
        public string List => (InParam ?? Param).Name;

        public object In(object msb) => InParam == null ? Param.GetValue(msb) : InParam.GetValue(Param.GetValue(msb));

        public override string ToString() => $"{Param.Name}.{List}";
    }

    /// <summary>Whether text can be anything, or only ASCII.</summary>
    public bool Unicode { get; init; } = true;

    /// <summary>Whether a region can be made of others. The older games refuse that.</summary>
    public bool CompositeShapes { get; init; } = true;

    /// <summary>Makes an empty map with the version and flags to try values with.</summary>
    public Func<T> New { get; init; } = () => new T();

    /// <summary>Completes a new entry that can't be written as it is, such as one with an array that is null.</summary>
    public Action<object> Complete { get; init; } = _ => { };

    /// <summary>Leaves a property as it is in a new entry.</summary>
    public Func<PropertyInfo, bool> Skip { get; init; } = _ => false;

    public List<Kind> Kinds { get; }

    /// <summary>The kinds that the map doesn't write: a new list of them is null, or GetEntries leaves it out.</summary>
    public List<Kind> Missing { get; } = [];

    private readonly HashSet<string> _notes = [];
    private readonly Dictionary<MemberInfo, string> _targets = [];
    private int _next;
    private int _shape;
    private bool _shift;

    public MsbFixtures()
    {
        Kinds = [];
        var msb = new T();
        foreach (var param in Properties(typeof(T)))
        {
            if (Items(param.PropertyType) is { } item && item.DeclaringType == typeof(T))
            {
                Kinds.Add(new(param, null, item));
                continue;
            }
            foreach (var list in param.PropertyType.GetProperties(BindingFlags.Instance | BindingFlags.Public).OrderBy(p => p.MetadataToken))
            {
                if (Items(list.PropertyType) is not { } type || !type.IsAssignableTo(typeof(IMsbEntry)))
                    continue;
                var kind = new Kind(param, list, type);
                (IsWritten(kind) ? Kinds : Missing).Add(kind);
            }
        }
        foreach (var kind in Missing)
            Note($"{kind} isn't written");
    }

    private static Type Items(Type type) => type.IsGenericType && type.GetGenericTypeDefinition() == typeof(List<>) ? type.GetGenericArguments()[0] : null;

    private static bool IsWritten(Kind kind)
    {
        var msb = new T();
        var param = kind.Param.GetValue(msb);
        if (kind.In(msb) is not IList list || param.GetType().GetMethod("GetEntries") is not { } entries)
            return kind.In(msb) != null;
        list.Add(Activator.CreateInstance(kind.Entry, true));
        return ((IList)entries.Invoke(param, null)).Count > 0;
    }

    // ---- Maps ----

    public static IList List(T msb, Kind kind) => (IList)kind.In(msb);

    public object Create(Kind kind, string name = null)
    {
        var entry = Activator.CreateInstance(kind.Entry, true);
        Complete(entry);
        if (name != null && entry is IMsbEntry named)
            named.Name = name;
        return entry;
    }

    /// <summary>Two entries of every kind: a new one, and one with a different value in every property. References go to
    /// the second ones, so that no index is 0.</summary>
    public T Full(Func<Kind, bool> kinds = null)
    {
        var msb = Base(kinds);
        foreach (var kind in Kinds.Where(k => kinds?.Invoke(k) != false))
            List(msb, kind)[1] = Filled(kind, kinds);
        Lost(msb);
        return msb;
    }

    /// <summary>Gives the second entry of every kind other values in the private properties, which only the file has.</summary>
    public T Hidden(T msb)
    {
        foreach (var kind in Kinds.Where(k => List(msb, k).Count == 2))
            Hidden(msb, List(msb, kind)[1], kind.ToString());
        return msb;
    }

    private void Hidden(T msb, object target, string path)
    {
        for (var type = target.GetType(); type != typeof(object); type = type.BaseType)
            foreach (var property in type.GetProperties(All | BindingFlags.DeclaredOnly).OrderBy(p => p.MetadataToken))
            {
                if (property.GetIndexParameters().Length > 0 || Regex.IsMatch(property.Name, "^Type|Offset$|Ind(ex|ices)$|List"))
                    continue;
                var value = property.GetValue(target);
                if (property.GetMethod.IsPublic)
                {
                    if (value != null && property.PropertyType is { IsClass: true, IsArray: false, IsGenericType: false } && property.PropertyType != typeof(string))
                        Hidden(msb, value, $"{path}.{property.Name}");
                }
                else if (property.SetMethod != null && (value is Array ? property.PropertyType.GetElementType() : property.PropertyType) is { IsPrimitive: true } item)
                {
                    void Fill(Func<object> next)
                    {
                        if (value is not Array old)
                        {
                            property.SetValue(target, next());
                            return;
                        }
                        var array = Array.CreateInstance(item, old.Length);
                        for (var i = 0; i < array.Length; i++)
                            array.SetValue(next(), i);
                        property.SetValue(target, array);
                    }
                    Fill(() => Scalar(item));
                    if (Problem(msb) is not { } problem)
                        continue;
                    property.SetValue(target, value);
                    Note($"{path}.{property.Name} stays {value}: {problem}");
                }
            }
    }

    /// <summary>Says which properties aren't the same after reading.</summary>
    private void Lost(T msb)
    {
        var read = SoulsFile<T>.Read(msb.Write());
        foreach (var kind in Kinds.Where(k => List(msb, k).Count == 2))
            foreach (var property in Properties(kind.Entry))
                if (Text([], property.GetValue(List(msb, kind)[1])) is var text && text != Text([], property.GetValue(List(read, kind)[1])))
                    Note($"{kind}.{property.Name} is {text}, but {Text([], property.GetValue(List(read, kind)[1]))} when read");
    }

    /// <summary>Two new entries of every kind.</summary>
    public T Base(Func<Kind, bool> kinds = null)
    {
        var msb = New();
        foreach (var kind in Kinds.Where(k => kinds?.Invoke(k) != false))
        {
            List(msb, kind).Add(Create(kind, $"{kind.List} a"));
            List(msb, kind).Add(Create(kind, $"{kind.List} b"));
        }
        return msb;
    }

    /// <summary>An entry with a different value in every property, which can be added to a map with all the others.</summary>
    public object Filled(Kind kind, Func<Kind, bool> kinds = null)
    {
        var msb = Base(kinds);
        var list = List(msb, kind);
        var entry = Create(kind, $"{kind.List} b");
        list[1] = entry;
        if (Problem(msb) is { } broken)
            {
            // Every kind on its own, to find those to complete or leave out
            var alone = Kinds.Where(k => kinds?.Invoke(k) != false).Select(k => (Kind: k, Problem: Problem(Base(other => other == k)))).Where(k => k.Problem != null);
            throw new InvalidOperationException($"New entries can't be written: {string.Join("; ", alone.Select(k => $"{k.Kind}: {k.Problem}").DefaultIfEmpty(broken))}");
        }

        var slots = new List<Slot>();
        Slots(slots, entry, kind.ToString(), msb);
        var before = _next;
        foreach (var slot in slots)
            slot.Set(slot.Value());
        if (Problem(msb) == null)
            return entry;

        // Something can't have just any value, so try one after another
        foreach (var slot in slots)
            slot.Set(slot.Original);
        _next = before;
        foreach (var slot in slots)
        {
            string problem = null;
            var set = false;
            for (var attempt = 0; attempt < 12 && !set; attempt++)
            {
                slot.Set(attempt switch
                {
                    > 0 when slot.Small is { } small && attempt <= 3 => small(attempt),
                    _ => slot.Value(),
                });
                var found = Problem(msb);
                problem ??= found;
                set = found == null;
            }
            if (!set)
            {
                slot.Set(slot.Original);
                Note($"{slot.Path} stays {slot.Original ?? "null"}: {problem}");
            }
        }
        return entry;
    }

    /// <summary>Entries with the same names, names that are blank, and names that look like those made unique, with parts
    /// that refer to each.</summary>
    public T Duplicates()
    {
        var msb = New();
        string[] names = ["dup", "", "dup", "DUP", "dup {2}", "", "other {12}x", "{3}", "dup"];
        foreach (var param in Kinds.GroupBy(k => k.Param))
        {
            var kinds = param.Take(2).ToList();
            foreach (var name in names)
                foreach (var kind in kinds)
                    List(msb, kind).Add(Create(kind, name));
        }
        // Names must be unique to refer to a certain one
        msb = SoulsFile<T>.Read(msb.Write());
        var models = Kinds.Where(k => k.Param.Name == "Models").SelectMany(k => List(msb, k).Cast<IMsbEntry>()).ToList();
        var parts = Kinds.Where(k => k.Param.Name == "Parts").SelectMany(k => List(msb, k).Cast<IMsbPart>()).ToList();
        for (var i = 0; i < parts.Count; i++)
            parts[i].ModelName = models[i * 5 % models.Count].Name;
        return msb;
    }

    /// <summary>Sets a property, whatever its access.</summary>
    public static void Set(object target, string property, object value)
    {
        for (var type = target.GetType(); type != null; type = type.BaseType)
        {
            if (type.GetProperty(property, All | BindingFlags.DeclaredOnly) is { } found && found.GetSetMethod(true) != null)
            {
                found.SetValue(target, value);
                return;
            }
        }
        throw new ArgumentException($"{target.GetType()} has no {property}");
    }

    /// <summary>What keeps a map from being written and read to the same.</summary>
    public string Problem(T msb)
    {
        try
        {
            var bytes = msb.Write();
            return SoulsFile<T>.Read(bytes).Write().AsSpan().SequenceEqual(bytes) ? null : "reading and writing changes it";
        }
        catch (Exception exception)
        {
            return exception.InnerException?.Message ?? exception.Message;
        }
    }

    // ---- Values ----

    private sealed class Slot
    {
        public string Path;
        public object Original;
        public Action<object> Set;
        public Func<object> Value;

        /// <summary>A value for something that can't have any large one.</summary>
        public Func<int, object> Small;
    }

    /// <summary>The properties that hold something, so not those that are worked out from others.</summary>
    private static IEnumerable<PropertyInfo> Properties(Type type) => type.GetProperties(BindingFlags.Instance | BindingFlags.Public)
        .Where(p => p.GetIndexParameters().Length == 0 && (p.GetSetMethod(true) != null || p.DeclaringType.GetField($"<{p.Name}>k__BackingField", All) != null))
        .OrderBy(p => p.MetadataToken);

    private void Slots(List<Slot> slots, object target, string path, T msb)
    {
        foreach (var property in Properties(target.GetType()))
        {
            if (Skip(property) || (target is IMsbEntry && property.Name == "Name"))
                continue;
            // A property that hides or overrides one can only have the other's setter
            var value = property.GetValue(target);
            var here = $"{path}.{property.Name}";
            if (value is Array array)
            {
                for (var i = 0; i < array.Length; i++)
                {
                    var index = i;
                    Slots(slots, property, array.GetType().GetElementType(), array.GetValue(i), v => array.SetValue(v, index), $"{here}[{i}]", msb);
                }
            }
            else if (property.GetSetMethod(true) != null || value is not (null or string or ValueType or IList))
                Slots(slots, property, property.PropertyType, value, v => property.SetValue(target, v), here, msb);
        }
    }

    private void Slots(List<Slot> slots, MemberInfo member, Type type, object value, Action<object> set, string path, T msb)
    {
        if (type == typeof(string))
        {
            if (!_targets.ContainsKey(member))
            {
                set("zz missing");
                _targets[member] = Problem(msb) == null ? "" : Target(member, set, msb);
                set(value);
                if (_targets[member] == null)
                    Note($"{path} accepts no name");
            }
            var target = _targets[member];
            if (target == null)
                return;
            slots.Add(new() { Path = path, Original = value, Set = set, Value = () => target != "" && path.EndsWith(']') && (path[^2] - '0') % 3 == 1 ? value : target == "" ? $"text {++_next}{(Unicode ? " ä火" : "")}" : target });
        }
        else if (type == typeof(MSB.Shape))
        {
            slots.Add(new() { Path = path, Original = value, Set = set, Value = () => Shape(msb) });
        }
        else if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(List<>))
        {
            slots.Add(new() { Path = path, Original = value, Set = set, Value = () =>
            {
                var list = (IList)Activator.CreateInstance(type);
                for (var i = 0; i < 3; i++)
                    list.Add(Scalar(type.GetGenericArguments()[0]) ?? Item(type.GetGenericArguments()[0]));
                return list;
            } });
        }
        else if (type.IsClass)
        {
            if (value == null)
                Note($"{path} is null, so it is left out");
            else
                Slots(slots, value, path, msb);
        }
        else if (Scalar(type) == null)
            Note($"{path} has a type that isn't known: {type}");
        else
        {
            slots.Add(new() { Path = path, Original = value, Set = set, Value = () => Scalar(type), Small = type.IsPrimitive && type != typeof(bool)
                ? n => Convert.ChangeType(n, type) : null });
        }
    }

    /// <summary>An object in a list, with other numbers but the names of a new one.</summary>
    private object Item(Type type)
    {
        var item = Activator.CreateInstance(type);
        foreach (var property in Properties(type).Where(p => p.GetSetMethod(true) != null && Scalar(p.PropertyType) != null))
            property.SetValue(item, Scalar(property.PropertyType));
        return item;
    }

    /// <summary>The name of an entry that a property accepts.</summary>
    private string Target(MemberInfo member, Action<object> set, T msb)
    {
        var expected = member.GetCustomAttributesData().SelectMany(a => a.NamedArguments).Select(a => a.TypedValue.Value).OfType<Type>().FirstOrDefault();
        // The last of the param shows whether the index counts every kind
        foreach (var kind in Kinds.OrderByDescending(k => expected?.IsAssignableFrom(k.Entry) == true).ThenByDescending(k => Kinds.IndexOf(k)))
        {
            if (List(msb, kind).Count < 2)
                continue;
            set($"{kind.List} b");
            if (Problem(msb) == null)
                return $"{kind.List} b";
        }
        return null;
    }

    private MSB.Shape Shape(T msb)
    {
        var types = typeof(MSB.Shape).GetNestedTypes().Where(t => t.IsAssignableTo(typeof(MSB.Shape)) && (CompositeShapes || t != typeof(MSB.Shape.Composite))).OrderBy(t => t.MetadataToken).ToList();
        var shape = (MSB.Shape)Activator.CreateInstance(types[_shape++ % types.Count]);
        if (shape is MSB.Shape.Composite composite)
        {
            var regions = Kinds.Where(k => k.Param.Name is "Regions").ToList();
            for (var i = 1; i < composite.Children.Length; i += 2)
            {
                composite.Children[i].RegionName = List(msb, regions[i % regions.Count]).Count < 2 ? null : $"{regions[i % regions.Count].List} b";
                composite.Children[i].unkShapeSubtractType = ++_next;
            }
            return shape;
        }
        foreach (var property in Properties(shape.GetType()))
            property.SetValue(shape, Scalar(property.PropertyType));
        return shape;
    }

    private object Scalar(Type type)
    {
        var n = ++_next;
        if (type.IsEnum)
        {
            var values = Enum.GetValues(type);
            return values.GetValue(n % values.Length);
        }
        // The large and negative ones show whether the sign is right
        _shift = !_shift;
        var high = _shift;
        return type.Name switch
        {
            "Boolean" => true,
            "SByte" => (sbyte)(high ? -1 - n % 128 : 1 + n % 126),
            "Byte" => (byte)(high ? 128 + n % 127 : 1 + n % 126),
            "Int16" => (short)(high ? -1 - n : n),
            "UInt16" => (ushort)(high ? 65000 - n : n),
            "Int32" => high ? -100000 - n : 70000 + n,
            "UInt32" => high ? 4000000000 - (uint)n : (uint)n + 70000,
            "Int64" => high ? -5000000000 - n : 5000000000 + n,
            "UInt64" => high ? ulong.MaxValue - (ulong)n : 5000000000 + (ulong)n,
            "Single" => n + 0.25f,
            "Double" => n + 0.25,
            "Vector2" => new Vector2(n + 0.5f, -n),
            "Vector3" => new Vector3(n + 0.5f, -n, n + 0.75f),
            "Vector4" => new Vector4(n + 0.5f, -n, n + 0.75f, 0.1f * n),
            "Color" => Color.FromArgb(n % 256, (n + 1) % 256, (n + 2) % 256, (n + 3) % 256),
            _ => null,
        };
    }

    private void Note(string text)
    {
        if (_notes.Add(text))
            Console.WriteLine(text);
    }

    // ---- Files ----

    /// <summary>Writes a map as the C# writes it, and what the C# then reads from it.</summary>
    public void Write(Fixtures fixtures, string name, T msb, bool rewrites = true)
    {
        var bytes = msb.Write();
        var read = SoulsFile<T>.Read(bytes);
        if (rewrites && !read.Write().AsSpan().SequenceEqual(bytes))
            throw new InvalidDataException($"The C# doesn't write {name} the way it was");
        fixtures.Bytes(name + ".msb", bytes);

        var types = new List<Type>();
        var text = new StringBuilder();
        var separator = "";
        foreach (var param in Properties(typeof(T)).Where(p => Version(p.GetValue(read)) is int || Kinds.Any(k => k.Param == p)))
        {
            text.Append($"{separator}\n{{\"name\": {Quote(param.Name)}, \"version\": {Version(param.GetValue(read))}, \"lists\": {{");
            separator = "";
            foreach (var kind in Kinds.Concat(Missing).Where(k => k.Param == param))
            {
                if (List(read, kind) is not { Count: > 0 } list)
                    continue;
                text.Append($"{separator}\n{Quote(kind.List)}: [\n{string.Join(",\n", list.Cast<object>().Select(e => Text(types, e)))}]");
                separator = ",";
            }
            text.Append("}}");
            separator = ",";
        }
        Write(fixtures, name, types, $"\"params\": [{text}]");
    }

    /// <summary>
    /// Writes what becomes of maps after a change, as <c>folder/damaged.txt</c>: a hash of what the C# writes after reading
    /// them, if it can. Damage it doesn't notice has to do the same in Rust.
    /// </summary>
    public static void WriteDamaged(Fixtures fixtures, string folder, int times, params string[] names) => WriteDamaged(fixtures, folder, times, names, []);

    /// <summary>Also makes certain changes to the first map: a value somewhere from the start of an entry with a name, or
    /// from where the offset there leads to.</summary>
    public static void WriteDamaged(Fixtures fixtures, string folder, int times, string[] names, (string Entry, int? Offset, int At, byte[] Value)[] changes)
    {
        // A list gets the capacity that a damaged count says. Running out of memory counts as unreadable
        AppContext.SetData("GCHeapHardLimit", 1UL << 30);
        GC.RefreshMemoryLimit();
        var random = new Random(times);
        var text = new StringBuilder();
        foreach (var name in names)
        {
            var bytes = File.ReadAllBytes(Path.Join(fixtures.Directory, folder, name + ".msb"));
            text.Append($">{folder}/{name}\n");
            for (var i = 0; i < times; i++)
            {
                var position = random.Next(bytes.Length / 4) * 4;
                var damaged = bytes.ToArray();
                // Mostly small changes, which can lead to another map that is fine
                var change = random.Next(8) switch
                {
                    0 => [0xFF, 0xFF, 0xFF, 0xFF],
                    1 => BitConverter.GetBytes(0),
                    2 => BitConverter.GetBytes(random.Next(0x100)),
                    3 => BitConverter.GetBytes(BitConverter.ToInt32(bytes, position) + random.Next(-3, 4)),
                    4 => bytes.AsSpan(random.Next(bytes.Length / 4) * 4, 4).ToArray(),
                    _ => new[] { (byte)random.Next(0x100) },
                };
                var cut = i % 16 == 15;
                if (cut)
                    damaged = damaged[..position];
                else
                    change.CopyTo(damaged, position);
                BinaryReaderEx.IgnoreAsserts = i % 5 == 4;
                text.Append($"{position:X} {(cut ? "cut" : Convert.ToHexString(change))} {Outcome(damaged)}{(BinaryReaderEx.IgnoreAsserts ? " lenient" : "")}\n");
                BinaryReaderEx.IgnoreAsserts = false;
            }
            foreach (var (entry, offset, at, value) in name == names[0] ? changes : [])
            {
                var start = Start(bytes, entry);
                var position = start + at + (offset is { } o ? (int)BitConverter.ToInt64(bytes, start + o) : 0);
                var damaged = bytes.ToArray();
                value.CopyTo(damaged, position);
                foreach (var lenient in new[] { false, true })
                {
                    BinaryReaderEx.IgnoreAsserts = lenient;
                    text.Append($"{position:X} {Convert.ToHexString(value)} {Outcome(damaged)}{(lenient ? " lenient" : "")}\n");
                    BinaryReaderEx.IgnoreAsserts = false;
                }
            }
        }
        fixtures.Bytes($"{folder}/damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    /// <summary>Where the last entry with a name starts: its first value is the distance to that.</summary>
    private static int Start(byte[] bytes, string name)
    {
        var text = Encoding.Unicode.GetBytes(name + "\0");
        for (var at = bytes.AsSpan().LastIndexOf(text); at >= 0; at = bytes.AsSpan(0, at).LastIndexOf(text))
            for (var start = at - 8; start >= 0 && start > at - 0x200; start -= 4)
                if (BitConverter.ToInt64(bytes, start) == at - start)
                    return start;
        throw new ArgumentException($"No entry has the name {name}");
    }

    /// <summary>A hash of what a map becomes when read and written, or why it can't be.</summary>
    public static string Outcome(byte[] bytes)
    {
        T map;
        try
        {
            map = SoulsFile<T>.Read(bytes);
        }
        catch (Exception)
        {
            return "unreadable";
        }
        try
        {
            return map.Write().Aggregate(2166136261, (hash, b) => (hash ^ b) * 16777619).ToString("X8");
        }
        catch (Exception)
        {
            return "unwritable";
        }
    }

    /// <summary>Writes the values of new entries of every kind.</summary>
    public void WriteNew(Fixtures fixtures, string name)
    {
        var types = new List<Type>();
        var entries = Kinds.Concat(Missing).Select(k => $"{Quote($"{k.Param.Name}.{k.List}")}: {Text(types, Activator.CreateInstance(k.Entry, true))}");
        Write(fixtures, name, types, $"\"new\": {{\n{string.Join(",\n", entries.ToList())}}}");
    }

    private static object Version(object param)
    {
        if (param == null)
            return "null";
        for (var type = param.GetType(); type != null; type = type.BaseType)
            if (type.GetProperty("Version", All | BindingFlags.DeclaredOnly) is { } version)
                return version.GetValue(param);
        return "null";
    }

    // The names of the properties are only once in the file, because they are far longer than the values
    private static void Write(Fixtures fixtures, string name, List<Type> types, string rest)
    {
        var texts = types.Select(t => $"[{string.Join(", ", Properties(t).Select(p => p.Name).Prepend(t.FullName).Select(Quote))}]");
        fixtures.Bytes(name + ".json", new UTF8Encoding(false).GetBytes($"{{\"types\": [\n{string.Join(",\n", texts)}],\n{rest}}}\n"));
    }

    private static string Quote(string text) => JsonSerializer.Serialize(text, new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });

    /// <summary>A value; an object as a list of the number of its type and its values.</summary>
    private static string Text(List<Type> types, object value)
    {
        switch (value)
        {
            case null:
                return "null";
            case string text:
                return Quote(text);
            case bool flag:
                return flag ? "true" : "false";
            case Enum number:
                return Convert.ToInt64(number).ToString();
            case float number:
                return float.IsFinite(number) ? number.ToString("R", CultureInfo.InvariantCulture) : Quote(number.ToString(CultureInfo.InvariantCulture));
            case double number:
                return number.ToString("R", CultureInfo.InvariantCulture);
            case Vector2 v:
                return $"[{Text(types, v.X)},{Text(types, v.Y)}]";
            case Vector3 v:
                return $"[{Text(types, v.X)},{Text(types, v.Y)},{Text(types, v.Z)}]";
            case Vector4 v:
                return $"[{Text(types, v.X)},{Text(types, v.Y)},{Text(types, v.Z)},{Text(types, v.W)}]";
            case Color c:
                return $"[{c.R},{c.G},{c.B},{c.A}]";
            case IEnumerable list:
                return $"[{string.Join(",", list.Cast<object>().Select(v => Text(types, v)))}]";
            case IConvertible number:
                return number.ToString(CultureInfo.InvariantCulture);
        }
        var type = value.GetType();
        if (!types.Contains(type))
            types.Add(type);
        return $"[{string.Join(",", Properties(type).Select(p => Text(types, p.GetValue(value))).Prepend(types.IndexOf(type).ToString()))}]";
    }
}
