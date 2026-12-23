using StudioCore.Application;
using StudioCore.Editors.Common;

namespace Smithbox.Parity.CorePropsFixtures;

/// <summary>What the filter of every list lets through: each search over the same entries, in every mode.</summary>
public sealed class CoreProps : IFixtureGenerator
{
    public string Crate => "sb-core";

    private static readonly (string Text, string Alias, string Secondary, VanillaStatus Status)[] Entries =
    [
        ("m52_55_00_00", "Volcano Manor", "", VanillaStatus.Unchanged),
        ("c1000", "Asylum Demon", "boss", VanillaStatus.Modified),
        ("c1000_9000", "Asylum Demon (copy)", "", VanillaStatus.Added),
        ("C2010", "", "Modified by hand", VanillaStatus.NoVanilla),
        ("  Padded Name  ", " Alias  with  gaps ", "x+y", VanillaStatus.None),
        ("added!", "a|b", "", VanillaStatus.Unchanged),
        ("Größe ÄÖÜ İI", "ФЫВА 竜", "ＦＵＬＬ", VanillaStatus.Added),
        ("", "", "", VanillaStatus.Modified),
        ("wp_a_0100", "Dagger", null, VanillaStatus.Modified),
    ];

    private static readonly string[] Searches =
    [
        "", " ", "\t ", "c1000", "C1000", " c1000 ", "c1000|c2010", "c1000 | c2010", "c1000+copy", "c1000 + copy", "c1000+!c1000_9000",
        "!c1000", "! c1000", "!!c1000", "!", "!!", "! ", "+", "|", "a+", "a|", "|a", "+a", "a++b", "a||b", "!+a", "a+!", "!a+!b", "!a|!b",
        "modified", "added", "MODIFIED", "modified+c1000", "added|modified", "!modified", "!added+c1000", "modified by", "! modified", "modif",
        "asylum", "demon", "asylum demon", "9000", "52", "5255", "!5255", "52_55", "m52", "boss", "x", "x+y", "gaps", "with  gaps", "padded name",
        "größe", "GRÖSSE", "äöü", "İ", "i", "фыва", "ФЫВА", "竜", "ｆｕｌｌ", "dagger|volcano", "wp+!01", "0100", "a", "_", "c1000|!c", "(copy)", ".*",
    ];

    // As the map list does it: 5255 also finds 52_55
    private static string Alternate(string term) => term.Length == 4 && term.All(char.IsAsciiDigit) ? $"{term[..2]}_{term[2..]}" : null;

    public void Generate(Fixtures fixtures)
    {
        System.Globalization.CultureInfo.CurrentCulture = System.Globalization.CultureInfo.InvariantCulture;
        string Row(Func<(string Text, string Alias, string Secondary, VanillaStatus Status), bool> match) =>
            string.Concat(Entries.Select(e => match(e) ? '1' : '0'));

        fixtures.Json("props/filter.json", new
        {
            Entries = Entries.Select(e => new { e.Text, e.Alias, Secondary = e.Secondary ?? "", Status = e.Status.ToString() }),
            Searches = Searches.SelectMany(search => new[] { false, true }.Select(exact => new
            {
                Search = search,
                Exact = exact,
                HasStatus = EditorFilters.HasStatusTerm(search),
                Plain = Row(e => EditorFilters.IsMatch(search, e.Text, exact, e.Alias, false, false, e.Secondary)),
                Split = Row(e => EditorFilters.IsMatch(search, e.Text, exact, e.Alias, true, true, e.Secondary)),
                Status = Row(e => EditorFilters.IsMatch(search, e.Text, exact, () => e.Status, e.Alias, false, false, e.Secondary)),
                Alternate = Row(e => EditorFilters.IsMatch(search, e.Text, exact, e.Alias, true, false, e.Secondary, Alternate)),
            })),
        });
    }
}
