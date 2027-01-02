//! Resources as the linker takes them, for the build scripts of the loader and the mod manager.

/// What a file says about itself in its properties in Windows.
pub struct About<'a> {
    pub file: &'a str,
    pub description: &'a str,
    /// As in `Cargo.toml`: three numbers.
    pub version: &'a str,
    pub is_dll: bool,
}

/// The beginning of every `.res` file.
pub fn start() -> Vec<u8> {
    resource(0, 0, &[])
}

pub fn resource(kind: u16, name: u16, data: &[u8]) -> Vec<u8> {
    let mut all = Vec::new();
    all.extend((data.len() as u32).to_le_bytes());
    all.extend(32u32.to_le_bytes());
    for id in [kind, name] {
        all.extend([0xFF, 0xFF]);
        all.extend(id.to_le_bytes());
    }
    all.extend([0; 16]);
    all.extend(data);
    all.resize(all.len().next_multiple_of(4), 0);
    all
}

pub fn version(about: &About) -> Vec<u8> {
    const VERSION: u16 = 16;
    /// English (United States), in UTF-16.
    const LANGUAGE: [u16; 2] = [0x0409, 0x04B0];
    let mut numbers = about.version.split('.').map(|number| number.parse::<u32>().expect("a number"));
    let mut next = || numbers.next().expect("three numbers");
    let (high, low) = (next() << 16 | next(), next() << 16);
    let kind = if about.is_dll { 2 } else { 1 };
    // VS_FIXEDFILEINFO: its mark and version, the versions of the file and the product, no flags, for Windows, a program or a DLL.
    let fixed: Vec<u8> =
        [0xFEEF_04BD, 0x0001_0000, high, low, high, low, 0x3F, 0, 0x0004_0004, kind, 0, 0, 0].iter().flat_map(|part: &u32| part.to_le_bytes()).collect();
    let texts = [
        ("CompanyName", "scarlettdoppler"),
        ("FileDescription", about.description),
        ("FileVersion", about.version),
        ("InternalName", about.file),
        ("LegalCopyright", "GPL-3.0-or-later"),
        ("OriginalFilename", about.file),
        ("ProductName", "cnf-loader"),
        ("ProductVersion", about.version),
        ("Comments", "https://github.com/scarlettdoppler/cnf-loader"),
    ];
    let texts: Vec<Vec<u8>> = texts.iter().map(|(name, text)| block(name, Value::Text(text), &[])).collect();
    let table = block(&format!("{:04X}{:04X}", LANGUAGE[0], LANGUAGE[1]), Value::None, &texts);
    let language: Vec<u8> = LANGUAGE.iter().flat_map(|part| part.to_le_bytes()).collect();
    let parts = [block("StringFileInfo", Value::None, &[table]), block("VarFileInfo", Value::None, &[block("Translation", Value::Bytes(&language), &[])])];
    resource(VERSION, 1, &block("VS_VERSION_INFO", Value::Bytes(&fixed), &parts))
}

enum Value<'a> {
    None,
    Text(&'a str),
    Bytes(&'a [u8]),
}

/// Size, size of the value, whether it is text, name, value and the blocks in it. Each begins at a multiple of four.
fn block(name: &str, value: Value, blocks: &[Vec<u8>]) -> Vec<u8> {
    let wide = |text: &str| -> Vec<u8> { text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() };
    let (bytes, length, is_text) = match value {
        Value::None => (Vec::new(), 0, 1u16),
        // Counted in characters.
        Value::Text(text) => (wide(text), wide(text).len() / 2, 1),
        Value::Bytes(bytes) => (bytes.to_vec(), bytes.len(), 0),
    };
    let mut all = vec![0; 2];
    all.extend((length as u16).to_le_bytes());
    all.extend(is_text.to_le_bytes());
    all.extend(wide(name));
    for part in std::iter::once(&bytes).chain(blocks) {
        if !part.is_empty() {
            all.resize(all.len().next_multiple_of(4), 0);
            all.extend(part);
        }
    }
    let size = all.len() as u16;
    all[..2].copy_from_slice(&size.to_le_bytes());
    all
}
