using Andre.Formats;
using Protobuf = Google.Protobuf;
using Wire = SoapstoneLib.Proto.Internal;
using ModelContextProtocol.Server;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Editors.ProjectileEditor;
using StudioCore.Editors.TextEditor;
using StudioCore.Logger;
using StudioCore.Utilities;
using StudioCore.Utilities.MCP;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.CoreMcpHostFixtures;

/// <summary>
/// The C# program's MCP server, running, with a small project of Sekiro: what it answers to clients of each protocol
/// version, the tools, prompts and resources it offers, and the result of each tool that core-mcp-host has.
/// </summary>
public sealed class CoreMcpHost : IFixtureGenerator
{
    public string Crate => "sb-servers";

    private const string GameParam = "param/gameparam/gameparam.parambnd.dcx";
    private static readonly string[] Params = ["AtkParam_Npc", "AtkParam_Pc", "BehaviorParam", "Bullet"];

    public void Generate(Fixtures fixtures) => Generate(fixtures, false);

    internal void Generate(Fixtures fixtures, bool dataOnly, bool soapstoneOnly = false)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(CoreMcpHost).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The paramdefs are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current = new CFG();
        KeepSettings();
        StudioCore.Smithbox.SbLoggerFactory = new Microsoft.Extensions.Logging.LoggerFactory([new TaskLogsProvider()],
            new Microsoft.Extensions.Logging.LoggerFilterOptions { MinLevel = Microsoft.Extensions.Logging.LogLevel.Debug });

        var instance = RuntimeHelpers.GetUninitializedObject(typeof(StudioCore.Smithbox));
        typeof(StudioCore.Smithbox).GetField("_version").SetValue(instance, "3.0.0");
        StudioCore.Smithbox.Instance = (StudioCore.Smithbox)instance;
        StudioCore.Smithbox.Orchestrator = (ProjectOrchestrator)RuntimeHelpers.GetUninitializedObject(typeof(ProjectOrchestrator));

        var temp = Directory.CreateTempSubdirectory("CoreMcpHost").FullName;
        using var stop = new CancellationTokenSource();
        var frames = new Thread(() =>
        {
            while (!stop.IsCancellationRequested)
            {
                McpMainThread.Drain();
                Thread.Sleep(2);
            }
        });
        frames.Start();
        try
        {
            var files = WriteFiles(temp);
            if (soapstoneOnly)
            {
                var project = Open(temp);
                project.Initialized = true;
                StudioCore.Smithbox.Orchestrator.SelectedProject = project;
                fixtures.Json("soapstone/wire.json", CoreSoapstone.Calls());
                return;
            }
            var client = Start();
            if (dataOnly)
            {
                fixtures.Json("mcp_data/calls.json", new Calls(client.Initialize(), temp).Data());
                return;
            }
            fixtures.Json("mcp_host/files.json", files);
            fixtures.Json("mcp_host/protocol.json", new Protocol(client).Cases());

            var session = client.Initialize();
            fixtures.Json("mcp_host/tools.json", session.Request("tools/list")["result"]);
            fixtures.Json("mcp_host/prompts.json", new
            {
                List = session.Request("prompts/list")["result"],
                Get = new (string, object)[]
                {
                    ("edit_params", new { goal = "make every dagger 20% lighter" }), ("review_changes", null), ("check_project", null),
                    ("place_enemy", new { map = "m10_00_00_00", what = "a c3000" }), ("edit_params", null), ("nothing", null)
                }.Select(c => new { Name = c.Item1, Arguments = c.Item2, Answer = session.Request("prompts/get", new { name = c.Item1, arguments = c.Item2 }) })
            });
            fixtures.Json("mcp_host/resources.json", new
            {
                List = session.Request("resources/list")["result"],
                Templates = session.Request("resources/templates/list")["result"],
                Unknown = session.Request("resources/read", new { uri = "smithbox://nothing" }),
                WithoutProject = session.Request("resources/read", new { uri = "smithbox://timeacts/events" }),
                TemplateWithoutProject = session.Request("resources/read", new { uri = "smithbox://params/Bullet" })
            });
            fixtures.Json("mcp_host/groups.json", McpToolGroups.Groups.Select(g => new
            {
                g.Key,
                g.LocKey,
                Tools = g.Types.SelectMany(t => t.GetMethods(BindingFlags.Public | BindingFlags.Static))
                    .Select(m => m.GetCustomAttribute<McpServerToolAttribute>()?.Name).Where(n => n != null)
            }));
            fixtures.Json("mcp_host/instructions.json", new { McpTools.ServerInstructions });
            fixtures.Json("mcp_host/logs.json", Logs(session));
            fixtures.Json("mcp_host/calls.json", new Calls(session, temp).Steps());
        }
        finally
        {
            CFG.Current.Program.Mcp_Enable_Server = false;
            McpServerHost.ApplySettings();
            for (var i = 0; i < 200 && McpServerHost.IsRunning; i++)
                Thread.Sleep(10);
            stop.Cancel();
            frames.Join();
            Directory.Delete(temp, true);
        }
    }

    /// <summary>The Text Editor's save also writes the settings of the program, which are those of whoever runs this.</summary>
    private static void KeepSettings()
    {
        var untouched = (HashSet<string>)typeof(ConfigFiles).GetField("ProtectedFiles", BindingFlags.NonPublic | BindingFlags.Static).GetValue(null);
        var folder = ProjectUtils.GetConfigurationFolder();
        // The empty name is that of the keys, whose file is unknown without a window
        untouched.UnionWith(["", .. new[] { "Startup", "Configuration", "Interface" }.Select(name => Path.Combine(folder, $"{name}.json"))]);
    }

    private static Client Start()
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        CFG.Current.Program.Mcp_Port = port;
        CFG.Current.Program.Mcp_Enable_Server = true;
        McpServerHost.ApplySettings();
        for (var i = 0; i < 500 && !McpServerHost.IsRunning; i++)
            Thread.Sleep(10);
        if (!McpServerHost.IsRunning)
            throw new Exception(McpServerHost.LastError ?? "the server didn't start");
        return new Client(new Uri(McpServerHost.Url));
    }

    #region Files
    private static Dictionary<string, string> WriteFiles(string temp)
    {
        var files = new Dictionary<string, byte[]>
        {
            [$"game/{GameParam}"] = BuildParams(false),
            [$"project/{GameParam}"] = BuildParams(true),
            ["game/msg/engus/item.msgbnd.dcx"] = Items(false),
            ["project/msg/engus/item.msgbnd.dcx"] = Items(true),
            ["game/msg/engus/menu.msgbnd.dcx"] = Texts(("Menu.fmg", 200, Fmg((1, "Start")))),
            ["project/msg/engus/own.msgbnd.dcx"] = Texts(("Own.fmg", 1, Fmg((1, "Own")))),
            ["game/msg/frafr/item.msgbnd.dcx"] = Texts(("GoodsName.fmg", 10, Fmg((100, "épée"), (200, "bouclier")))),
            ["project/msg/frafr/item.msgbnd.dcx"] = Texts(("GoodsName.fmg", 10, Fmg((100, "épée"), (200, "autre bouclier")))),
            ["game/chr/c3000.chrbnd.dcx"] = Character(3000, "game"),
            ["project/chr/c3000.chrbnd.dcx"] = Character(3000, "project"),
            ["game/chr/c3010.chrbnd.dcx"] = Character(3010, "game"),
            ["project/chr/c9990.chrbnd.dcx"] = Character(9990, "project"),
            ["game/chr/c3010.anibnd"] = new BND3 { Version = "07D7R6", Files = [new(Binder.FileFlags.Flag1, 1, "a.hkx", new byte[] { 1, 2, 3 }), new(Binder.FileFlags.Flag1, 2, null, new byte[] { 4 })] }.Write(),
            ["game/chr/broken.chrbnd"] = [.. "BND4"u8, 1, 2, 3],
            ["game/chr/c3020.tpf"] = Textures("c3020").Write(),
            ["game/script/test.lua"] = Encoding.UTF8.GetBytes("function Test()\r\n  return \"ä\"\r\nend\r\n"),
            ["project/script/test.lua"] = Encoding.UTF8.GetBytes("function Test()\r\n  return \"ä\"\r\nend\r\n"),
            ["game/script/bom8.txt"] = [0xEF, 0xBB, 0xBF, .. "eight"u8],
            ["game/script/bom16.txt"] = [0xFF, 0xFE, .. Encoding.Unicode.GetBytes("sixteen é")],
            ["game/script/bad.txt"] = [0x41, 0xFF, 0xFE, 0xC3, 0x28, 0xE2, 0x82, 0x42],
            ["game/other/numbers.bin"] = Enumerable.Range(0, 5000).Select(i => (byte)(i * 7)).ToArray(),
            ["game/other/empty.bin"] = [],
            ["project/.smithbox/Assets/Aliases/Characters.json"] = Encoding.UTF8.GetBytes("""
                [{"ID":"c9990","Name":"Test Knight","Description":"Made up","Tags":["test","knight"]},
                 {"ID":"c9991","Name":"Test Dog","Description":"","Tags":[]}]
                """)
        };
        var pair = new BXF4 { Version = "14A3K14I", Files = [new(Binder.FileFlags.Flag1, 0, "c3000_a.tpf", Textures("c3000_a").Write()), new(Binder.FileFlags.Flag1, 1, "note.txt", "inside"u8.ToArray())] };
        pair.Write(out byte[] header, out byte[] contents);
        files["game/chr/c3000.chrtpfbhd"] = header;
        files["game/chr/c3000.chrtpfbdt"] = contents;
        files["game/chr/alone.chrtpfbhd"] = header;

        foreach (var (name, bytes) in files)
        {
            var path = Path.Join(temp, name);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllBytes(path, bytes);
        }
        return files.ToDictionary(f => f.Key, f => Convert.ToBase64String(f.Value));
    }

    /// <summary>`Twice.fmg` has several texts for one ID, and the game has no `Extra.fmg`.</summary>
    private static byte[] Items(bool isProject)
    {
        var start = string.Concat(Enumerable.Repeat("0123456789", 15)) + "💠名";
        var names = isProject
            ? Fmg((100, "Better sword"), (101, "a text now"), (102, null), (200, "Shield\nof two lines"), (400, start + "changed"), (900, "Added"), (901, ""))
            : Fmg((100, "Sword"), (101, null), (102, ""), (200, "Shield\nof two lines"), (300, "Only in the game"), (301, null), (400, start + "of the game"));
        var twice = isProject
            ? Fmg((500, "first"), (500, "changed"), (600, "changed"), (600, "last"), (700, "alone"))
            : Fmg((500, "first"), (500, "second"), (600, "first"), (600, "last"), (700, "alone"));
        var files = new List<(string, int, FMG)> { ("GoodsName.fmg", 10, names), ("GoodsInfo.fmg", 20, Fmg((100, "About it"))), ("Twice.fmg", 30, twice) };
        if (isProject)
            files.Add(("Extra.fmg", 40, Fmg((1, "new"))));
        return Texts([.. files]);
    }

    private static FMG Fmg(params (int Id, string Text)[] entries)
    {
        var fmg = new FMG(FMG.FMGVersion.DarkSouls3);
        fmg.Entries.AddRange(entries.Select(e => new FMG.Entry(fmg, e.Id, e.Text)));
        return fmg;
    }

    private static byte[] Texts(params (string Name, int Id, FMG Fmg)[] fmgs) => new BND4
    {
        Files = fmgs.Select(f => new BinderFile(Binder.FileFlags.Flag1, f.Id, $"N:/GAME/data/msg/{f.Name}", f.Fmg.Write())).ToList(), Version = "13010000"
    }.Write(DCXType.DCX_DFLT_10000_44_9);

    private static TPF Textures(string name) => new() { Textures = [new(name, 0, 0, Dds(), TPF.TPFPlatform.PC)] };

    /// <summary>A texture of 4x4, one colour.</summary>
    private static byte[] Dds()
    {
        var dds = new byte[128 + 8];
        "DDS "u8.CopyTo(dds);
        foreach (var (at, value) in new[] { (4, 124), (8, 0x1007), (12, 4), (16, 4), (20, 8), (28, 1), (76, 32), (80, 4), (84, 0x31545844), (108, 0x1000) })
            BitConverter.TryWriteBytes(dds.AsSpan(at), value);
        return dds;
    }

    private static byte[] Character(int id, string from)
    {
        var inner = new BND4 { Version = "13010000", Files = [new(Binder.FileFlags.Flag1, 0, "deep.txt", Encoding.UTF8.GetBytes($"deep in {from}")), new(Binder.FileFlags.Flag1, 1, "skeleton.hkx", new byte[] { 9, 8, 7 })] };
        var files = new List<BinderFile>
        {
            new(Binder.FileFlags.Flag1, 200, $"N:\\NTC\\data\\INTERROOT_win64\\chr\\c{id}\\c{id}.flver", new byte[40]),
            new(Binder.FileFlags.Flag1, 100, $"c{id}.tpf", Textures($"c{id}").Write()),
            new(Binder.FileFlags.Flag1, 300, "inner.hkxbnd.dcx", inner.Write(DCXType.DCX_DFLT_10000_44_9))
        };
        return new BND4 { Files = files, Version = "13010000" }.Write(DCXType.DCX_DFLT_10000_44_9);
    }

    private static byte[] BuildParams(bool isProject)
    {
        var defs = Path.Join("Assets", "PARAM", "SDT", "Defs");
        var files = Params.Select((name, index) => new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}.param",
            Table(name, PARAMDEF.XmlDeserialize(Path.Join(defs, name switch { "BehaviorParam" => "BehaviorParam.xml", "Bullet" => "BulletParam.xml", _ => "AtkParam.xml" }), true), isProject).Write())).ToList();
        return new BND4 { Files = files, Version = "13010000" }.Write(DCXType.DCX_DFLT_10000_44_9);
    }

    private static Param Table(string name, PARAMDEF def, bool isProject)
    {
        var param = new Param(def, false, ulong.MaxValue)
        {
            Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
            Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = 203
        };
        int[] ids = isProject ? [0, 100, 100, 100, 101, 200, 300, 450, 2147483000] : [0, 100, 100, 101, 200, 300, 301, 2147483000];
        foreach (var id in ids)
        {
            var occurrence = param.Rows.Count(r => r.ID == id);
            var row = new Param.Row(id, id == 200 ? null : id == 300 && isProject ? "Renamed" : $"{name} {id} {occurrence}", param);
            foreach (var cell in row.Cells)
            {
                double? value = cell.Def.InternalName switch
                {
                    "refType" => id % 3,
                    "refId" or "atkId_Bullet" or "HitBulletID" => id is 200 ? -1 : id == 101 && isProject ? 300 : 100,
                    "intervalCreateBulletId" => id == 300 ? 101 : -1,
                    "atkPhysCorrection" or "knockbackDist" or "life" or "dist" => isProject && id is 101 or 300 ? 1.25 : null,
                    _ => null
                };
                if (value != null)
                    cell.Value = Convert.ChangeType(value, cell.Value.GetType());
            }
            param.AddRow(row);
        }
        return param;
    }
    #endregion

    /// <summary>An answer as it came over HTTP.</summary>
    private sealed record Reply(int Status, string ContentType, string Session, JsonNode[] Messages, string Text);

    private sealed class Client(Uri uri)
    {
        private readonly HttpClient http = new() { Timeout = TimeSpan.FromSeconds(30) };

        public Reply Send(HttpMethod method, string body, Dictionary<string, string> headers = null, string path = null)
        {
            using var request = new HttpRequestMessage(method, path == null ? uri : new Uri(uri, path));
            headers ??= [];
            if (body != null)
            {
                request.Content = new StringContent(body, Encoding.UTF8);
                request.Content.Headers.ContentType = null;
                request.Content.Headers.TryAddWithoutValidation("Content-Type", headers.GetValueOrDefault("Content-Type", "application/json"));
            }
            request.Headers.TryAddWithoutValidation("Accept", headers.GetValueOrDefault("Accept", "application/json, text/event-stream"));
            foreach (var (name, value) in headers.Where(h => h.Key is not ("Content-Type" or "Accept")))
                request.Headers.TryAddWithoutValidation(name, value);
            using var response = http.Send(request);
            using var reader = new StreamReader(response.Content.ReadAsStream());
            var text = reader.ReadToEnd();
            var type = response.Content.Headers.ContentType?.MediaType;
            var session = response.Headers.TryGetValues("Mcp-Session-Id", out var ids) ? ids.First() : null;
            var messages = type switch
            {
                "text/event-stream" => text.Split('\n').Where(l => l.StartsWith("data: {")).Select(l => JsonNode.Parse(l[6..])).ToArray(),
                "application/json" => [JsonNode.Parse(text)],
                _ => []
            };
            return new((int)response.StatusCode, type, session, messages, messages.Length == 0 ? text : null);
        }

        public Session Initialize()
        {
            var reply = Send(HttpMethod.Post, Message(0, "initialize", InitializeParams("2025-06-18")));
            Send(HttpMethod.Post, """{"jsonrpc":"2.0","method":"notifications/initialized"}""", new() { ["Mcp-Session-Id"] = reply.Session });
            return new(this, reply.Session);
        }

        public static object InitializeParams(string version) => new { protocolVersion = version, capabilities = new { }, clientInfo = new { name = "test", version = "1" } };

        public static string Message(object id, string method, object parameters) => parameters == null
            ? JsonSerializer.Serialize(new { jsonrpc = "2.0", id, method })
            : JsonSerializer.Serialize(new { jsonrpc = "2.0", id, method, @params = parameters });
    }

    private sealed class Session(Client client, string id)
    {
        private int next = 1;

        public JsonObject Request(string method, object parameters = null)
        {
            var reply = client.Send(HttpMethod.Post, Client.Message(next++, method, parameters), new() { ["Mcp-Session-Id"] = id, ["MCP-Protocol-Version"] = "2025-06-18" });
            var answer = reply.Messages.LastOrDefault()?.AsObject() ?? throw new Exception($"{method}: {reply.Status} {reply.Text}");
            answer.Remove("id");
            answer.Remove("jsonrpc");
            return answer;
        }
    }

    /// <summary>What get_recent_logs gives for a few messages. The numbers count from the first of them.</summary>
    private static object Logs(Session session)
    {
        JsonObject Read(object arguments) => session.Request("tools/call", new { name = "get_recent_logs", arguments });
        JsonNode Value(JsonObject answer) => JsonNode.Parse(answer["result"]["content"][0]["text"].GetValue<string>());

        Thread.Sleep(50);
        var before = Value(Read(new { limit = 1 }))["next"].GetValue<long>();
        StudioCore.Smithbox.Log(typeof(CoreMcpHost), "First \"message\"", Microsoft.Extensions.Logging.LogLevel.Debug);
        StudioCore.Smithbox.Log(typeof(CoreMcpHost), "Second message");
        StudioCore.Smithbox.LogWarning(typeof(CoreMcpHost), "Third message");
        StudioCore.Smithbox.LogError(typeof(CoreMcpHost), "Fourth message", new InvalidOperationException("the reason"));
        Thread.Sleep(50);

        var cases = new List<object>();
        foreach (var (arguments, since) in new (Dictionary<string, object>, int)[]
        {
            (new(), 0), (new() { ["minLevel"] = "debug" }, 0), (new() { ["minLevel"] = " TRACE " }, 0), (new() { ["minLevel"] = "info" }, 0), (new() { ["minLevel"] = "" }, 0),
            (new() { ["minLevel"] = null }, 0), (new() { ["minLevel"] = "warn" }, 0), (new() { ["minLevel"] = "Warning" }, 0), (new() { ["minLevel"] = "error" }, 0),
            (new() { ["minLevel"] = "critical" }, 0), (new() { ["minLevel"] = "loud" }, 0), (new() { ["minLevel"] = "debug", ["limit"] = 2 }, 0), (new() { ["limit"] = 0 }, 0), (new() { ["limit"] = 1000 }, 0),
            (new(), 2), (new(), 4), (new(), 1000), (new() { ["category"] = "MCPHOST" }, 0), (new() { ["category"] = "nothing" }, 0), (new() { ["category"] = " " }, 0)
        })
        {
            arguments["since"] = before + since;
            var answer = Read(arguments);
            arguments["since"] = since;
            JsonNode value = null;
            if (answer["result"]["isError"]?.GetValue<bool>() != true)
            {
                value = Value(answer);
                value["next"] = value["next"].GetValue<long>() - before;
                foreach (var message in value["messages"].AsArray())
                {
                    message["seq"] = message["seq"].GetValue<long>() - before;
                    message["time"] = "";
                }
                answer["result"]["content"][0]["text"] = "";
            }
            cases.Add(new { Arguments = arguments, Answer = answer, Value = value });
        }
        return cases;
    }

    /// <summary>What clients see that do something unusual, or speak another version of the protocol.</summary>
    private sealed class Protocol(Client client)
    {
        private readonly List<object> cases = [];

        public object[] Cases()
        {
            foreach (var version in new[] { "2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25", "2026-07-28", "2099-01-01", "1.0" })
                Post($"initialize {version}", Client.Message(1, "initialize", Client.InitializeParams(version)));
            var session = client.Send(HttpMethod.Post, Client.Message(1, "initialize", Client.InitializeParams("2025-06-18"))).Session;
            Dictionary<string, string> In(string version = "2025-06-18") => new() { ["Mcp-Session-Id"] = session, ["MCP-Protocol-Version"] = version };
            Post("initialized", """{"jsonrpc":"2.0","method":"notifications/initialized"}""", In());
            Post("ping", Client.Message(2, "ping", null), In());
            Post("text id", Client.Message("abc", "ping", null), In());
            Post("unknown method", Client.Message(3, "foo/bar", new { }), In());
            Post("no version header", Client.Message(4, "ping", null), new() { ["Mcp-Session-Id"] = session });
            Post("other version header", Client.Message(4, "ping", null), In("2025-03-26"));
            Post("unknown version header", Client.Message(4, "ping", null), In("1999-01-01"));
            Post("unknown tool", Client.Message(5, "tools/call", new { name = "nothing", arguments = new { } }), In());
            Post("no tool", Client.Message(5, "tools/call", new { }), In());
            Post("logging level", Client.Message(6, "logging/setLevel", new { level = "info" }), In());
            Post("completion", Client.Message(6, "completion/complete", new { @ref = new { type = "ref/prompt", name = "edit_params" }, argument = new { name = "goal", value = "a" } }), In());
            Post("subscribe", Client.Message(6, "resources/subscribe", new { uri = "smithbox://reference/mass-edit" }), In());
            Post("no session", Client.Message(7, "tools/call", new { name = "get_status" }), new() { ["MCP-Protocol-Version"] = "2025-06-18" });
            Post("no session, no version", Client.Message(7, "tools/call", new { name = "get_status" }));
            Post("unknown session", Client.Message(8, "ping", null), new() { ["Mcp-Session-Id"] = "nothing", ["MCP-Protocol-Version"] = "2025-06-18" });
            Post("no json", "{", In());
            Post("batch", "[" + Client.Message(9, "ping", null) + "]", In());
            Post("content type", Client.Message(9, "ping", null), new(In()) { ["Content-Type"] = "text/plain" });
            Post("accept", Client.Message(9, "ping", null), new(In()) { ["Accept"] = "application/json" });
            Post("other path", Client.Message(9, "ping", null), In(), "/other");
            Add("get without session", HttpMethod.Get, null, new() { ["Accept"] = "text/event-stream" });
            Add("put", HttpMethod.Put, "{}", In());

            // The newest version has no handshake: each request says who asks
            Dictionary<string, object> meta = new()
            {
                ["io.modelcontextprotocol/protocolVersion"] = "2026-07-28",
                ["io.modelcontextprotocol/clientInfo"] = new { name = "test", version = "1" },
                ["io.modelcontextprotocol/clientCapabilities"] = new { }
            };
            Dictionary<string, string> Newest(string method, string name = null)
            {
                Dictionary<string, string> headers = new() { ["MCP-Protocol-Version"] = "2026-07-28", ["Mcp-Method"] = method };
                if (name != null)
                    headers["Mcp-Name"] = name;
                return headers;
            }
            Post("newest discover", Client.Message(1, "server/discover", new { _meta = meta }), Newest("server/discover"));
            Post("newest prompts", Client.Message(2, "prompts/get", new { _meta = meta, name = "review_changes" }), Newest("prompts/get", "review_changes"));
            Post("newest list", Client.Message(2, "prompts/list", new { _meta = meta }), Newest("prompts/list"));
            Post("newest call", Client.Message(3, "tools/call", new { _meta = meta, name = "get_status", arguments = new { } }), Newest("tools/call", "get_status"));
            Post("newest without headers", Client.Message(4, "tools/call", new { _meta = meta, name = "get_status", arguments = new { } }));
            Post("newest without meta", Client.Message(5, "tools/call", new { name = "get_status", arguments = new { } }), Newest("tools/call", "get_status"));
            Post("newest initialize", Client.Message(6, "initialize", Client.InitializeParams("2026-07-28")), Newest("initialize"));
            Post("newest ping", Client.Message(7, "ping", new { _meta = meta }), Newest("ping"));

            Add("delete", HttpMethod.Delete, null, In());
            Post("deleted session", Client.Message(9, "ping", null), In());
            return cases.ToArray();
        }

        private void Post(string name, string body, Dictionary<string, string> headers = null, string path = null) => Add(name, HttpMethod.Post, body, headers, path);

        private void Add(string name, HttpMethod method, string body, Dictionary<string, string> headers = null, string path = null)
        {
            headers ??= [];
            var reply = client.Send(method, body, headers, path);
            var sent = headers.Where(h => h.Key != "Mcp-Session-Id").ToDictionary(h => h.Key, h => h.Value);
            var with = !headers.TryGetValue("Mcp-Session-Id", out var id) ? null : id == "nothing" ? "unknown" : "known";
            cases.Add(new
            {
                Name = name, Method = method.Method, Path = path, With = with, Headers = sent, Body = body,
                reply.Status, reply.ContentType, NewSession = reply.Session != null, reply.Messages, reply.Text
            });
        }
    }

    /// <summary>The tools, each called as a client calls it. The steps follow on each other: what one changes stays.</summary>
    private sealed class Calls(Session session, string temp)
    {
        private readonly List<object> steps = [];


        public object[] Data()
        {
            var project = Open(temp);
            var screen = project.Handler.ParamEditor;
            var view = screen.ViewHandler.ActiveView;
            view.Editor = screen;
            view.Selection = new(screen, project);
            view.MassEdit = new(screen, project, view);
            var projectiles = (ProjectileEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ProjectileEditorScreen));
            projectiles.Project = project;
            projectiles.View = (ProjectileEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ProjectileEditorView));
            projectiles.View.Editor = projectiles;
            projectiles.View.Project = project;
            project.Handler.ProjectileEditor = projectiles;
            project.Initialized = true;
            State("ready", project);
            Set(true, false);

            const string param = "Bullet";
            Call("list_projectiles", new { });
            Call("list_projectiles", new { param, filter = "10", offset = 2 });
            Call("get_projectile", new { param, row = 101 });
            Call("simulate_projectile", new { param, row = 101, sampleEvery = 0.25f, target = true, targetPosition = "1, 1, 3" });
            Call("simulate_projectile", new { param, row = 101, orientation = "bad" });
            Call("list_params", new { filter = "AtK" });
            Call("list_rows", new { param, offset = 1, limit = 4 });
            Call("describe_param", new { param, fieldFilter = "life" });
            Call("get_row", new { param, id = 100, occurrence = 2, fields = new[] { "life", "HitBulletID" } });
            Call("get_row", new { param, id = 100, occurrence = 3 });
            Call("find_rows", new { param, query = "id 101" });
            Call("set_fields", new { param, id = 101, values = new { life = "2.5", dist = "3" } });
            Call("get_row", new { param, id = 101, fields = new[] { "life", "dist" } });
            Call("undo", new { editor = "params" });
            Call("duplicate_row", new { param, sourceId = 101, newId = 999, newName = "Another" });
            Call("set_row_id_and_name", new { param, id = 999, newId = 998, name = "Renamed" });
            Call("delete_rows", new { param, ids = new[] { 100, 100, 998 } });
            Call("list_rows", new { param });
            Call("add_row", new { param, id = 999, name = "Default" });
            Call("get_row", new { param, id = 999, fields = new[] { "life", "dist", "HitBulletID" } });
            Call("run_mass_edit", new { script = "param Bullet: id 999: life: = 3;" });
            Call("get_row", new { param, id = 999, fields = new[] { "life" } });

            const string file = "/msg/engus/item.msgbnd.dcx";
            const string fmg = "10";
            Call("list_text_files", new { language = "engus" });
            Call("list_fmgs", new { file });
            Call("get_text", new { file, fmg, ids = new[] { 100, 102, 999 } });
            Call("get_text", new { file, fmg, offset = 1, limit = 3 });
            Call("search_text", new { language = "frafr", query = "BOUCLIER" });
            Call("set_text", new { file, fmg, id = 100, text = "A new sword" });
            Call("duplicate_text", new { file, fmg, id = 100, newId = 999 });
            Call("change_text_id", new { file, fmg, id = 999, newId = 998 });
            Call("delete_text", new { file, fmg, id = 998 });
            Call("undo", new { editor = "text" });
            Call("get_text", new { file, fmg, ids = new[] { 998, 999 } });
            return steps.ToArray();
        }

        public object[] Steps()
        {
            var orchestrator = StudioCore.Smithbox.Orchestrator;
            State("none", null);
            Offered();
            Call("get_status");
            foreach (var tool in new[] { "get_project_info", "run_checks", "undo", "save", "compare_vanilla", "revert_to_vanilla", "find_row_references", "list_aliases", "list_files" })
                Call(tool, Arguments(tool));

            var project = Open(temp);
            project.Initialized = false;
            State("loading", project);
            Offered();
            Call("get_status");
            Call("undo", new { editor = "params" });
            Call("save", new { target = "all" });

            project.Initialized = true;
            State("ready", project);
            Offered();
            Call("get_status");
            Groups();
            Binding();
            Project();
            Files();
            Checks();
            References();
            Compare();
            Permissions();
            Edits();
            Texts();
            return steps.ToArray();
        }

        private static object Arguments(string tool) => tool switch
        {
            "run_checks" => new { editor = "maps" },
            "undo" => new { editor = "params" },
            "save" => new { target = "params" },
            "compare_vanilla" or "revert_to_vanilla" => new { editor = "params", file = "Bullet" },
            "find_row_references" => new { param = "Bullet", id = 100 },
            "list_aliases" => new { type = "Characters" },
            _ => new { }
        };

        /// <summary>The groups, one by one and with odd values in the file.</summary>
        private void Groups()
        {
            foreach (var modes in new Dictionary<string, string>[] { new() { ["params"] = "Off" }, new() { ["PARAMS"] = "Off" }, new() { ["params"] = "off", ["text"] = "on" }, new() { ["params"] = "nonsense" }, new() { ["params"] = "2" }, new() { ["text"] = "On", ["params"] = "Auto" } })
            {
                CFG.Current.Program.Mcp_Tool_Groups = modes;
                steps.Add(new { Settings = new { Mcp_Tool_Groups = modes } });
                Thread.Sleep(200);
                Offered();
                Call("get_status");
                Call("find_row_references", new { param = "Bullet", id = 200 });
                Call("list_params", new { }, onlyHere: true);
                Call("list_maps", new { }, onlyHere: true);
            }
            CFG.Current.Program.Mcp_Tool_Groups = [];
            steps.Add(new { Settings = new { Mcp_Tool_Groups = new { } } });
            Thread.Sleep(200);
        }

        /// <summary>Arguments that are missing, too many or of another type.</summary>
        private void Binding()
        {
            Call("list_aliases", null);
            Call("list_aliases", new { });
            Call("list_aliases", new { type = (string)null });
            Call("list_aliases", new { type = 5 });
            Call("list_aliases", new { type = "Characters", filter = "c999", other = 1 });
            Call("list_aliases", new { Type = "Characters" });
            foreach (var limit in new object[] { "1", Number("1.0"), 1.5, "1.0", "+1", " 1", "",  "x", null, true, 3000000000, -5, 0, new[] { 1 } })
                Call("list_aliases", new { type = "Characters", filter = "c999", limit });
            foreach (var id in new object[] { "100", "x", null, Number("100.0"), Number("1e2"), "" })
                Call("find_row_references", new { param = "Bullet", id, direction = "outgoing" });
            Call("read_file", new { path = "/script/test.lua", length = (int?)null });
            Call("read_file", new { path = "/script/test.lua", length = "5" });
        }

        /// <summary>A number as it is written here: the serializer would write 1.0 as 1.</summary>
        private static JsonElement Number(string text) => JsonDocument.Parse(text).RootElement;

        private void Project()
        {
            Call("get_project_info");
            foreach (var type in new[] { "characters", " Characters ", "None", "Nothing", "", "1", "Characters,Assets", "99" })
                Call("list_aliases", new { type, filter = "c999" });
            foreach (var filter in new[] { "KNIGHT", "test", "c9991", "  ", "made up" })
                Call("list_aliases", new { type = "Characters", filter, limit = 2 });
        }

        private void Files()
        {
            foreach (var folder in new[] { "/", "", "chr", "/chr/", "\\chr", "/CHR", "/nothing", "/script", "/chr/c3000.chrbnd.dcx", "/../x", "/param/gameparam" })
                Call("list_files", new { folder });
            Call("list_files", new { folder = "/chr", filter = "C30", offset = 1, limit = 2 });
            Call("list_files", new { folder = "/chr", offset = -3, limit = 0 });
            Call("list_files", new { folder = "/chr", offset = 100 });

            Call("find_files");
            Call("find_files", new { name = " ", extension = "" });
            Call("find_files", new { name = "c9990" });
            Call("find_files", new { name = "C3000", extension = ".chrbnd" });
            Call("find_files", new { name = "/chr/c300", extension = "CHRBND", folder = "chr" });
            Call("find_files", new { folder = "/param", limit = 0 });
            Call("find_files", new { name = "nothing at all" });

            foreach (var path in new[] { "/chr/c3000.chrbnd.dcx", "chr\\c3010.chrbnd.dcx", "/chr/c9990.chrbnd.dcx", "/chr/c3010.anibnd", "/chr/c3000.chrtpfbhd", "/chr/alone.chrtpfbhd", "/chr/c3000.chrtpfbdt", "/chr/c3020.tpf",
                "/chr/broken.chrbnd", "/script/test.lua", "/script/bad.txt", "/other/empty.bin", "/other/numbers.bin", "/chr/nothing.chrbnd", "/chr", "", " ", "/CHR/C3010.chrbnd.dcx" })
                Info(new { path });
            Info(new { path = "/chr/c3010.chrbnd.dcx", limit = 1 });
            Info(new { path = "/chr/c3010.chrbnd.dcx", entry = "C3010.TPF" });
            Info(new { path = "/chr/c3010.chrbnd.dcx", entry = " inner.hkxbnd.dcx " });
            Info(new { path = "/chr/c3010.chrbnd.dcx", entry = "inner.hkxbnd.dcx|deep.txt" });
            Info(new { path = "/chr/c3010.chrbnd.dcx", entry = "nothing" });
            Info(new { path = "/chr/c3010.chrbnd.dcx", entry = "c3010.tpf|x" });
            Info(new { path = "/chr/c3010.chrbnd.dcx", entry = "inner.hkxbnd.dcx|deep.txt|x" });
            Info(new { path = "/chr/c3000.chrtpfbhd", entry = "note.txt" });
            Info(new { path = "/script/test.lua", entry = "x" });

            foreach (var path in new[] { "/script/test.lua", "/script/bom8.txt", "/script/bom16.txt", "/script/bad.txt", "/other/empty.bin", "/other/numbers.bin", "/nothing", "" })
                Call("read_file", new { path });
            Call("read_file", new { path = "/script/test.lua", mode = "hex" });
            Call("read_file", new { path = "/script/test.lua", mode = "TEXT", offset = 9, length = 4 });
            Call("read_file", new { path = "/script/test.lua", mode = "xml" });
            Call("read_file", new { path = "/script/test.lua", offset = 1000 });
            Call("read_file", new { path = "/script/test.lua", offset = -5, length = -1 });
            Call("read_file", new { path = "/script/bom8.txt", offset = 1 });
            Call("read_file", new { path = "/script/bom16.txt", length = 3 });
            Call("read_file", new { path = "/other/numbers.bin", offset = 4990, length = 100 });
            Call("read_file", new { path = "/other/numbers.bin", offset = 15, length = 20 });
            Call("read_file", new { path = "/chr/c3010.chrbnd.dcx", length = 20 });
            Call("read_file", new { path = "/chr/c3010.chrbnd.dcx", entry = "inner.hkxbnd.dcx|deep.txt" });
            Call("read_file", new { path = "/chr/c3010.chrbnd.dcx", entry = "inner.hkxbnd.dcx", length = 4 });
            Call("read_file", new { path = "/chr/c3010.chrbnd.dcx", entry = "nothing" });
            Call("read_file", new { path = "/chr/c3000.chrtpfbhd", entry = "note.txt" });
            Call("read_file", new { path = "/chr/alone.chrtpfbhd", entry = "note.txt" });
            Call("read_file", new { path = "/chr/broken.chrbnd", entry = "x" });
        }

        /// <summary>The first call begins the comparison with the game's file.</summary>
        private void Info(object arguments)
        {
            for (var i = 0; i < 200 && session.Request("tools/call", new { name = "get_file_info", arguments }).ToJsonString().Contains("being compared"); i++)
                Thread.Sleep(10);
            Call("get_file_info", arguments);
        }

        private void Checks()
        {
            foreach (var editor in new[] { "params", " Text ", "gparams", "nothing", "" })
                Call("run_checks", new { editor });
        }

        private void References()
        {
            foreach (var param in Params)
                foreach (var id in new[] { 0, 100, 101, 200, 300, 999 })
                    Call("find_row_references", new { param, id });
            Call("find_row_references", new { param = "bullet", id = 100, direction = "INCOMING", limit = 2 });
            Call("find_row_references", new { param = "Bullet", id = 999, direction = "incoming" });
            Call("find_row_references", new { param = "Bullet", id = 101, direction = "outgoing" });
            Call("find_row_references", new { param = "Bullet", id = 100, direction = "up" });
            Call("find_row_references", new { param = "Bullet", id = 100, direction = "" });
            Call("find_row_references", new { param = "Bul", id = 100 });
            Call("find_row_references", new { param = "zzz", id = 100 });
            Call("find_row_references", new { param = " ", id = 100 });
        }

        private void Compare()
        {
            Call("compare_vanilla", new { editor = "params", file = "Bullet" });
            Call("compare_vanilla", new { editor = "PARAM", file = "atkparam_npc", limit = 1 });
            foreach (var item in new[] { "0", "100", "101", "200", "300", "301", "450", "999", "x", " 101 ", " " })
                Call("compare_vanilla", new { editor = "params", file = "Bullet", item });
            Call("compare_vanilla", new { editor = "params", file = "Bul" });
            Call("compare_vanilla", new { editor = "nothing", file = "Bullet" });
            Call("compare_vanilla", new { editor = "params" });
        }

        private void Permissions()
        {
            Set(edits: false, saving: false);
            Call("get_status");
            Call("undo", new { editor = "params" });
            Call("undo", new { editor = "nothing" });
            Call("save", new { target = "params" });
            Call("save", new { target = "all" });
            Call("save", new { target = "nothing" });
            Call("revert_to_vanilla", new { editor = "params", file = "Bullet" });
            Call("revert_to_vanilla", new { editor = "nothing", file = "Bullet" });
            Set(edits: true, saving: true);
        }

        private void Edits()
        {
            Call("undo", new { editor = "params", script = "a/b.lua" });
            foreach (var editor in new[] { "params", "param", "PARAMS ", "all", "" })
                Call("undo", new { editor });
            Call("save", new { target = "params" });
            Call("revert_to_vanilla", new { editor = "params", file = "Bullet", item = "101" });
            Call("get_status");
            Call("compare_vanilla", new { editor = "params", file = "Bullet", item = "101" });
            Call("revert_to_vanilla", new { editor = "params", file = "Bullet", item = "101" });
            Call("revert_to_vanilla", new { editor = "params", file = "Bullet", item = "300" });
            Call("undo", new { editor = "param" });
            Call("undo", new { editor = "params" });
            Call("undo", new { editor = "params" });
            Call("get_status");
            foreach (var item in new[] { "301", "450", "999", "x" })
                Call("revert_to_vanilla", new { editor = "params", file = "Bullet", item });
            foreach (var editor in new[] { "emevd", "lua", "esd", "behaviors", "nothing" })
                Call("revert_to_vanilla", new { editor, file = "Bullet" });
            Call("revert_to_vanilla", new { editor = "params", file = "Bullet" });
            Call("compare_vanilla", new { editor = "params", file = "Bullet" });
            Call("revert_to_vanilla", new { editor = "params", file = "Bullet" });
            Call("get_status");
            Call("undo", new { editor = "params" });
            Call("compare_vanilla", new { editor = "params", file = "Bullet" });
            Call("revert_to_vanilla", new { editor = "params", file = "Bullet" });
            Call("revert_to_vanilla", new { editor = "params", file = "AtkParam_Npc", item = "101" });
            Call("save", new { target = "all" });
            Call("get_status");
            Call("save", new { target = "params" });
            Call("undo", new { editor = "params" });
        }

        private void Texts()
        {
            const string Items = "msg/engus/item.msgbnd.dcx";
            void Compare(string file, string fmg = null, string item = null, int? limit = null) =>
                Call("compare_vanilla", limit == null ? (object)new { editor = "text", file, fmg, item } : new { editor = "text", file, fmg, item, limit });
            void Revert(string file, string fmg = null, string item = null) => Call("revert_to_vanilla", new { editor = "text", file, fmg, item });

            foreach (var file in new[] { null, " ", "nothing", "item", "ITEM.msgbnd.dcx", "own", "/MSG/ENGUS/item.msgbnd.dcx", "msg\\engus\\menu.msgbnd.dcx", " menu " })
                Compare(file, "10");
            foreach (var fmg in new[] { null, " ", "10", " goodsname.FMG ", "GoodsName", "99", "-1" })
                Compare(Items, fmg);
            Compare(Items, "20");
            Compare(Items, "extra.fmg");
            Compare("own", "Own.fmg");
            Compare(Items, "10", limit: 1);
            Compare(Items, "10", limit: 0);
            foreach (var item in new[] { "100", " 101 ", "102", "200", "300", "301", "400", "900", "901", "999", "x", " " })
                Compare(Items, "10", item);
            Compare(Items, "Twice.fmg");
            foreach (var item in new[] { "500", "600", "700" })
                Compare(Items, "Twice.fmg", item);
            Compare("msg/frafr/item.msgbnd.dcx", "10");

            Set(edits: false, saving: false);
            Revert(Items, "10", "100");
            Call("undo", new { editor = "text" });
            Call("save", new { target = "text" });
            Set(edits: true, saving: true);

            Call("undo", new { editor = "text" });
            Call("save", new { target = "text" });
            Revert(null);
            Revert("item", "10");
            Revert(Items);
            Revert(Items, "extra.fmg");
            Revert(Items, "20");
            foreach (var item in new[] { "900", "999", "x", "200" })
                Revert(Items, "10", item);
            Revert(Items, "10", "100");
            Call("get_status");
            Compare(Items, "10", "100");
            Revert(Items, "10", "300");
            Compare(Items, "10", "300");
            Revert(Items, "10", "301");
            Call("undo", new { editor = "text" });
            Compare(Items, "10", "301");
            Call("undo", new { editor = " TEXT " });
            Call("undo", new { editor = "text" });
            Call("undo", new { editor = "text" });
            Call("get_status");
            Revert(Items, "10");
            Compare(Items, "10");
            Revert(Items, "10");
            Call("get_status");
            Call("save", new { target = "text" });
            Call("get_status");
            Call("undo", new { editor = "text" });
            Compare(Items, "10");
            Call("save", new { target = "all" });
            Revert(Items, "Twice.fmg");
            Revert("msg/frafr/item.msgbnd.dcx", "10");
        }

        private void Set(bool edits, bool saving)
        {
            CFG.Current.Program.Mcp_Allow_Edits = edits;
            CFG.Current.Program.Mcp_Allow_Saving = saving;
            steps.Add(new { Settings = new { Mcp_Allow_Edits = edits, Mcp_Allow_Saving = saving } });
        }

        private void State(string name, ProjectEntry project)
        {
            StudioCore.Smithbox.Orchestrator.SelectedProject = project;
            steps.Add(new { Project = name });
            Thread.Sleep(200);
        }

        private void Offered() => steps.Add(new { Offered = session.Request("tools/list")["result"]["tools"].AsArray().Select(t => (string)t["name"]).ToArray() });

        private void Call(string tool, object arguments = null, bool onlyHere = false)
        {
            var answer = session.Request("tools/call", arguments == null ? new { name = tool } : new { name = tool, arguments });
            // The text of a result is JSON of its own. It is kept as a value, with the folders of this run taken out
            var text = answer["result"]?["content"]?[0]?["text"]?.GetValue<string>();
            JsonNode value = null;
            if (text?.StartsWith('{') == true && answer["result"]["isError"]?.GetValue<bool>() != true)
            {
                value = JsonNode.Parse(text.Replace(JsonEncodedText.Encode(temp).ToString(), "<temp>"));
                answer["result"]["content"][0]["text"] = "";
            }
            steps.Add(new { Call = tool, Arguments = arguments, OnlyHere = onlyHere ? (bool?)true : null, Answer = answer, Value = value });
        }
    }

    #region Project
    private static ProjectEntry Open(string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = ProjectType.SDT, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        entry.Descriptor.EnableAllEditors();
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(_ => { }, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);
        entry.Handler.ProjectData = new ProjectData(entry);
        entry.Handler.ProjectData.Setup().Wait();
        var data = entry.Handler.ParamData = new ParamData(entry);
        data.SetupParamDefs().Wait();
        // SetupParamMeta finds the names of the files only with backslashes
        foreach (var (file, def) in data.ParamDefsByFilename)
        {
            var path = Path.Join("Assets", "PARAM", "SDT", "Param Meta", Path.GetFileName(file));
            var meta = new ParamMeta(data);
            if (File.Exists(path))
                meta.XmlDeserialize(path, def);
            data.ParamMeta.TryAdd(def, meta);
        }
        data.SetupParamCommutativityGroups().Wait();
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.VanillaBank = new("Vanilla", entry, entry.VFS.VanillaFS);
        data.PrimaryBank.Load().Wait();
        data.VanillaBank.Load().Wait();

        // The editor, without its windows
        var screen = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        screen.Project = entry;
        screen.ActionManager = new ActionManager();
        screen.ViewHandler = (ParamViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(ParamViewHandler));
        screen.ViewHandler.Project = entry;
        screen.ViewHandler.ParamEditorViews = [];
        var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
        view.Project = entry;
        view.ParamTableWindow = new ParamTableWindow(screen, entry, view);
        screen.ViewHandler.ActiveView = view;
        view.RowDecorators = new ParamRowDecorators(screen, entry, view);
        CFG.Current.ParamEditor.ParamEditor_Row_List_Display_Decorators = false;
        entry.Handler.ParamEditor = screen;

        var text = entry.Handler.TextData = new TextData(entry);
        text.Setup().Wait();
        // Which the program does beside opening the project. The game's copies of the other languages stay unread
        text.PrimaryBank.PreloadOtherLanguages();
        entry.Handler.TextEditor = new TextEditorScreen(entry);
        return entry;
    }
    #endregion
}

/// <summary>The same project, with the editor tools and their own history.</summary>
public sealed class CoreMcpToolsData : IFixtureGenerator
{
    public string Crate => "sb-servers";
    public void Generate(Fixtures fixtures) => new CoreMcpHost().Generate(fixtures, true);
}

/// <summary>Soapstone V1 request and reply bytes from the original generated protocol
/// and the service's UI-thread implementations. The project is the MCP fixture.</summary>
public sealed class CoreSoapstone : IFixtureGenerator
{
    public string Crate => "sb-servers";
    public void Generate(Fixtures fixtures) => new CoreMcpHost().Generate(fixtures, false, true);

    internal static object[] Calls()
    {
        var service = new SoapstoneService("3.0.0");
        var calls = new List<object>();
        void Record(string method, Protobuf.IMessage request, params object[] args)
        {
            var handler = typeof(SoapstoneService).GetMethod(method + "OnUiThread",
                BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static);
            var answer = handler.Invoke(service, handler.IsStatic ? args : [null, .. args]);
            if (answer is Task task)
            {
                task.GetAwaiter().GetResult();
                answer = task.GetType().GetProperty("Result").GetValue(task);
            }
            calls.Add(new
            {
                Method = method,
                Request = Convert.ToBase64String(Protobuf.MessageExtensions.ToByteArray(request)),
                Response = Convert.ToBase64String(Protobuf.MessageExtensions.ToByteArray((Protobuf.IMessage)answer))
            });
        }

        const string table = "Bullet";
        Record("ListParams", new Wire.ListParamsRequest());
        foreach (var name in new[] { table, "Unknown" })
            Record("DescribeParam", new Wire.DescribeParamRequest { ParamName = name }, name);
        foreach (var vanilla in new[] { false, true })
        {
            Record("ListParamRows", new Wire.ListParamRowsRequest { ParamName = table, Vanilla = vanilla }, table, vanilla);
            Record("GetParamRow", new Wire.GetParamRowRequest { ParamName = table, RowIndex = 1, Vanilla = vanilla }, table, 1, vanilla);
        }
        Record("GetParamRows", new Wire.GetParamRowsRequest { ParamName = table, RowId = 100 }, table, 100, false);
        Record("GetParamRow", new Wire.GetParamRowRequest { ParamName = table, RowIndex = -5 }, table, -5, false);
        foreach (var (index, field) in new[] { (-1, "life"), (1, "missing"), (1, "life"), (1, "life") })
        {
            var cell = new Wire.SetParamCellRequest { ParamName = table, RowIndex = index, FieldName = field, Value = "42.5" };
            Record("SetParamCell", cell, table, index, field, cell.Value);
        }
        Record("GetParamRow", new Wire.GetParamRowRequest { ParamName = table, RowIndex = 1 }, table, 1, false);
        return calls.ToArray();
    }
}
