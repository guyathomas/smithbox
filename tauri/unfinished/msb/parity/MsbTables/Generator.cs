using System.Reflection;

namespace Smithbox.Parity.MsbTables;

/// <summary>A type with the steps that read and write it.</summary>
public sealed record TypeLayout(Type Type, List<(string Section, List<Op> Ops)> Sections);

public sealed class Generator
{
    private readonly Source _source;
    private readonly Type _game;
    private readonly Layout _layout;

    public Report Report { get; } = new();
    public List<Hook> Hooks { get; } = [];
    public List<Param> Params { get; } = [];

    public Generator(Source source, Type game)
    {
        _source = source;
        _game = game;
        _layout = new Layout(source, game, Report);
    }

    /// <summary>A param of the file, with the base type of its entries and its kinds in the order they are written.</summary>
    public sealed class Param
    {
        public string Property;
        public Type Type, Entry;
        public List<Kind> Kinds = [];
        public TypeLayout Head;
        /// <summary>Structs that entries have, in the order they are needed.</summary>
        public List<TypeLayout> Structs = [];
    }

    public sealed class Kind
    {
        public string List;
        public Type Type;
        public object New;
        public long Number;
        public TypeLayout Layout;
    }

    public void Run()
    {
        var file = Activator.CreateInstance(_game);
        foreach (var property in _game.GetProperties().Where(p => p.GetMethod.IsPublic && p.DeclaringType == _game).OrderBy(p => p.MetadataToken))
        {
            var entry = Base(property.PropertyType);
            if (entry == null || property.PropertyType.Name == "EmptyParam")
                continue;
            var param = new Param { Property = property.Name, Type = property.PropertyType, Entry = entry };
            Kinds(param, property.GetValue(file));
            Params.Add(param);
        }
        foreach (var param in Params)
            Layouts(param);
    }

    private static Type Base(Type type)
    {
        for (; type != null; type = type.BaseType)
            if (type.IsGenericType && type.Name.StartsWith("Param`"))
                return type.GetGenericArguments()[0];
        return null;
    }

    private void Kinds(Param param, object instance)
    {
        // One of each, to see in which order they come out
        var lists = new Dictionary<Type, string>();
        foreach (var property in param.Type.GetProperties().Where(p => p.PropertyType.IsGenericType && p.PropertyType.GetGenericTypeDefinition() == typeof(List<>)))
        {
            var type = property.PropertyType.GetGenericArguments()[0];
            if (type.IsAbstract || !type.IsAssignableTo(param.Entry))
                continue;
            lists[type] = property.Name;
            if (property.GetValue(instance) == null)
            {
                Report.Add(param.Type, $"a new one has no {property.Name}");
                property.SetValue(instance, Activator.CreateInstance(property.PropertyType));
            }
            ((System.Collections.IList)property.GetValue(instance)).Add(Activator.CreateInstance(type));
        }
        var entries = (System.Collections.IEnumerable)param.Type.GetMethod("GetEntries").Invoke(instance, null);
        foreach (var entry in entries)
        {
            var type = entry.GetType();
            var number = type.GetProperty("Type", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)?.GetValue(entry);
            param.Kinds.Add(new Kind { List = lists[type], Type = type, New = entry, Number = number == null ? 0 : Convert.ToInt64(number) });
            lists.Remove(type);
        }
        foreach (var (type, list) in lists)
            Report.Add(type, $"{list} isn't written by GetEntries");
    }

    private void Layouts(Param param)
    {
        var entry = param.Entry;
        _layout.Kinds = [.. param.Kinds.Select(k => (k.Type.Name, k.Number, k.New))];
        var write = _source.Method(entry, "Write");
        param.Head = new(entry, [("", Merged(entry, Names.Snake(entry.Name), _layout.Body(entry, _source.Reader(entry), false), _layout.Body(entry, write, true)))]);
        foreach (var kind in param.Kinds)
        {
            var sections = new List<(string, List<Op>)>();
            foreach (var op in Flat(param.Head.Sections[0].Ops).Where(op => op.Is("section")))
            {
                var name = op.Text[8..^1];
                var method = Section(kind.Type, name, "Read");
                var writer = Section(kind.Type, name, "Write");
                if (method.Item2 == null && writer.Item2 == null)
                    continue;
                var ops = Merged(kind.Type, $"{Names.Snake(kind.Type.Name)}_{name}",
                    method.Item2 == null ? [] : _layout.Body(method.Item1, method.Item2, false),
                    writer.Item2 == null ? [] : _layout.Body(writer.Item1, writer.Item2, true));
                sections.Add((name, ops));
            }
            kind.Layout = new(kind.Type, sections);
        }
    }

    /// <summary>The method of a section that does something, not one that throws.</summary>
    private (Type, Microsoft.CodeAnalysis.CSharp.Syntax.MethodDeclarationSyntax) Section(Type type, string name, string prefix)
    {
        for (; type != null && type != typeof(object); type = type.BaseType)
            foreach (var method in _source.Methods(type))
                if (method.Identifier.Text.StartsWith(prefix) && Names.Snake(method.Identifier.Text[prefix.Length..]) == name)
                    return method.Body == null && (method.ExpressionBody == null || method.ExpressionBody.ToString().Contains("throw")) ? (type, null) : (type, method);
        return (null, null);
    }

    public static IEnumerable<Op> Flat(IEnumerable<Op> ops) => ops.SelectMany(op => op.Body == null ? [op] : Flat(op.Body).Prepend(op));

    private List<Op> Merged(Type type, string place, List<Op> read, List<Op> write) =>
        new Merge(place, type.FullName, Hooks, line => Report.Add(type, line)).Run(read, write);

    public void Write(string directory) { }
}
