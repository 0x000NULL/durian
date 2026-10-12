//! The exit titles' zip sets (DURIAN_ROMS, sha1s in its MANIFEST) assemble through the set
//! database: each one's header names its own NGH number. Skips when DURIAN_ROMS is unset.

const TITLES: [(&str, u16, usize); 6] = [
    ("mslug", 0x0201, 0x200000),
    ("samsho2", 0x0063, 0x200000),
    ("kof96", 0x0214, 0x300000),
    ("blazstar", 0x0239, 0x300000),
    ("pbobblen", 0x0083, 0x080000),
    ("tophuntr", 0x0046, 0x200000),
];

#[test]
fn exit_titles_assemble() {
    let Some(dir) = durian_test::roms_dir() else {
        eprintln!("DURIAN_ROMS unset: skipped");
        return;
    };
    let manifest = std::fs::read_to_string(dir.join("MANIFEST")).expect("MANIFEST beside the sets");
    for (set, ngh, p_len) in TITLES {
        let file = format!("{set}.zip");
        let want =
            manifest.lines().find(|l| l.split_whitespace().nth(1) == Some(&file)).unwrap_or_else(|| panic!("{file} not in MANIFEST"));
        let path = dir.join(&file);
        let data = std::fs::read(&path).unwrap();
        assert_eq!(sha1_smol::Sha1::from(&data).digest().to_string(), want.split_whitespace().next().unwrap(), "{file}: sha1");
        let cart = durian_test::open_cart(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        let h = cart.header().unwrap_or_else(|| panic!("{set}: no header"));
        assert_eq!(h.ngh, ngh, "{set}: NGH");
        assert_eq!(cart.p.len(), p_len, "{set}: P");
        assert!(cart.c.len() >= 0x500000 && cart.v1.len() >= 0x380000, "{set}: {cart:?}");
    }
}

#[test]
fn bios_set_is_refused() {
    let dir = std::env::temp_dir().join("durian-bios-refusal");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("neogeo.zip");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        z.start_file("sfix.sfix", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, &[0u8; 32]).unwrap();
        z.finish().unwrap();
    }
    let err = durian_test::open_cart(&path).unwrap_err().to_string();
    assert!(err.contains("BIOS"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}
