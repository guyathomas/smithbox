//! ER and Nightreign use different layout conventions and share a material model.
pub mod model;

pub fn common_prefix(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(x, y)| x.eq_ignore_ascii_case(y)).count()
}

pub fn parents(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors((!name.is_empty()).then_some(name), |s| {
        let (prefix, _) = s.rsplit_once(if s.ends_with(']') { '[' } else { '_' })?;
        (!prefix.is_empty()).then_some(prefix)
    })
}

pub mod materials;
mod samplers;

pub fn root(game: sb_contract::ProjectType) -> &'static str {
    use sb_contract::ProjectType;
    match game {
        ProjectType::NR => r"W:\CL\data\Target\INTERROOT_win64",
        ProjectType::DB_NT => r"W:\PHX\data\Target\INTERROOT_ounce",
        _ => r"N:\GR\data\INTERROOT_win64",
    }
}
