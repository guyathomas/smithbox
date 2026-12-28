using System.IO.Compression;
using StudioCore.Application;

namespace Smithbox.Parity;

/// <summary>Exercise the original project scanner and ZIP writer with no game files or editor window.</summary>
public sealed class CoreProjectRelease : IFixtureGenerator
{
    public string Crate => "ed-project";

    public void Generate(Fixtures fixtures)
    {
        var temp = Directory.CreateTempSubdirectory("smithbox-release-");
        try
        {
            var root = Path.Join(temp.FullName, "Project");
            string[] paths = [
                "project.json", "mod/project.json", "readme.txt", "map/m10.msb.dcx", "map/m10.msb.dcx.json",
                "map/m11.msb.JSON", "map/real.xml", "Script/quest.emevd", "Script/quest.emevd.js", "a/item.fmg.xml",
                "chr/c0000.chrbnd.dcx", "chr/c0000-chrbnd-dcx/model.flver", "chr/c0000-chrbnd-dcx/sub/texture.tpf",
                "one/two.a.b.c", "one/two-a-b-c/sample.bin", "one/two.a.b.c.d", "one/two-a-b-c-d/sample.bin",
                "odd/_witchy-bnd4.xml", "odd/items/a", "other/_yabber-bnd3.xml", "_witchy-bnd3.xml",
                "keep/_witchy-.xml", "keep/_yabber.bnd3.xml", "ds2/weapon.PARAM.csv", "plain.yaml", "nested/.config",
                ".smithbox/Project/Release.json", ".cache/a", ".cache/b", "a.prev", "b.bak", "c.temp", "d.tmp",
                "e.OLD", "F.Backup", "g.partial", "thumbs.db", "desktop.ini", "notes.log", "copy.zip", "copy.rar",
                "copy.7Z", "bin/ignored.bin", "bin/one/ignored.bin", "bin/one/two/IGNORED.BIN", "ignored.bin",
                "mods/temp/a", "temp", "temp2/abc", "notes/file1.md", "notes/deep/file2.md", "notes/file11.md",
                "Test+3!(abc).md", "files/_secret", "files/NPC.xml", "files/NPC", "nested/file.ext", "overlap.ext"
            ];
            string[] patterns = [
                "   # Comment", "", " bin/**/ignored.bin  ", "temp/", "notes/file?.md", "Test+3!(abc).md",
                "files/_*", "**/*.ext", "overlap.*", "*.prev", "nested/.config", "notes/deep/"
            ];
            foreach (var name in paths)
            {
                var path = Path.Join(root, name);
                Directory.CreateDirectory(Path.GetDirectoryName(path)!);
                File.WriteAllText(path, name);
            }
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Testing", ProjectPath = root } };
            var settings = new ProjectReleaseSettings { ArchiveName = "  One.ZIP  ", RootFolder = @" /./pack\..\data/// " };
            var scan = ProjectReleaseBuilder.Scan(root, patterns, default);
            var file = ProjectReleaseBuilder.GetArchiveFileName(project, settings);
            var output = ProjectReleaseBuilder.GetOutputFolder(project, settings);
            var prefix = ProjectReleaseBuilder.GetRootFolder(settings);
            var pathToZip = Path.Join(output, file);
            ProjectReleaseBuilder.WriteZip(scan, pathToZip, prefix, null, default);
            using var zip = ZipFile.OpenRead(pathToZip);
            var entries = scan.Included.Concat(scan.Excluded).Select(e => new {
                e.RelativePath, e.FileCount, e.Size, e.Reason, e.Pattern
            }).ToArray();
            fixtures.Json("release/scan.json", new {
                Paths = paths, Patterns = patterns, Entries = entries, scan.IncludedSize, scan.ExcludedSize,
                scan.ExcludedFileCount, Name = file, Root = prefix, Zip = zip.Entries.Select(e => e.FullName).ToArray()
            });
        }
        finally
        {
            temp.Delete(true);
        }
    }
}
