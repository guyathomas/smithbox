using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using System.Globalization;
using System.Numerics;
using System.Text;

namespace Smithbox.Parity.MapDataFixtures;

/// <summary>
/// The categories of the Map Data window with the types that belong to each, the columns that a type has from the start, and
/// how numbers are written in the cells.
/// </summary>
public sealed class MapData : IFixtureGenerator
{
    public string Crate => "ed-map";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CFG.Current ??= new CFG();
        var types = typeof(MSBE).Assembly.GetTypes().Where(type => type.IsClass && !type.IsAbstract).ToList();
        var categories = new StringBuilder();
        var listed = new SortedDictionary<string, Type>(StringComparer.Ordinal);

        void Add(ProjectType game, string category, string name, Type type)
        {
            // An entry belongs to a category by its type alone, as none of these has others that derive from it
            if (types.Where(type.IsAssignableFrom).ToList() is not [var only] || only != type)
                throw new InvalidDataException($"{type.FullName} has derived types");
            categories.Append($"{game}\t{category}\t{name}\t{type.FullName}\n");
            listed[type.FullName] = type;
        }

        foreach (var (game, bases) in MsbCategories.BaseCategories)
        {
            var below = MsbCategories.SubCategories.GetValueOrDefault(game) ?? new();
            foreach (var (category, type) in bases)
            {
                if (below.GetValueOrDefault(category) is not { Count: > 0 } subs)
                    Add(game, category, "", type);
                else
                    foreach (var (name, sub) in subs)
                        Add(game, category, name, sub);
            }
        }
        fixtures.Bytes("map-data/categories.tsv", Encoding.UTF8.GetBytes(categories.ToString()));

        var columns = new StringBuilder();
        foreach (var (name, type) in listed)
        {
            if (type.GetConstructor(Type.EmptyTypes) == null)
                continue;
            var fields = string.Join(' ', MsbEntryColumns.GetColumns(type, Activator.CreateInstance(type)));
            columns.Append(fields.Length == 0 ? $"{name}\n" : $"{name}\t{fields}\n");
        }
        fixtures.Bytes("map-data/columns.tsv", Encoding.UTF8.GetBytes(columns.ToString()));

        var random = new Random(140);
        var numbers = new List<float> { 0, -0f, 1, -1, 0.0005f, 0.0004f, -0.0004f, 1e9f, 1.5e-7f, 16777216, 123456.789f, float.NaN, float.PositiveInfinity };
        for (var i = 0; i < 400; i++)
            numbers.Add((random.NextSingle() - 0.5f) * MathF.Pow(10, random.Next(-4, 9)));
        var texts = new StringBuilder();
        foreach (var number in numbers)
        {
            var part = new MSBE.Part.Enemy { Position = new Vector3(number, 1, 2.5f) };
            texts.Append($"{BitConverter.SingleToUInt32Bits(number):x8}\t{MsbEntryColumns.GetText(part, "Position")}\n");
        }
        fixtures.Bytes("map-data/numbers.tsv", Encoding.UTF8.GetBytes(texts.ToString()));
    }
}
