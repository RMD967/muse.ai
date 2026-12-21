//! Icono Tonakayo + Jolly (v0.6.4): el workflow de release restaura un
//! icono base viejo y regenera `icons/` antes de compilar, y los PNG
//! binarios no viajan por la Contents API. Por eso el icono aprobado
//! va embebido en `icons.b64.txt` (texto) y este build script lo
//! escribe en `icons/` durante la compilación, antes del bundling,
//! para que el DMG lleve el icono nuevo sin tocar el workflow.

fn b64_decode(input: &str) -> Vec<u8> {
    fn val(c: u8) -> u8 {
        match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    }
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        let mut n: u32 = 0;
        for &c in chunk {
            n = (n << 6) | val(c) as u32;
        }
        n <<= 6 * (4 - chunk.len());
        out.push((n >> 16) as u8);
        if pad < 2 && chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 && chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

fn write_icons() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    let icons_dir = std::path::Path::new(&manifest).join("icons");
    let _ = std::fs::create_dir_all(&icons_dir);
    let data = include_str!("icons.b64.txt");
    let mut pngs: std::collections::HashMap<u32, Vec<u8>> = std::collections::HashMap::new();
    for line in data.lines() {
        if let Some((size, b64)) = line.split_once(':') {
            if let Ok(size) = size.parse::<u32>() {
                pngs.insert(size, b64_decode(b64));
            }
        }
    }
    let write = |name: &str, size: u32| {
        if let Some(png) = pngs.get(&size) {
            let _ = std::fs::write(icons_dir.join(name), png);
        }
    };
    write("32x32.png", 32);
    write("128x128.png", 128);
    write("128x128@2x.png", 256);
    write("icon.png", 1024);
    // icon.icns: contenedor con los PNG por tamaño.
    let entries: [(&[u8; 4], u32); 7] = [
        (b"ic11", 32),
        (b"ic07", 128),
        (b"ic13", 256),
        (b"ic08", 256),
        (b"ic14", 512),
        (b"ic09", 512),
        (b"ic10", 1024),
    ];
    let mut body: Vec<u8> = Vec::new();
    for (kind, size) in entries {
        if let Some(png) = pngs.get(&size) {
            body.extend_from_slice(kind);
            body.extend_from_slice(&((png.len() + 8) as u32).to_be_bytes());
            body.extend_from_slice(png);
        }
    }
    if !body.is_empty() {
        let mut icns: Vec<u8> = Vec::new();
        icns.extend_from_slice(b"icns");
        icns.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
        icns.extend_from_slice(&body);
        let _ = std::fs::write(icons_dir.join("icon.icns"), icns);
    }
    // icon.ico (Windows NSIS/MSI): contenedor ICONDIR con PNG embebido
    // por tamaño (16/24/32/48/64/128/256) desde el mismo icono aprobado.
    // 256 se codifica como 0 en los bytes de ancho/alto (formato ICO).
    let ico_sizes: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let ico_pngs: Vec<(u32, &Vec<u8>)> = ico_sizes
        .iter()
        .filter_map(|size| pngs.get(size).map(|png| (*size, png)))
        .collect();
    if !ico_pngs.is_empty() {
        let header_len = 6 + ico_pngs.len() * 16;
        let mut ico: Vec<u8> = Vec::new();
        ico.extend_from_slice(&0u16.to_le_bytes()); // reservado
        ico.extend_from_slice(&1u16.to_le_bytes()); // tipo: icono
        ico.extend_from_slice(&(ico_pngs.len() as u16).to_le_bytes());
        let mut offset = header_len as u32;
        for (size, png) in &ico_pngs {
            let dim = if *size >= 256 { 0u8 } else { *size as u8 };
            ico.push(dim); // ancho
            ico.push(dim); // alto
            ico.push(0); // paleta
            ico.push(0); // reservado
            ico.extend_from_slice(&1u16.to_le_bytes()); // planos
            ico.extend_from_slice(&32u16.to_le_bytes()); // bits por píxel
            ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
            ico.extend_from_slice(&offset.to_le_bytes());
            offset += png.len() as u32;
        }
        for (_, png) in &ico_pngs {
            ico.extend_from_slice(png);
        }
        let _ = std::fs::write(icons_dir.join("icon.ico"), ico);
    }
}

fn main() {
    println!("cargo:rerun-if-changed=icons.b64.txt");
    write_icons();
    tauri_build::build()
}
