//! What the validators of the three kinds of navigation data report.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavIssueSeverity {
    /// Something the game files never do, which an edit has probably broken.
    Error,
    /// Something unusual that a few game files also do.
    Warning,
}

/// A problem a validator found. The code names the check, and the arguments go into its text.
#[derive(Debug, Clone, PartialEq)]
pub struct NavIssue {
    pub severity: NavIssueSeverity,
    pub code: NavIssueCode,
    pub file: String,
    pub args: Vec<String>,
    /// The game's own files have the same issue, so the project didn't cause it.
    pub is_inherited: bool,
    /// The map of the navmesh below; `None` is the checked map. It is another one if the issue is on a neighbour's side
    /// of an NVC file.
    pub map_id: Option<String>,
    /// The NameID of the navmesh the issue is on.
    pub name_id: Option<u32>,
    /// The face of that navmesh, if it exists.
    pub face: Option<usize>,
    /// The gate of that navmesh.
    pub gate: Option<usize>,
    /// For NVM and NGP: the room or mesh (its index among the map's navmesh parts). `face` is then its triangle or face.
    pub room: Option<usize>,
}

impl NavIssue {
    pub fn new(
        severity: NavIssueSeverity,
        code: NavIssueCode,
        file: impl Into<String>,
        args: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            severity,
            code,
            file: file.into(),
            args: args.into_iter().collect(),
            is_inherited: false,
            map_id: None,
            name_id: None,
            face: None,
            gate: None,
            room: None,
        }
    }

    /// Whether this says the same as another issue, wherever each is.
    pub fn is_same(&self, other: &Self) -> bool {
        (self.code, &self.file, &self.args) == (other.code, &other.file, &other.args)
    }
}

/// Each has a text, `MAP_Navigation_Issue_` and the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavIssueCode {
    // NVA
    NvaMissing,
    MapUidMissing,
    OEntryUnpaired,
    NameIdRule,
    NameIdDuplicate,
    FaceDataIndex,
    FaceCountMismatch,
    MeshMissing,
    PlaceholderHasFaces,
    GateNodeNavmeshIndex,
    GateCount,
    GateNotConnected,
    GatePairBroken,
    GateUnpaired,
    GateCostCount,
    GateCostSelf,
    GateCostAsymmetric,
    NodeBankNavmeshMissing,
    NodeBankFaceRange,
    ModelIdName,
    QuarterIgnored,

    // Navmesh files
    MediatorMissing,
    CostGraphMismatch,
    BinderIdRange,

    // Connections, in NVA connectors and NVC files
    ConnectorNavmeshMissing,
    ConnectionFaceRange,
    ConnectionEdgeNotOnFace,
    NvcMapUid,
    NvcNameOrder,
    NvcNotRequested,

    // DeS and DS1: the binder, the NVMs, the MCP and the MCG
    NvmBinderMissing,
    NvmPartFileMissing,
    NvmVertexRange,
    NvmNeighbourRange,
    NvmNeighbourNotShared,
    NvmNeighbourOneWay,
    NvmVertexOutsideRoot,
    NvmTriangleNotInTree,
    NvmTreeExtraTriangle,
    NvmEntityTriangleRange,
    McpMissing,
    McpRoomCount,
    McpRoomBox,
    McpConnectionRange,
    McpConnectionAsymmetric,
    McgMissing,
    McgEdgeNodeRange,
    McgEdgeRoomRange,
    McgNodeEdgeMismatch,
    McgEdgeTriangleRange,
    McgNodeOffGate,

    // DS2: the map's NGP
    NgpMissing,
    NgpVersion,
    NgpPartCount,
    NgpMapId,
    NgpMeshId,
    NgpCountLimit,
    NgpFlagsCount,
    NgpFaceRange,
    NgpHalfEdgeRange,
    NgpHalfEdgeShared,
    NgpFlagsUnknown,
    NgpEdgeRange,
    NgpBoundingBox,
    NgpTreeRange,
    NgpTreeMissingFace,
    NgpGateRange,
    NgpGateId,
    NgpGateEdge,
    NgpGateSidesApart,
    NgpGateLinks,
    NgpMeshGateList,
    NgpSharedEdgeNoGate,
    NgpLadderNotVertical,
    NgpDropFlat,
}
