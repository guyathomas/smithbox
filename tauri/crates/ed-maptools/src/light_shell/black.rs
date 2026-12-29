//! A shell's albedo is one opaque black BC1 block or a blackened copy of an
//! existing BC1 texture. Console textures keep their platform-specific header.
use sb_assets::{
    tpf::{Platform, Texture},
    Tpf,
};
use sb_contract::Result;
use std::sync::Arc;

fn bc1(texture: &Texture) -> Option<usize> {
    let valid = |format| matches!(format, 70..=72);
    if texture.platform != Platform::Pc {
        return valid(texture.header.as_ref()?.dxgi_format).then_some(0);
    }
    let data = &texture.bytes;
    if data.len() < 128 || !data.starts_with(b"DDS ") {
        return None;
    }
    match &data[84..88] {
        b"DXT1" => Some(128),
        b"DX10" if data.len() >= 148 => {
            let format = i32::from_le_bytes(data[128..132].try_into().ok()?);
            valid(format).then_some(148)
        }
        _ => None,
    }
}

fn black_dds() -> Arc<[u8]> {
    let mut dds = [0u8; 136];
    dds[..4].copy_from_slice(b"DDS ");
    for (offset, value) in
        [(4, 124u32), (8, 0x81007), (12, 4), (16, 4), (20, 8), (28, 1), (76, 32), (80, 4), (108, 0x1000)]
    {
        dds[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    dds[84..88].copy_from_slice(b"DXT1");
    dds.into()
}

pub struct Black {
    pub source: usize,
    pub tpf: Tpf,
}

pub fn make(entries: &[(u64, Option<&Tpf>)], name: &str) -> Result<Option<Black>> {
    let mut sorted: Vec<_> = (0..entries.len()).collect();
    sorted.sort_by_key(|&i| entries[i].0);
    for &index in sorted.iter().take(401) {
        let Some(tpf) = entries[index].1 else { continue };
        let Some((mut texture, offset)) =
            tpf.textures.iter().find_map(|texture| Some((texture.clone(), bc1(texture)?)))
        else {
            continue;
        };
        Arc::make_mut(&mut texture.bytes)[offset..].fill(0);
        texture.name = name.to_owned();
        let mut tpf = tpf.clone();
        tpf.textures = vec![texture];
        return Ok(Some(Black { source: index, tpf }));
    }
    for index in sorted.into_iter().take(20) {
        let Some(tpf) = entries[index].1 else { continue };
        if tpf.platform != Platform::Pc {
            return Ok(None);
        }
        let mut tpf = tpf.clone();
        tpf.textures = vec![Texture::from_dds(name, 0, 0, black_dds(), Platform::Pc)?];
        return Ok(Some(Black { source: index, tpf }));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_dds_headers_and_console_bc1_variants() {
        let mut bytes = black_dds().to_vec();
        bytes[84..88].copy_from_slice(b"DX10");
        let mut tex = Texture { bytes: bytes.clone().into(), ..Default::default() };
        assert_eq!(bc1(&tex), None);
        bytes.resize(156, 0x77);
        for format in 69i32..74 {
            bytes[128..132].copy_from_slice(&format.to_le_bytes());
            tex.bytes = bytes.clone().into();
            assert_eq!(bc1(&tex), (70..=72).contains(&format).then_some(148));
        }
        let donor = Tpf { textures: vec![tex], ..Default::default() };
        let entries = [(4, Some(&donor)); 25];
        assert!(make(&entries, "test").unwrap().is_some());
        assert!(make(&[(1, None)], "test").unwrap().is_none());
    }
}
