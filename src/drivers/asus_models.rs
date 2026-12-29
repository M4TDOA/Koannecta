// Model data from libratbag (MIT). Name, product ids, DPI stages, lights, highest DPI, buttons, DPI counted in steps of 100, profile byte moved, profiles, battery.
pub const MODELS: &[(&str, &[u16], usize, usize, i64, &[u8], bool, bool, usize, bool)] = &[
    ("ROG GX860 Buzzard Mouse", &[0x1816], 2, 0, 8200, &[0, 1, 2, 6, 7, 5, 3, 4], false, false, 3, false),
    ("ROG Chakram", &[0x18E3, 0x18E5], 4, 3, 16000, &[0, 1, 2, 6, 7], true, true, 3, true),
    ("ROG Gladius II Origin PNK LTD", &[0x18CD], 2, 3, 12000, &[0, 1, 2, 7, 8, 5, 3, 4], true, false, 3, false),
    ("ROG Gladius II Origin", &[0x1877], 2, 3, 12000, &[0, 1, 2, 7, 8, 5, 3, 4], true, false, 3, false),
    ("ROG Gladius II", &[0x1845], 2, 3, 12000, &[0, 1, 2, 7, 8, 5, 3, 4], false, false, 3, false),
    ("ROG Keris Wireless", &[0x195E, 0x1960], 4, 2, 16000, &[0, 1, 2, 6, 7, 5, 3, 4], true, false, 3, true),
    ("ROG Pugio", &[0x1846], 2, 3, 7200, &[0, 1, 2, 7, 8, 5, 3, 4, 9, 10], false, false, 3, false),
    ("ROG Strix Carry", &[0x18B4], 2, 0, 7200, &[0, 1, 2, 6, 7, 5, 3, 4], false, true, 3, true),
    ("ROG Strix Impact", &[0x1847], 2, 1, 5000, &[0, 1, 2, 6, 7, 5], false, false, 0, false),
    ("ROG Strix Impact II Wireless", &[0x1947, 0x1949], 4, 3, 16000, &[0, 1, 2, 6, 7, 5, 3, 4], false, false, 3, true),
];
