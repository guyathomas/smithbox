use std::time::Duration;

use parking_lot::Mutex;
use sb_contract::{AppError, Result};

use super::game::{Code, Game};
use super::link::{Activity, GameLink, Operation};
use super::offsets::{CharacterOffsets, Field, OffsetGroups};
use super::pattern::offset;
use super::process::ThreadOutcome;

const TIMEOUT: Duration = Duration::from_secs(30);
/// The size of each piece of memory in the game, and where the name is in it.
const BUFFER: usize = 0x1000;
const NAME_AT: usize = 0x100;

/// How the reload of a character is asked for in the attached game (`CharacterReload.cs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CharacterReload {
    world_chr_man: u64,
    method: Method,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Method {
    /// The game's own RequestReloadChr is called. It copies the name.
    Call {
        function: u64,
        /// 0 when it wasn't found.
        player_flag: u64,
    },
    /// The function was stripped from the game, so a request is put into the list of WorldChrMan as it would do it.
    Queue { fields: ReloadList, crash_patch: u64, patch: Vec<u8> },
}

/// Fields of WorldChrMan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReloadList {
    list: i32,
    count: i32,
    timer: i32,
}

/// A text with its arguments. The words come from the link.
type Texts<'a> = &'a dyn Fn(&str, &[&str]) -> String;

impl CharacterReload {
    /// Looks through all of the game's code, so this is done once for each process.
    fn find(game: &Game, offsets: &OffsetGroups<CharacterOffsets>, text: Texts) -> Result<Self> {
        let version = game.version();
        let groups = offsets.for_version(version);
        let group = groups.first().ok_or_else(|| AppError::unsupported(text(NO_OFFSETS, &[])))?;
        let known = group.exe_version.as_str();
        if known != version {
            let message = text("COMMON_CharacterReloader_Warning_Version_Not_Listed", &[version, known]);
            tracing::warn!("{message}");
        }
        let code = game.code();
        let error = |key| AppError::refused(text(key, &[]));

        let world_chr_man = target(&code, &group.world_chr_man_aob, &group.world_chr_man_aob_relative_offset)
            .ok_or_else(|| error("COMMON_CharacterReloader_Error_WorldChrMan_Not_Found"))?;
        let method = if group.method.is("Call") {
            let aob = match group.request_function_aob.is_blank() {
                true => &group.world_chr_man_aob,
                false => &group.request_function_aob,
            };
            let function = target(&code, aob, &group.request_function_aob_relative_offset)
                .ok_or_else(|| error("COMMON_CharacterReloader_Error_Request_Function_Not_Found"))?;
            let flag = target(&code, &group.player_reload_flag_aob, &group.player_reload_flag_aob_relative_offset);
            // Without it other characters are still reloaded
            if flag.is_none() && !group.player_reload_flag_aob.is_blank() {
                tracing::warn!("{}", text("COMMON_CharacterReloader_Warning_Player_Flag_Not_Found", &[]));
            }
            Method::Call { function, player_flag: flag.unwrap_or(0) }
        } else {
            let fields = || {
                Some(ReloadList {
                    list: group.reload_list_offset.hex()?,
                    count: group.reload_count_offset.hex()?,
                    timer: group.reload_timer_offset.hex()?,
                })
            };
            let (true, Some(fields), Some(patch)) =
                (group.method.is("Queue"), fields(), group.crash_patch_bytes.bytes())
            else {
                return Err(AppError::invalid(text("COMMON_CharacterReloader_Error_Invalid_Offsets", &[known])));
            };
            let crash_patch = before_end(&code, &group.crash_patch_aob, &group.crash_patch_dist_from_end_of_aob)
                .ok_or_else(|| error("COMMON_CharacterReloader_Error_Crash_Patch_Not_Found"))?;
            Method::Queue { fields, crash_patch, patch }
        };
        let found = Self { world_chr_man, method };
        tracing::info!("{}", found.describe(known, text));
        Ok(found)
    }

    fn describe(&self, version: &str, text: Texts) -> String {
        let hex = |address: u64| if address == 0 { "-".to_owned() } else { format!("{address:X}") };
        let (function, flag, patch) = match self.method {
            Method::Call { function, player_flag } => (function, player_flag, 0),
            Method::Queue { crash_patch, .. } => (0, 0, crash_patch),
        };
        let addresses = [self.world_chr_man, function, flag, patch].map(hex);
        let [world, function, flag, patch] = &addresses;
        text("COMMON_CharacterReloader_Log_Resolved", &[version, world, function, flag, patch])
    }

    /// Has the game reload every character with this name. It does so a moment after the thread has finished.
    fn request(&self, game: &Game, name: &str) -> Result<ThreadOutcome> {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        // The memory is zero, which ends the name
        if name.is_empty() || name.len() > BUFFER - NAME_AT - 2 {
            return Err(AppError::invalid("This can't be the name of a character"));
        }
        match &self.method {
            Method::Call { function, player_flag } => self.call(game, *function, *player_flag, &name),
            Method::Queue { fields, crash_patch, patch } => self.queue(game, *fields, *crash_patch, patch, &name),
        }
    }

    fn call(&self, game: &Game, function: u64, player_flag: u64, name: &[u8]) -> Result<ThreadOutcome> {
        let buffers = game.buffers();
        let code = buffers.allocate(BUFFER, true)?;
        let name_at = code + NAME_AT as u64;
        game.write(name_at, name)?;
        game.write(code, &call_code(player_flag, self.world_chr_man, name_at, function))?;
        Ok(buffers.run_thread(code, TIMEOUT))
    }

    fn queue(
        &self,
        game: &Game,
        fields: ReloadList,
        crash_patch: u64,
        patch: &[u8],
        name: &[u8],
    ) -> Result<ThreadOutcome> {
        let buffers = game.buffers();
        let code = buffers.allocate(BUFFER, true)?;
        // The game reads the request when its timer runs out, well after the thread is done, and doesn't say when it is
        // finished with it. One page stays for each reload; freeing it crashes the game.
        let node = buffers.allocate_for_good(BUFFER, true)?;

        // A node of a std::list: next +0, previous +8, both set by the code. The name is a std::wstring at +58, whose text
        // is elsewhere when its capacity (+70) is 8 or more.
        let name_at = node + NAME_AT as u64;
        game.write(node + 0x58, &name_at.to_le_bytes())?;
        game.write(node + 0x70, &[0x1F])?;
        game.write(name_at, name)?;

        // Afterwards the game frees the request with its own allocator, which would crash as it isn't from there. With this it
        // frees null instead (mov rdx,rbx becomes xor rdx,rdx). It has to be there before the request is.
        game.write(crash_patch, patch)?;
        game.write(code, &queue_code(node, self.world_chr_man, fields))?;
        Ok(buffers.run_thread(code, TIMEOUT))
    }
}

/// Characters are reloaded in one game at a time, whichever project asks: two projects of the same game have a connection
/// each, but the game has one list of requests. Inside are the games with a thread that didn't finish in time.
#[derive(Default)]
struct Reloading(Mutex<Vec<Game>>);

/// The address that the first match of the pattern refers to.
fn target(code: &Code, aob: &Field, relative: &Field) -> Option<u64> {
    let relative = relative.relative()?;
    code.first(&aob.pattern()?)?.target(relative)
}

/// The address some bytes in front of the end of the first match.
fn before_end(code: &Code, aob: &Field, distance: &Field) -> Option<u64> {
    let distance = distance.hex()?;
    let found = code.first(&aob.pattern()?)?;
    Some(offset(found.address + found.bytes.len() as u64, distance.wrapping_neg()))
}

/// Calls `RequestReloadChr(WorldChrMan, name)`, with the flag set that the game wants for the player's character.
fn call_code(player_flag: u64, world_chr_man: u64, name: u64, function: u64) -> Vec<u8> {
    let mut code = Vec::new();
    code.extend([0x53]); // push rbx
    code.extend([0x56]); // push rsi
    code.extend([0x48, 0x83, 0xEC, 0x28]); // sub rsp,28h (keeps the stack at 16 bytes for the call)
    code.extend([0x48, 0xBB]); // mov rbx,player_flag (0: none)
    code.extend(player_flag.to_le_bytes());
    code.extend([0x48, 0x85, 0xDB]); // test rbx,rbx
    code.extend([0x74, 0x06]); // je +6
    code.extend([0x40, 0x8A, 0x33]); // mov sil,[rbx] (as it was)
    code.extend([0xC6, 0x03, 0x01]); // mov byte ptr [rbx],1
    code.extend([0x48, 0xB8]); // mov rax,world_chr_man
    code.extend(world_chr_man.to_le_bytes());
    code.extend([0x48, 0x8B, 0x08]); // mov rcx,[rax]
    code.extend([0x48, 0xBA]); // mov rdx,name
    code.extend(name.to_le_bytes());
    code.extend([0x48, 0xB8]); // mov rax,function
    code.extend(function.to_le_bytes());
    code.extend([0xFF, 0xD0]); // call rax
    code.extend([0x48, 0x85, 0xDB]); // test rbx,rbx
    code.extend([0x74, 0x03]); // je +3
    code.extend([0x40, 0x88, 0x33]); // mov [rbx],sil
    code.extend([0x48, 0x83, 0xC4, 0x28]); // add rsp,28h
    code.extend([0x5E]); // pop rsi
    code.extend([0x5B]); // pop rbx
    code.extend([0xC3]); // ret
    code
}

/// Appends the node to the list (`std::list::push_back`), so that requests for several characters wait in line, then counts
/// it and sets the timer after which the game looks at the list.
fn queue_code(node: u64, world_chr_man: u64, fields: ReloadList) -> Vec<u8> {
    let mut code = Vec::new();
    code.extend([0x48, 0xBB]); // mov rbx,node
    code.extend(node.to_le_bytes());
    code.extend([0x48, 0xB9]); // mov rcx,world_chr_man
    code.extend(world_chr_man.to_le_bytes());
    code.extend([0x48, 0x8B, 0x09]); // mov rcx,[rcx]
    code.extend([0x48, 0x8B, 0x91]); // mov rdx,[rcx+list] (the list's head)
    code.extend(fields.list.to_le_bytes());
    code.extend([0x48, 0x8B, 0x42, 0x08]); // mov rax,[rdx+08] (its last node)
    code.extend([0x48, 0x89, 0x13]); // mov [rbx],rdx
    code.extend([0x48, 0x89, 0x43, 0x08]); // mov [rbx+08],rax
    code.extend([0x48, 0x89, 0x18]); // mov [rax],rbx
    code.extend([0x48, 0x89, 0x5A, 0x08]); // mov [rdx+08],rbx
    code.extend([0x48, 0xFF, 0x81]); // inc qword ptr [rcx+count]
    code.extend(fields.count.to_le_bytes());
    code.extend([0xC7, 0x81]); // mov [rcx+timer],10.0
    code.extend(fields.timer.to_le_bytes());
    code.extend(10.0_f32.to_le_bytes());
    code.extend([0xC3]); // ret
    code
}

const NO_OFFSETS: &str = "COMMON_CharacterReloader_Error_No_Offsets";
const FAILED: &str = "COMMON_CharacterReloader_Error_Failed_Hot_Reload";

impl GameLink {
    /// Whether characters of this game can be reloaded (`Assets/Character Reloader`). Reads the offsets the first time.
    pub fn offers_character_reload(&self) -> bool {
        !self.character_offsets().is_empty()
    }

    /// Not done when another project is still reloading one after this time.
    pub(super) fn reload_character(&self, name: &str, wait: Duration) -> Option<Result<()>> {
        let reloading = self.shared().get::<Reloading>();
        // Before the link, or this project's other tools would wait for the other project
        let mut unfinished = reloading.0.try_lock_for(wait)?;
        let reloaded = self.reload_character_in(&mut unfinished, name);
        if reloaded.is_ok() {
            tracing::info!("{}", self.text("COMMON_CharacterReloader_Log_Reloaded_Character", &[name]));
        }
        Some(reloaded)
    }

    fn reload_character_in(&self, unfinished: &mut Vec<Game>, name: &str) -> Result<()> {
        let text = |key: &str, arguments: &[&str]| self.text(key, arguments);
        let offsets = self.character_offsets();
        if offsets.is_empty() {
            return Err(AppError::unsupported(text(NO_OFFSETS, &[])));
        }
        let mut access = self.lock();
        if let Err(error) = access.attach() {
            let message = text("COMMON_CharacterReloader_Error_Failed_Game_Process", &[]);
            return Err(AppError { message, ..error.clone() }.with_details(error.message));
        }
        let (game, reload) = access.characters(|game| CharacterReload::find(game, offsets, &text))?;
        // What isn't in the user's language is for the log
        let failed =
            |error: AppError| AppError { message: text(FAILED, &[]), ..error.clone() }.with_details(error.message);
        // It is only there once a world is loaded
        if game.read_pointer(reload.world_chr_man).map_err(failed)? == 0 {
            return Err(AppError::refused(text("COMMON_CharacterReloader_Error_WorldChrMan_Not_Loaded", &[])));
        }
        // It is suspended, or hangs. Its threads would all change the list at the same time once it goes on
        unfinished.retain(|game| !game.process().has_ended() && game.process().has_unfinished_thread());
        if unfinished.iter().any(|other| other.process().id() == game.process().id()) {
            return Err(failed(AppError::refused("The game hasn't finished an earlier request yet")));
        }
        match reload.request(game, name).map_err(failed)? {
            ThreadOutcome::Finished(_) => Ok(()),
            ThreadOutcome::TimedOut => {
                unfinished.push(game.again());
                Err(failed(AppError::refused("The game didn't finish the request within 30 seconds")))
            }
            ThreadOutcome::NotStarted(error) => {
                Err(failed(AppError::refused(format!("The game didn't start a thread (error {error})"))))
            }
        }
    }
}

impl Operation {
    /// Has the game reload its characters with these names, such as `c1000`. The first one that fails ends it, as the
    /// reason is the same for all. `check` is asked before each, and during the wait for a reload of another project.
    pub fn reload_characters<'a>(
        &self,
        names: impl IntoIterator<Item = &'a str>,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        self.show(Activity::ReloadingCharacters, || {
            for name in names {
                loop {
                    check()?;
                    if let Some(reloaded) = self.link().reload_character(name, Duration::from_millis(200)) {
                        break reloaded?;
                    }
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written down from the arrays in `CharacterReload.cs`, with the addresses where its `Array.Copy` puts them.
    #[test]
    fn the_code_is_that_of_the_csharp_program() {
        let call =
            call_code(0x1122_3344_5566_7788, 0x0000_7FF6_0102_0304, 0x0000_0215_AABB_0100, 0x0000_0001_40F1_15E9);
        #[rustfmt::skip]
        let expected = [
            0x53, 0x56, 0x48, 0x83, 0xEC, 0x28, 0x48, 0xBB, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
            0x48, 0x85, 0xDB, 0x74, 0x06, 0x40, 0x8A, 0x33, 0xC6, 0x03, 0x01, 0x48, 0xB8, 0x04, 0x03, 0x02,
            0x01, 0xF6, 0x7F, 0x00, 0x00, 0x48, 0x8B, 0x08, 0x48, 0xBA, 0x00, 0x01, 0xBB, 0xAA, 0x15, 0x02,
            0x00, 0x00, 0x48, 0xB8, 0xE9, 0x15, 0xF1, 0x40, 0x01, 0x00, 0x00, 0x00, 0xFF, 0xD0, 0x48, 0x85,
            0xDB, 0x74, 0x03, 0x40, 0x88, 0x33, 0x48, 0x83, 0xC4, 0x28, 0x5E, 0x5B, 0xC3,
        ];
        assert_eq!(call, expected);
        // Where the C# program puts the addresses
        assert_eq!([8, 29, 42, 52].map(|at| call[at]), [0x88, 0x04, 0x00, 0xE9]);

        let fields = ReloadList { list: 0x1_E678, count: 0x1_E680, timer: -8 };
        let queue = queue_code(0x0000_0215_AABB_0000, 0x0000_7FF6_0102_0304, fields);
        #[rustfmt::skip]
        let expected = [
            0x48, 0xBB, 0x00, 0x00, 0xBB, 0xAA, 0x15, 0x02, 0x00, 0x00, 0x48, 0xB9, 0x04, 0x03, 0x02, 0x01,
            0xF6, 0x7F, 0x00, 0x00, 0x48, 0x8B, 0x09, 0x48, 0x8B, 0x91, 0x78, 0xE6, 0x01, 0x00, 0x48, 0x8B,
            0x42, 0x08, 0x48, 0x89, 0x13, 0x48, 0x89, 0x43, 0x08, 0x48, 0x89, 0x18, 0x48, 0x89, 0x5A, 0x08,
            0x48, 0xFF, 0x81, 0x80, 0xE6, 0x01, 0x00, 0xC7, 0x81, 0xF8, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x20,
            0x41, 0xC3,
        ];
        assert_eq!(queue, expected);
        assert_eq!([26, 51, 57].map(|at| queue[at]), [0x78, 0x80, 0xF8]);
    }
}
