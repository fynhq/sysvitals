//! Color helpers for the panels.

pub fn abgr_to_rgb(abgr: u32) -> u32 {
    ((abgr & 0xFF) << 16) | (abgr & 0xFF00) | ((abgr >> 16) & 0xFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_accent_abgr_is_unpacked_to_rgb() {
        assert_eq!(abgr_to_rgb(0xFF15_7286), 0x0086_7215);
        assert_eq!(abgr_to_rgb(0xFFD4_7800), 0x0000_78D4);
    }
}
