//! The processes of Windows.

use std::ffi::{c_void, OsString};
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use windows::core::{Owned, HSTRING, PWSTR};
use windows::Win32::Foundation::{HANDLE, HMODULE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
};
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
};
use windows::Win32::System::ProcessStatus::{
    K32EnumProcessModulesEx, K32GetModuleInformation, LIST_MODULES_ALL, MODULEINFO,
};
use windows::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
    PROCESS_CREATE_THREAD, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_VM_OPERATION,
    PROCESS_VM_READ, PROCESS_VM_WRITE,
};

use super::process::{Module, Process, Processes, Region, ThreadOutcome};

pub(super) struct WindowsProcesses;

impl Processes for WindowsProcesses {
    fn find(&self, exe_name: &str) -> Vec<u32> {
        // SAFETY: It takes no pointers. The handle it gives is ours to close.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(|handle| Owned::new(handle)) };
        let Ok(snapshot) = snapshot else { return Vec::new() };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = Vec::new();
        // SAFETY: The snapshot is open, and `entry` is a structure of the size that it says.
        let mut has_entry = unsafe { Process32FirstW(*snapshot, &mut entry) }.is_ok();
        while has_entry {
            if text(&entry.szExeFile).to_string_lossy().eq_ignore_ascii_case(exe_name) {
                found.push(entry.th32ProcessID);
            }
            // SAFETY: As before.
            has_entry = unsafe { Process32NextW(*snapshot, &mut entry) }.is_ok();
        }
        found
    }

    fn open(&self, id: u32) -> Result<Arc<dyn Process>, u32> {
        let rights = PROCESS_CREATE_THREAD
            | PROCESS_VM_OPERATION
            | PROCESS_VM_READ
            | PROCESS_VM_WRITE
            | PROCESS_QUERY_INFORMATION
            // To see that it ended
            | PROCESS_SYNCHRONIZE;
        // SAFETY: It takes no pointers. The handle it gives is ours to close.
        let handle = unsafe { OpenProcess(rights, false, id).map(|handle| Owned::new(handle)) }.map_err(number)?;
        let file = file_of(*handle).map_err(number)?;
        let module = module_of(*handle)?;
        let exe_name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let version = version_of(&file).unwrap_or_else(|| "0.0.0.0".to_owned());
        Ok(Arc::new(OpenedProcess {
            handle: Opened(handle),
            id,
            exe_name,
            version,
            module,
            unfinished: Mutex::default(),
        }))
    }
}

struct OpenedProcess {
    handle: Opened,
    id: u32,
    exe_name: String,
    version: String,
    module: Module,
    /// Threads that didn't end in time.
    unfinished: Mutex<Vec<Opened>>,
}

struct Opened(Owned<HANDLE>);

// SAFETY: A handle to a process or a thread is a number that is valid on every thread, and Windows orders the calls that use it.
unsafe impl Send for Opened {}
// SAFETY: As above. Nothing here changes the number.
unsafe impl Sync for Opened {}

impl OpenedProcess {
    fn handle(&self) -> HANDLE {
        *self.handle.0
    }
}

impl Process for OpenedProcess {
    fn id(&self) -> u32 {
        self.id
    }
    fn exe_name(&self) -> &str {
        &self.exe_name
    }
    fn version(&self) -> &str {
        &self.version
    }
    fn module(&self) -> Module {
        self.module
    }

    fn has_ended(&self) -> bool {
        // SAFETY: The handle is open and may be waited for.
        unsafe { WaitForSingleObject(self.handle(), 0) == WAIT_OBJECT_0 }
    }

    fn read(&self, address: u64, buffer: &mut [u8]) -> bool {
        let mut read = 0;
        // SAFETY: Windows writes at most the length of the buffer into it. The address is of the other process: a wrong one is
        // an error, not a fault here.
        let result = unsafe {
            ReadProcessMemory(
                self.handle(),
                address as *const c_void,
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                Some(&mut read),
            )
        };
        result.is_ok() && read == buffer.len()
    }

    fn write(&self, address: u64, bytes: &[u8]) -> bool {
        let mut written = 0;
        // SAFETY: Windows only reads `bytes`. The address is of the other process: a wrong one is an error, not a fault here.
        let result = unsafe {
            WriteProcessMemory(
                self.handle(),
                address as *const c_void,
                bytes.as_ptr().cast(),
                bytes.len(),
                Some(&mut written),
            )
        };
        result.is_ok() && written == bytes.len()
    }

    fn region(&self, address: u64) -> Option<Region> {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let size = size_of::<MEMORY_BASIC_INFORMATION>();
        // SAFETY: `info` is a structure of the size that is given. The address is only asked about.
        let written = unsafe { VirtualQueryEx(self.handle(), Some(address as *const c_void), &mut info, size) };
        (written == size).then_some(Region {
            base: info.BaseAddress as u64,
            size: info.RegionSize as u64,
            state: info.State.0,
            kind: info.Type.0,
            protect: info.Protect.0,
        })
    }

    fn allocate(&self, size: usize, executable: bool) -> Option<u64> {
        let protection = if executable { PAGE_EXECUTE_READWRITE } else { PAGE_READWRITE };
        // SAFETY: It makes new memory in the other process, at a place that is free there.
        let address = unsafe { VirtualAllocEx(self.handle(), None, size, MEM_COMMIT | MEM_RESERVE, protection) };
        (!address.is_null()).then_some(address as u64)
    }

    fn free(&self, address: u64) {
        // SAFETY: It frees memory of the other process, not of this one. The caller answers for nothing there using it.
        // A release takes a size of 0. When it fails, the process has ended and so has its memory.
        let _ = unsafe { VirtualFreeEx(self.handle(), address as *mut c_void, 0, MEM_RELEASE) };
    }

    fn run_thread(&self, start: u64, timeout: Duration) -> ThreadOutcome {
        // SAFETY: An address and the pointer to a function that is called from outside have the same size, and 0 is None. The
        // function is only called in the other process, where the caller has put it.
        let start = unsafe {
            std::mem::transmute::<usize, Option<unsafe extern "system" fn(*mut c_void) -> u32>>(start as usize)
        };
        // SAFETY: The handle allows it, and there are no attributes, parameter or id to point to. The handle it gives is ours
        // to close.
        let thread = unsafe {
            CreateRemoteThread(self.handle(), None, 0, start, None, 0, None).map(|handle| Owned::new(handle))
        };
        let thread = match thread {
            Ok(thread) => thread,
            Err(error) => return ThreadOutcome::NotStarted(number(error)),
        };
        // u32::MAX would be without end
        let timeout = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX).min(u32::MAX - 1);
        // SAFETY: The handle is open and may be waited for.
        if unsafe { WaitForSingleObject(*thread, timeout) } != WAIT_OBJECT_0 {
            self.unfinished.lock().push(Opened(thread));
            return ThreadOutcome::TimedOut;
        }
        let mut code = 0;
        // SAFETY: The handle is open, and `code` takes the number.
        let _ = unsafe { GetExitCodeThread(*thread, &mut code) };
        ThreadOutcome::Finished(code)
    }

    fn has_unfinished_thread(&self) -> bool {
        let mut unfinished = self.unfinished.lock();
        // SAFETY: The handles are open and may be waited for.
        unfinished.retain(|thread| unsafe { WaitForSingleObject(*thread.0, 0) } != WAIT_OBJECT_0);
        !unfinished.is_empty()
    }
}

/// The error as `GetLastError` gives it, where it is one.
fn number(error: windows::core::Error) -> u32 {
    let code = error.code().0.cast_unsigned();
    // HRESULT_FROM_WIN32
    if code >> 16 == 0x8007 {
        code & 0xFFFF
    } else {
        code
    }
}

fn text(units: &[u16]) -> OsString {
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    OsString::from_wide(&units[..end])
}

/// The program that a process was started from.
fn file_of(process: HANDLE) -> windows::core::Result<PathBuf> {
    // The longest path there is
    let mut path = vec![0; 0x8000];
    let mut length = path.len() as u32;
    // SAFETY: `path` has room for `length` units, and Windows puts in how many it wrote.
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length)? };
    Ok(text(&path).into())
}

/// Where the program itself was loaded to: it is the first of its modules.
fn module_of(process: HANDLE) -> Result<Module, u32> {
    let mut module = HMODULE::default();
    let mut needed = 0;
    let mut info = MODULEINFO::default();
    // SAFETY: Each structure is as large as the size that is given with it. More modules than there is room for aren't
    // written.
    let is_known = unsafe {
        K32EnumProcessModulesEx(process, &mut module, size_of::<HMODULE>() as u32, &mut needed, LIST_MODULES_ALL.0)
            .as_bool()
            && K32GetModuleInformation(process, module, &mut info, size_of::<MODULEINFO>() as u32).as_bool()
    };
    match is_known {
        true => Ok(Module { base: info.lpBaseOfDll as u64, size: info.SizeOfImage }),
        // Such as 299 when it has only just started
        false => Err(number(windows::core::Error::from_thread())),
    }
}

/// The numbers of the file version, which are there in any language.
fn version_of(file: &Path) -> Option<String> {
    let file = HSTRING::from(file);
    // SAFETY: The path ends with a 0, and no handle is asked for.
    let size = unsafe { GetFileVersionInfoSizeW(&file, None) };
    let mut data = vec![0_u8; size as usize];
    // SAFETY: `data` has the size that is given.
    unsafe { GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let mut value = std::ptr::null_mut();
    let mut length = 0;
    // SAFETY: `data` was filled by the call before.
    let is_there =
        unsafe { VerQueryValueW(data.as_ptr().cast(), windows::core::w!("\\"), &mut value, &mut length).as_bool() };
    if !is_there || value.is_null() || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    // SAFETY: It points at a whole structure inside `data`, which is still there. It may not be aligned.
    let info = unsafe { value.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    let parts = [info.dwFileVersionMS, info.dwFileVersionLS].map(|part| (part >> 16, part & 0xFFFF));
    let [(major, minor), (build, revision)] = parts;
    Some(format!("{major}.{minor}.{build}.{revision}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_of_a_file() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let version = version_of(&system.join("kernel32.dll")).unwrap();
        let parts: Vec<u32> = version.split('.').map(|part| part.parse().unwrap()).collect();
        // Windows 7 is 6.1
        assert!(parts.len() == 4 && parts[0] >= 6, "{version}");
        assert_eq!(version_of(&std::env::current_exe().unwrap()), None);
        assert_eq!(version_of(Path::new("no such file")), None);
    }
}
