//! The memory and the code that the calls into a game need (`SoulsMemoryHandler.cs`). The code is x64: no game with a
//! known function is older.

use super::offsets::{ItemGive, ItemLayout};

/// The size of an item's descriptor in Nightreign, and of the memory for its row.
pub const DESCRIPTOR: usize = 0x50;
/// Where the first descriptor is in the table.
pub const FIRST_DESCRIPTOR: usize = 8;

/// One item as the game takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GivenItem {
    /// With what the kind of item and the upgrade add to the ID of its row.
    pub id: i32,
    pub quantity: i32,
    /// -1 for all of it.
    pub durability: i32,
    /// -1 for none.
    pub gem: i32,
}

/// What a function is given first, before the items themselves are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Call { function: u64, rcx: u64, rdx: u64 },
    Write { address: u64, value: i32 },
}

fn put<const N: usize>(bytes: &mut [u8], at: usize, value: [u8; N]) {
    bytes[at..at + N].copy_from_slice(&value);
}

/// The items for one call, no more than [`ItemGive::most`].
pub fn item_table(give: &ItemGive, items: &[GivenItem]) -> Vec<u8> {
    let last = |item: &GivenItem| match give.layout {
        ItemLayout::Durability => (item.durability, None),
        ItemLayout::Gem => (-1, Some(item.gem)),
        ItemLayout::Source => (-1, Some(give.source)),
        ItemLayout::Basic | ItemLayout::Descriptor => (-1, None),
    };
    let size = match give.layout {
        ItemLayout::Descriptor => return descriptor_table(give.most, items),
        ItemLayout::Gem | ItemLayout::Source => 16,
        ItemLayout::Durability | ItemLayout::Basic => 12,
    };
    let count = if give.layout == ItemLayout::Durability { items.len() } else { give.most };
    let mut table = vec![0; 4 + count * size];
    put(&mut table, 0, (items.len() as i32).to_le_bytes());
    for (item, entry) in items.iter().zip(table[4..].chunks_exact_mut(size)) {
        let (third, fourth) = last(item);
        put(entry, 0, item.id.to_le_bytes());
        put(entry, 4, item.quantity.to_le_bytes());
        put(entry, 8, third.to_le_bytes());
        if let Some(fourth) = fourth {
            put(entry, 12, fourth.to_le_bytes());
        }
    }
    table
}

/// Descriptors as the constructor of the game makes them (nightreign.exe 1406C0C10 and 14056DED0), with the ID and the
/// number. What is behind them has to be 0.
fn descriptor_table(most: usize, items: &[GivenItem]) -> Vec<u8> {
    let mut table = vec![0; (FIRST_DESCRIPTOR + most * DESCRIPTOR).max(0x100)];
    table[0] = items.len() as u8;
    for (item, entry) in items.iter().zip(table[FIRST_DESCRIPTOR..].as_chunks_mut::<DESCRIPTOR>().0) {
        entry[..0x1C].fill(0xFF);
        entry[0x1F] = 0xFF;
        entry[0x28..0x40].fill(0xFF);
        put(entry, 0x48, 0xFFFF_0000_u32.to_le_bytes());
        put(entry, 0, item.id.to_le_bytes());
        put(entry, 0x48, (item.quantity.clamp(0, u16::MAX.into()) as u16).to_le_bytes());
    }
    table
}

/// What the function writes how it went into. It begins with -1 where the game's own code does that.
pub fn status(layout: ItemLayout) -> [u8; 16] {
    let mut status = [0; 16];
    if matches!(layout, ItemLayout::Gem | ItemLayout::Descriptor) {
        status[..4].fill(0xFF);
    }
    status
}

/// Where everything for a call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiveCall<'a> {
    pub function: u64,
    /// Of the pointer to the manager.
    pub manager: u64,
    pub table: u64,
    pub status: u64,
    pub r9: i64,
    /// No more than [`MOST_ARGUMENTS`](super::offsets::MOST_ARGUMENTS).
    pub stack: &'a [i64],
    pub steps: &'a [Step],
}

struct Code(Vec<u8>);

impl Code {
    fn add(&mut self, bytes: &[u8]) {
        self.0.extend(bytes);
    }

    /// An instruction with a number of 8 bytes in it.
    fn wide(&mut self, instruction: &[u8], value: u64) {
        self.add(instruction);
        self.add(&value.to_le_bytes());
    }

    fn call(&mut self, function: u64) {
        self.wide(&[0x48, 0xB8], function); // mov rax, function
        self.add(&[0xFF, 0xD0]); // call rax
    }
}

/// Runs the steps, then `function(*manager, table, status, r9, stack..)`.
pub fn give_code(call: &GiveCall) -> Vec<u8> {
    // The shadow space and the arguments, with the stack at 16 bytes for the call. A thread begins 8 bytes off that
    let frame = 0x20 + 8 * call.stack.len();
    let frame = (frame + usize::from(!(frame + 8).is_multiple_of(16)) * 8) as u8;
    let mut code = Code(Vec::new());
    code.add(&[0x48, 0x83, 0xEC, frame]); // sub rsp, frame
                                          // The steps come first, since a function may use the place of its caller's arguments
    for step in call.steps {
        match *step {
            Step::Write { address, value } => {
                code.wide(&[0x48, 0xB8], address); // mov rax, address
                code.add(&[0xC7, 0x00]); // mov dword ptr [rax], value
                code.add(&value.to_le_bytes());
            }
            Step::Call { function, rcx, rdx } => {
                code.wide(&[0x48, 0xB9], rcx); // mov rcx, imm64
                code.wide(&[0x48, 0xBA], rdx); // mov rdx, imm64
                code.call(function);
            }
        }
    }
    for (index, argument) in call.stack.iter().enumerate() {
        code.wide(&[0x48, 0xB8], argument.cast_unsigned()); // mov rax, argument
        code.add(&[0x48, 0x89, 0x44, 0x24, 0x20 + 8 * index as u8]); // mov [rsp+20h+8i], rax
    }
    code.wide(&[0x48, 0xB9], call.manager); // mov rcx, manager
    code.add(&[0x48, 0x8B, 0x09]); // mov rcx, [rcx]
    code.wide(&[0x48, 0xBA], call.table); // mov rdx, table
    code.wide(&[0x49, 0xB8], call.status); // mov r8, status
    match call.r9 {
        0 => code.add(&[0x45, 0x31, 0xC9]),                 // xor r9d, r9d
        r9 => code.wide(&[0x49, 0xB9], r9.cast_unsigned()), // mov r9, imm64
    }
    code.call(call.function);
    code.add(&[0x48, 0x83, 0xC4, frame]); // add rsp, frame
    code.add(&[0xC3]); // ret
    code.0
}

/// `function(character, id, flag)`, with the number in xmm2 too if there is one.
pub fn sp_effect_code(function: u64, character: u64, id: i32, flag: i32, xmm2: Option<f32>) -> Vec<u8> {
    let mut code = Code(Vec::new());
    code.add(&[0x48, 0x83, 0xEC, 0x28]); // sub rsp, 28h
    code.wide(&[0x48, 0xB9], character); // mov rcx, character
    code.add(&[0xBA]); // mov edx, id
    code.add(&id.to_le_bytes());
    code.add(&[0x41, 0xB8]); // mov r8d, flag
    code.add(&flag.to_le_bytes());
    if let Some(number) = xmm2 {
        code.add(&[0xB8]); // mov eax, number
        code.add(&number.to_le_bytes());
        code.add(&[0x66, 0x0F, 0x6E, 0xD0]); // movd xmm2, eax
    }
    code.call(function);
    code.add(&[0x48, 0x83, 0xC4, 0x28]); // add rsp, 28h
    code.add(&[0xC3]); // ret
    code.0
}
