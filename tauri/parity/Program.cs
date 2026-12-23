using Smithbox.Parity;

// Smithbox.Parity [generator name...]: writes the fixtures of every generator, or only of those named.
var generators = typeof(IFixtureGenerator).Assembly.GetTypes()
    .Where(t => t is { IsClass: true, IsAbstract: false } && t.IsAssignableTo(typeof(IFixtureGenerator)))
    .Select(t => (IFixtureGenerator)Activator.CreateInstance(t))
    .Where(g => args.Length == 0 || args.Contains(g.GetType().Name))
    .OrderBy(g => g.GetType().Name, StringComparer.Ordinal)
    .ToList();

if (generators.Count == 0)
{
    Console.Error.WriteLine($"No generator named {string.Join(", ", args)}.");
    return 1;
}

foreach (var generator in generators)
{
    var fixtures = new Fixtures(generator.Crate);
    generator.Generate(fixtures);
    Console.WriteLine($"{generator.GetType().Name}: {fixtures.Count} files in {fixtures.Directory}");
}

return 0;
