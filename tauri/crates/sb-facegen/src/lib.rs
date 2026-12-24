//! The FaceGen files behind the character creators: the face mesh (TRI), how far each statistical mode moves it (EGM)
//! and shifts its texture (EGT), the sliders (CTL) with their maths ([`solver`]), and which vertex of a game model follows which of the mesh (F2TR).

pub mod ctl;
pub mod egm;
pub mod egt;
pub mod f2tr;
pub mod solver;
pub mod tri;
mod util;

pub use ctl::Ctl;
pub use egm::Egm;
pub use egt::Egt;
pub use f2tr::F2tr;
pub use tri::Tri;
