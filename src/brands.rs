//! USB vendor numbers of the makers people are likely to own.
const NAMES: &[(u16, &str)] = &[
    (0x046D, "Logitech"), (0x1532, "Razer"), (0x1038, "SteelSeries"), (0x1B1C, "Corsair"), (0x0B05, "ASUS"), (0x0951, "HyperX"), (0x03F0, "HP HyperX"), (0x1E7D, "Roccat"), (0x10F5, "Turtle Beach"),
    (0x2516, "Cooler Master"), (0x3434, "Keychron"), (0x31E3, "Wooting"), (0x1E71, "NZXT"), (0x0CF2, "Lian Li"), (0x264A, "Thermaltake"), (0x046A, "Cherry"), (0x24F0, "Das Keyboard"), (0x1462, "MSI"), (0x0DB0, "MSI"),
    (0x1044, "Gigabyte"), (0x045E, "Microsoft"), (0x054C, "Sony"), (0x057E, "Nintendo"), (0x28DE, "Valve"), (0x2DC8, "8BitDo"), (0x3537, "GameSir"), (0x0E6F, "PDP"), (0x320F, "Glorious"), (0x3367, "Endgame Gear"), (0x361D, "Finalmouse"),
    (0x05AC, "Apple"), (0x17EF, "Lenovo"), (0x413C, "Dell"), (0x0D8C, "C-Media"), (0x04D9, "Holtek"),
];
pub fn name(vid: u16) -> &'static str { NAMES.iter().find(|n| n.0 == vid).map_or("", |n| n.1) }
