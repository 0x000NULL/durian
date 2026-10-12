//! `durian-make-test-sets <dir>`: writes the release's test assets (`durian_test::test_sets`):
//! durian-hello.neo, durian-hello.zip, durian-helloc.zip and durian-hello.NOTICE.txt.

fn main() -> anyhow::Result<()> {
    let dir = std::env::args().nth(1).ok_or_else(|| anyhow::anyhow!("usage: durian-make-test-sets <dir>"))?;
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in durian_test::test_sets::assets() {
        std::fs::write(dir.join(name), &bytes)?;
        println!("{name}: {} bytes", bytes.len());
    }
    Ok(())
}
