//! Values in the Windows registry. Elsewhere there are none.

/// Of `HKEY_LOCAL_MACHINE`.
pub(super) fn machine_value(key: &str, name: &str) -> Option<String> {
    imp::read(true, key, name)
}

/// Of `HKEY_CURRENT_USER`.
pub(super) fn user_value(key: &str, name: &str) -> Option<String> {
    imp::read(false, key, name)
}

#[cfg(windows)]
mod imp {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    /// Variables in the text, such as `%UserProfile%`, are filled in by Windows.
    pub fn read(of_machine: bool, key: &str, name: &str) -> Option<String> {
        let root = if of_machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let mut size = 0u32;
        // SAFETY: without a buffer only the size is written
        unsafe { RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, None, Some(&mut size)) }.ok().ok()?;
        // Another program may make it longer in between, and filling in the variables can need more
        let mut buffer = vec![0u16; size as usize / 2 + 1024];
        size = u32::try_from(buffer.len() * 2).ok()?;
        // SAFETY: `size` is the size of the buffer in bytes
        let result = unsafe {
            RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size))
        };
        result.ok().ok()?;
        let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end])).filter(|text| !text.is_empty())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn read(_of_machine: bool, _key: &str, _name: &str) -> Option<String> {
        None
    }
}
