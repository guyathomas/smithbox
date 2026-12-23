/// How a game reads its cutscenes (MQB).
#[derive(Debug, Clone, Copy)]
pub struct CutsceneRules {
    /// The game refuses files whose header says that names are stored in another way (NR 1428600F4)
    pub plain_names_only: bool,
}
