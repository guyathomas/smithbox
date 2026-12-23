using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using System.Text.RegularExpressions;

namespace Smithbox.Parity.MsbTables;

/// <summary>The C# source of the map formats, by type.</summary>
public sealed class Source
{
    private readonly Dictionary<string, List<TypeDeclarationSyntax>> _types = [];

    public Source(string directory)
    {
        foreach (var path in Directory.EnumerateFiles(directory, "*.cs", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
        {
            var root = CSharpSyntaxTree.ParseText(File.ReadAllText(path)).GetRoot();
            foreach (var type in root.DescendantNodes().OfType<TypeDeclarationSyntax>())
            {
                var name = string.Join("+", type.AncestorsAndSelf().OfType<TypeDeclarationSyntax>().Reverse().Select(t => t.Identifier.Text));
                if (!_types.TryGetValue(name, out var list))
                    _types[name] = list = [];
                list.Add(type);
            }
        }
    }

    private IEnumerable<T> Members<T>(Type type) where T : MemberDeclarationSyntax
    {
        var name = type.FullName.Replace("SoulsFormats.", "").Split('[')[0].Split('`')[0];
        return _types.TryGetValue(name, out var list) ? list.SelectMany(t => t.Members.OfType<T>()) : [];
    }

    public MethodDeclarationSyntax Method(Type type, string name) =>
        Members<MethodDeclarationSyntax>(type).FirstOrDefault(m => m.Identifier.Text == name);

    public IEnumerable<MethodDeclarationSyntax> Methods(Type type) => Members<MethodDeclarationSyntax>(type);

    /// <summary>The constructor that reads the type.</summary>
    public ConstructorDeclarationSyntax Reader(Type type) =>
        Members<ConstructorDeclarationSyntax>(type).FirstOrDefault(c => c.ParameterList.Parameters.Any(p => p.Type?.ToString() == "BinaryReaderEx"));

    /// <summary>A method from the type or the nearest base type that has one, with that type.</summary>
    public (Type, MethodDeclarationSyntax) Inherited(Type type, string name)
    {
        for (; type != null && type != typeof(object); type = type.BaseType)
            if (Method(type, name) is { } method)
                return (type, method);
        return (null, null);
    }

    public static List<StatementSyntax> Statements(BaseMethodDeclarationSyntax method) => method switch
    {
        { Body: { } body } => [.. body.Statements],
        { ExpressionBody: { } body } => [SyntaxFactory.ExpressionStatement(body.Expression)],
        _ => [],
    };

    /// <summary>The summary of a type or property as one line, unless it says nothing.</summary>
    public string Summary(Type type, string property = null)
    {
        var name = type.FullName.Replace("SoulsFormats.", "");
        IEnumerable<Microsoft.CodeAnalysis.SyntaxNode> nodes = property == null
            ? _types.GetValueOrDefault(name) ?? []
            : Members<MemberDeclarationSyntax>(type).Where(m => m is PropertyDeclarationSyntax p && p.Identifier.Text == property);
        foreach (var node in nodes)
        {
            var lines = node.GetLeadingTrivia().ToFullString().Split('\n').Select(l => l.Trim()).Where(l => l.StartsWith("///"));
            var text = string.Join(" ", lines.Select(l => l[3..].Trim()));
            var match = Regex.Match(text, "<summary>(.*?)</summary>");
            if (!match.Success)
                continue;
            text = Regex.Replace(match.Groups[1].Value, "<see(also)? cref=\"([^\"]*)\" ?/>", "$2");
            text = Regex.Replace(text, "<[^>]*>", "").Replace("&lt;", "<").Replace("&gt;", ">").Replace("&amp;", "&");
            text = Regex.Replace(text, @"\s+", " ").Trim();
            if (text.Length > 0 && !Regex.IsMatch(text, @"^(Unknown|Unk|Unsure|TODO|\?+)\b.{0,14}$|^\W*$", RegexOptions.IgnoreCase))
                return text;
        }
        return null;
    }

    /// <summary>The declaration of a property.</summary>
    public string Text(Type type, string property) =>
        Members<PropertyDeclarationSyntax>(type).FirstOrDefault(p => p.Identifier.Text == property)?.ToString() ?? "";

    public bool HasInitializer(Type type, string property) =>
        Members<PropertyDeclarationSyntax>(type).Any(p => p.Identifier.Text == property && p.Initializer != null);
}

public static class SyntaxText
{
    public static string WithoutTriviaText(this Microsoft.CodeAnalysis.SyntaxNode node) => Regex.Replace(node.ToString().Trim(), @"\s+", " ");
}
