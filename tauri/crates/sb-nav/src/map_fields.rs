//! Access by C# name to navigation files, for the properties, searches and comparisons of the Map Editor.
//!
//! - Left out are `Compression`, which reading gives beside the file, `NGP.MapIndex`, which is the top byte of `MapId`,
//!   and `NVA.PointListSection.Index`, the number that its field in the NVA ends with.
//! - The sections of an NVA are lists in C#; their items are called `Items` here.
//! - The connectors of an NVC are those of an NVA here, so they have the name of that type. The fields are the same.
//! - An NVM is hidden: C# has fields there, and the editor only looks for properties. Its `fileName` isn't in the file.
//! - C# can't make a new `NavmeshSection` or `PointListSection` without knowing more. Here there is a default.

use crate::nva::{
    Connector, Entry10, Entry11, Entry13, Entry14, Entry3, Entry9, FaceData, GateNode, GraphConnection, LevelConnector,
    NavMeshConnection, Navmesh, NodeBank, NodeBankFace, NvaVersion, PointList, Section,
};
use crate::util::enums;
use crate::{mcg, mcp, ngp, nvm};
use crate::{Mcg, Mcp, Ngp, Nva, Nvc, Nvm};
use mcp::Room;
use ngp::{Face, Gate, GateLink, NgpVersion, SplitNode};
use nvm::{Entity, SearchBox, Triangle};

// Both formats have nodes and edges of their own
use mcg::{Edge as GraphEdge, Node as GraphNode};
use ngp::{Edge as MeshEdge, Mesh as NgpMesh};

enums! {
    NvaVersion: U32 NVA_VERSION as "SoulsFormats.NVA+NVAVersion" {
        ArmoredCore6NavVolume OldBloodborne DarkSouls3 Sekiro ArmoredCore6 EldenRing Duskbloods
    }
    NgpVersion: U16 NGP_VERSION as "SoulsFormats.NGP+NGPVersion" { Vanilla Scholar }
}

/// A name for the section of each type, which also has the version of a new one.
macro_rules! sections {
    ($($section:ident of $entry:ident, version $version:literal, as $name:literal)*) => {$(
        type $section = Section<$entry>;

        impl Default for $section {
            fn default() -> Self {
                Self::new($version)
            }
        }

        sb_fields::fields! {
            $section as $name {
                version "Version",
                entries "Items",
            }
        }
    )*};
}

sections! {
    // As in a new NVA, which is one of ER
    NavmeshSection of Navmesh, version 4, as "SoulsFormats.NVA+NavmeshSection"
    FaceDataSection of FaceData, version 1, as "SoulsFormats.NVA+FaceDataSection"
    NodeBankSection of NodeBank, version 1, as "SoulsFormats.NVA+NodeBankSection"
    Section3 of Entry3, version 1, as "SoulsFormats.NVA+Section3"
    ConnectorSection of Connector, version 1, as "SoulsFormats.NVA+ConnectorSection"
    LevelConnectorSection of LevelConnector, version 1, as "SoulsFormats.NVA+LevelConnectorSection"
    Section9 of Entry9, version 1, as "SoulsFormats.NVA+Section9"
    Section10 of Entry10, version 1, as "SoulsFormats.NVA+Section10"
    Section11 of Entry11, version 1, as "SoulsFormats.NVA+Section11"
    Section13 of Entry13, version 1, as "SoulsFormats.NVA+Section13"
    Section14 of Entry14, version 1, as "SoulsFormats.NVA+Section14"
    PointListSection of PointList, version 1, as "SoulsFormats.NVA+PointListSection"
}

sb_fields::fields! {
    Nva as "SoulsFormats.NVA" {
        version "Version",
        navmeshes "Navmeshes",
        face_datas "FaceDatas",
        node_banks "NodeBanks",
        entries3 "Entries3",
        connectors "Connectors",
        level_connectors "LevelConnectors",
        entries9 "Entries9",
        entries10 "Entries10",
        entries11 "Entries11",
        entries13 "Entries13",
        entries14 "Entries14",
        point_lists11 "PointLists11",
        point_lists12 "PointLists12",
        point_lists13 "PointLists13",
        has_section12 "HasSection12",
        section12_version "Section12Version",
    }
    Navmesh as "SoulsFormats.NVA+Navmesh" {
        position "Position",
        position_w "PositionW",
        rotation "Rotation" [RotationRadians],
        rotation_w "RotationW",
        scale "Scale",
        scale_w "ScaleW",
        name_id "NameID",
        model_id "ModelID",
        face_data_index "FaceDataIndex",
        unk3c "Unk3C",
        face_count "FaceCount",
        unk4c "Unk4C",
        unk44 "Unk44",
        unk50 "Unk50",
        unk54 "Unk54",
        unk58 "Unk58",
        unk5c "Unk5C",
        connected_navmeshes "ConnectedNavmeshes",
        gate_nodes "GateNodes",
        empty_gate_node_index "EmptyGateNodeIndex" (hidden),
    }
    GateNode as "SoulsFormats.NVA+GateNode" {
        position "Position",
        connected_navmesh_index "ConnectedNavmeshIndex",
        node_sub_id "NodeSubID",
        neighbour_gate_node_costs "NeighbourGateNodeCosts",
        unk14 "Unk14",
        unk18 "Unk18",
    }
    FaceData as "SoulsFormats.NVA+FaceData" {
        unk00 "Unk00",
        unk04 "Unk04",
    }
    NodeBank as "SoulsFormats.NVA+NodeBank" {
        bank_id "BankID",
        faces "Faces",
        entity_id "EntityID",
        unk0c "Unk0C",
    }
    NodeBankFace as "SoulsFormats.NVA+NodeBankFace" {
        face_index "FaceIndex",
        collision_id "CollisionID",
    }
    Entry3 as "SoulsFormats.NVA+Entry3" {
        vectors "Vectors",
    }
    Connector as "SoulsFormats.NVA+Connector" {
        main_name_id "MainNameID",
        target_name_id "TargetNameID",
        unk14 "Unk14",
        unk1c "Unk1C",
        nav_mesh_connections "NavMeshConnections",
        graph_connections "GraphConnections",
    }
    NavMeshConnection as "SoulsFormats.NVA+NavMeshConnection" {
        face_index "FaceIndex",
        edge_index "EdgeIndex",
        opposite_face_index "OppositeFaceIndex",
        opposite_edge_index "OppositeEdgeIndex",
    }
    GraphConnection as "SoulsFormats.NVA+GraphConnection" {
        node_index "NodeIndex",
        opposite_node_index "OppositeNodeIndex",
    }
    LevelConnector as "SoulsFormats.NVA+LevelConnector" {
        position "Position",
        position_w "PositionW",
        navmesh_id "NavmeshID",
        unk14 "Unk14",
        unk18 "Unk18",
        unk1c "Unk1C",
    }
    Entry9 as "SoulsFormats.NVA+Entry9" {
        unk00 "Unk00",
        unk04 "Unk04",
        unk08 "Unk08",
        unk0c "Unk0C",
    }
    Entry10 as "SoulsFormats.NVA+Entry10" {
        unk00 "Unk00",
        unk10 "Unk10",
        unk14 "Unk14",
        unk18 "Unk18",
        unk1c "Unk1C",
    }
    Entry11 as "SoulsFormats.NVA+Entry11" {
        unk00 "Unk00",
        unk04 "Unk04",
        unk08 "Unk08",
        unk0c "Unk0C",
    }
    Entry13 as "SoulsFormats.NVA+Entry13" {
        vectors "Vectors",
        ints "Ints",
    }
    Entry14 as "SoulsFormats.NVA+Entry14" {
        position "Position",
        unk0c "Unk0C",
        unk10 "Unk10",
        unk14 "Unk14",
        unk18 "Unk18",
        unk1c "Unk1C",
    }
    PointList as "SoulsFormats.NVA+PointList" {
        header "Header",
        points "Points",
    }
    Nvc as "SoulsFormats.NVC" {
        version "Version",
        map_uid "MapUID",
        opposite_map_uid "OppositeMapUID",
        connectors "Connectors",
    }
    Ngp as "SoulsFormats.NGP" {
        big_endian "BigEndian",
        version "Version",
        map_id "MapId",
        gates "Gates",
        gate_links "GateLinks",
        gate_edge_refs "GateEdgeRefs",
        mesh_gate_indices "MeshGateIndices",
        meshes "Meshes",
    }
    Gate as "SoulsFormats.NGP+Gate" {
        position "Position",
        id "Id",
        edge_count "EdgeCount",
        side_a_edge_start "SideAEdgeStart",
        side_b_edge_start "SideBEdgeStart",
        mesh_a_id "MeshAId",
        mesh_b_id "MeshBId",
        link_count "LinkCount",
        link_start "LinkStart",
    }
    GateLink as "SoulsFormats.NGP+GateLink" {
        edge_ref "EdgeRef",
        target_gate "TargetGate",
        cost "Cost",
    }
    NgpMesh as "SoulsFormats.NGP+Mesh" {
        id "Id",
        runtime_slot "RuntimeSlot",
        bounding_box_min "BoundingBoxMin",
        bounding_box_max "BoundingBoxMax",
        gate_count "GateCount",
        gate_start "GateStart",
        vertices "Vertices",
        face_flags "FaceFlags",
        faces "Faces",
        edges "Edges",
        split_tree_root "SplitTreeRoot",
    }
    Face as "SoulsFormats.NGP+Face" {
        v1 "V1",
        v2 "V2",
        v3 "V3",
        half_edge1 "HalfEdge1",
        half_edge2 "HalfEdge2",
        half_edge3 "HalfEdge3",
    }
    MeshEdge as "SoulsFormats.NGP+Edge" {
        vertex_a "VertexA",
        vertex_b "VertexB",
        face0_next "Face0Next",
        face0_prev "Face0Prev",
        face1_next "Face1Next",
        face1_prev "Face1Prev",
        face0 "Face0",
        face1 "Face1",
    }
    SplitNode as "SoulsFormats.NGP+SplitNode" {
        split "Split",
        left "Left",
        right "Right",
        face_indices "FaceIndices",
    }
    Mcp as "SoulsFormats.MCP" {
        big_endian "BigEndian",
        unk04 "Unk04",
        rooms "Rooms",
        trailing_data "TrailingData",
    }
    Room as "SoulsFormats.MCP+Room" {
        map_id "MapID",
        local_index "LocalIndex",
        bounding_box_min "BoundingBoxMin",
        bounding_box_max "BoundingBoxMax",
        connected_room_indices "ConnectedRoomIndices",
    }
    Mcg as "SoulsFormats.MCG" {
        big_endian "BigEndian",
        unk04 "Unk04",
        nodes "Nodes",
        edges "Edges",
        unk18 "Unk18",
        unk1c "Unk1C",
        trailing_data "TrailingData",
    }
    GraphNode as "SoulsFormats.MCG+Node" {
        position "Position",
        connected_node_indices "ConnectedNodeIndices",
        connected_edge_indices "ConnectedEdgeIndices",
        unk18 "Unk18",
        unk1c "Unk1C",
    }
    GraphEdge as "SoulsFormats.MCG+Edge" {
        node_index_a "NodeIndexA",
        unk_indices_a "UnkIndicesA",
        node_index_b "NodeIndexB",
        unk_indices_b "UnkIndicesB",
        mcp_room_index "MCPRoomIndex",
        map_id "MapID",
        unk20 "Unk20",
    }
    Nvm as "SoulsFormats.NVM" {
        big_endian "BigEndian" (hidden),
        vertices "Vertices" (hidden),
        triangles "Triangles" (hidden),
        root_box "RootBox" (hidden),
        entities "Entities" (hidden),
        trailing_data "TrailingData" (hidden),
    }
    Triangle as "SoulsFormats.NVM+Triangle" {
        vertex_index1 "VertexIndex1" (hidden),
        vertex_index2 "VertexIndex2" (hidden),
        vertex_index3 "VertexIndex3" (hidden),
        edge_index1 "EdgeIndex1" (hidden),
        edge_index2 "EdgeIndex2" (hidden),
        edge_index3 "EdgeIndex3" (hidden),
        obstacle_count "ObstacleCount" (hidden),
        flags "Flags" (hidden),
    }
    SearchBox as "SoulsFormats.NVM+Box" {
        min_value_corner "MinValueCorner" (hidden),
        max_value_corner "MaxValueCorner" (hidden),
        triangle_indices "TriangleIndices" (hidden),
        child_box1 "ChildBox1" (hidden),
        child_box2 "ChildBox2" (hidden),
        child_box3 "ChildBox3" (hidden),
        child_box4 "ChildBox4" (hidden),
    }
    Entity as "SoulsFormats.NVM+Entity" {
        entity_id "EntityID" (hidden),
        triangle_indices "TriangleIndices" (hidden),
    }
}
