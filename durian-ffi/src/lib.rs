//! Durian's C ABI for the Fruit Basket apps (CORE-ABI v1.3, prefix `fb_durian_`). M0 holds the
//! version entry point only, so the iOS and Android builds in CI keep the crate buildable;
//! the rest arrives at M6.

/// The CORE-ABI revision this library implements, as major << 16 | minor.
#[unsafe(no_mangle)]
pub extern "C" fn fb_durian_abi_version() -> u32 {
    (1 << 16) | 3
}

#[cfg(test)]
mod tests {
    #[test]
    fn version() {
        assert_eq!(super::fb_durian_abi_version(), 0x10003);
    }
}
