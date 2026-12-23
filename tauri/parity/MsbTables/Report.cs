namespace Smithbox.Parity.MsbTables;

/// <summary>What a person has to look at after the tables are written.</summary>
public sealed class Report
{
    private readonly List<string> _lines = [];

    public void Add(Type type, string line)
    {
        line = $"{type.FullName.Replace("SoulsFormats.", "")}: {line}";
        if (!_lines.Contains(line))
            _lines.Add(line);
    }

    public IReadOnlyList<string> Lines => _lines;
}
