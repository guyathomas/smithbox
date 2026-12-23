undef $/; $_ = <STDIN>;
s{    let mut renamed: HashMap<&str, String> = HashMap::new\(\);\n.*?    let mut out = String::with_capacity}{    let mut renamed: HashMap<&str, String> = HashMap::new();
    let mut everywhere = Taken::default();
    let mut free = FreeNames { reserved, by_base: HashMap::new() };
    for (_, name, base) in file_wide {
        renamed.insert(name, everywhere.unique(&base, &mut free));
    }

    let mut free = FreeNames { reserved: free.reserved, by_base: HashMap::new() };
    free.reserved.extend(everywhere.names.iter().map(String::as_str));
    let mut groups: HashMap<usize, Taken> = HashMap::new();
    for (uses, name, base) in in_statements {
        // Every occurrence must sit in one statement; otherwise leave the name alone
        let Some(group) = group_of(&parse, uses[0]) else { continue };
        if uses.iter().any(|&i| group_of(&parse, i) != Some(group)) {
            continue;
        }
        renamed.insert(name, groups.entry(group).or_default().unique(&base, &mut free));
    }

    let mut out = String::with_capacity}s or die;
s{/// The new names in one top-level statement.*?\nstruct Tokens}{/// The names that can be made from a base (itself, then with the numbers from 2) and that nothing else in the file has.
/// They are kept for all statements, or each would try all the reserved ones again.
struct FreeNames<'a> {
    reserved: HashSet<&'a str>,
    /// How many were tried for each base, and the free ones among them
    by_base: HashMap<String, (usize, Vec<String>)>,
}

impl FreeNames<'_> {
    fn get(&mut self, base: &str, index: usize) -> String {
        let (tried, free) = self.by_base.entry(base.to_owned()).or_default();
        loop {
            if let Some(name) = free.get(index) {
                return name.clone();
            }
            *tried += 1;
            let name = if *tried == 1 { base.to_owned() } else { format!("{base}{tried}") };
            if !self.reserved.contains(name.as_str()) {
                free.push(name);
            }
        }
    }
}

/// The new names in one top-level statement, or those of the main chunk
#[derive(Default)]
struct Taken {
    names: HashSet<String>,
    /// How many of a base's free names were tried here
    tried: HashMap<String, usize>,
}

impl Taken {
    /// The base's first name that is free and not taken yet
    fn unique(&mut self, base: &str, free: &mut FreeNames) -> String {
        let tried = self.tried.entry(base.to_owned()).or_default();
        loop {
            let name = free.get(base, *tried);
            *tried += 1;
            if self.names.insert(name.clone()) {
                return name;
            }
        }
    }
}

struct Tokens}s or die;
print;
