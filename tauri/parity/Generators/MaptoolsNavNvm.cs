using System.Numerics;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;

namespace Smithbox.Parity.Nav;

public sealed class MaptoolsNavNvm : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures) =>
        Save(fixtures, "nav_nvm/edits.json", new[] { Case(fixtures, true), Case(fixtures, false) });

    private static object Case(Fixtures fixtures, bool big)
    {
        var map = LegacyNavWorld.Map(big);
        var room = map.Rooms[0];
        var mesh = room.Nvm;
        var mcg = map.Mcg;
        var mcp = map.Mcp;
        var original = LegacyNavWorld.Mesh(big);
        fixtures.Bytes($"nav_nvm/{map.Profile.Game}.nvm", original.Write());
        var marked = Hash(mesh.Write());
        var other = Hash(map.Rooms[1].Nvm.Write());
        var graph = Hash(mcg.Write());
        var rooms = Hash(mcp.Write());
        var issues = Issues(NvmValidator.Validate(map));
        var edited = NvmEdit.WithVertices(mesh, mesh.Vertices.Select((v,i) => v + new Vector3(i%3 * 0.37f, i*0.05f, -1.75f)).ToList());
        var moved = NvmEdit.WithNodesFollowing(map, mcg, new Dictionary<NvmRoom, SoulsFormats.NVM> { [room] = edited }, out int movedNodes);
        var ratio = NvmEdit.WithNodePosition(mcg, 0, new Vector3(1,2,3));
        var adjusted = NvmEdit.WithRoomBoxes(map, mcp, new[] { (room,mesh,edited) });
        var linked = NvmModelEdit.WithRoomLinked(map, room, 1.75f);
        var added = NvmModelEdit.WithRoomAdded(map, edited, Matrix4x4.CreateTranslation(1,2,3));
        var removed = NvmModelEdit.WithRoomRemoved(map, 0);
        var name = NvmModelEdit.NewNames(map, ["n9999B3"]);
        var selection = new NvmOverlayBuilder.Selection(room, 0, 1, 2);
        var layers = Enum.GetValues<NavOverlayLayer>().ToHashSet();
        var overlay = LegacyNavWorld.Overlay(NvmOverlayBuilder.Build(map, layers, r => r == room ? edited.Vertices : null, selection:selection));
        var limited = LegacyNavWorld.Overlay(NvmOverlayBuilder.Build(map, layers, include:r => r == map.Rooms[1]));
        var hit = NvmOverlayBuilder.Pick(map, new Vector3(3.15f, 10, 1.5f), -Vector3.UnitY);
        var node = NvmOverlayBuilder.PickNode(map, new Vector3(6.56f, 9, 2.24f), -Vector3.UnitY, 0.1f);
        var highlight = LegacyNavWorld.Overlay(NvmOverlayBuilder.Highlight(map, hit));
        var withoutNode = Hash(NvmModelEdit.WithoutNode(mcg, 0).Write());
        var restored = Hash(NvmModelEdit.WithEdgeGatesFound(map, ratio, room).Write());
        var withCost = Hash(NvmEdit.WithEdgeCost(mcg, 0, 7.25f).Write());
        var deleted = Hash(NvmEdit.WithoutEdge(mcg, 1).Write());
        var entity = Hash(NvmEdit.WithEntity(mesh, 0, 100, null).Write());
        mesh.Triangles[2].EdgeIndex1 = 1000;
        mesh.Triangles[3].EdgeIndex2 = 29;
        mesh.Entities[0].TriangleIndices.Add(-1);
        mesh.Vertices[4] += new Vector3(5, 8, 7);
        map.Rooms[1].Nvm.Triangles[14].VertexIndex1 = -331;
        mcp.Rooms[0].ConnectedRoomIndices = [1,99];
        mcp.Rooms[0].BoundingBoxMin += Vector3.One;
        mcg.Edges[1].UnkIndicesB.Add(-2);
        mcg.Edges[0].NodeIndexA = 12;
        mcg.Edges[2].MCPRoomIndex = 35;
        mcg.Nodes[3].Position += new Vector3(50,3,8);
        var damaged = Issues(NvmValidator.Validate(map));
        return new { big, marked, other, graph, rooms, issues, damaged, Edited = Hash(edited.Write()),
            Moved = Hash(moved.Write()), movedNodes, Ratio = Hash(ratio.Write()), Adjusted = Hash(adjusted.Write()),
            Linked = new[] { Hash(linked.Mcp.Write()), Hash(linked.Mcg.Write()) }, linked.Added,
            Inserted = new[] { Hash(added.Mcp.Write()), Hash(added.Mcg.Write()) },
            Removed = new[] { Hash(removed.Mcp.Write()), Hash(removed.Mcg.Write()) },
            name.Model, name.FileName, overlay, limited, hit.Triangle, Hit = Points([hit.Point]), node, highlight,
            withoutNode, restored, withCost, deleted, entity };
    }
}
