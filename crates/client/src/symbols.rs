//! The symbols on the screen. `python art/symbols/make.py` writes this file, so change them there.

/// Behind a key.
pub const PLATE: &str = "M20 0L80 0C91 0 100 9 100 20L100 80C100 91 91 100 80 100L20 100C9 100 0 91 0 80L0 20C0 9 9 0 20 0Z";
/// The edge of that.
pub const RING: &str = "M20 0L80 0C91 0 100 9 100 20L100 80C100 91 91 100 80 100L20 100C9 100 0 91 0 80L0 20C0 9 9 0 20 0ZM20.5 5C12 5 5 12 5 20.5L5 79.5C5 88 12 95 20.5 95L79.5 95C88 95 95 88 95 79.5L95 20.5C95 12 88 5 79.5 5L20.5 5Z";
/// Element charge.
pub const FLAME: &str = "M41 95C10 84 8 55 25 36Q23 52 35 55C24 33 56 23 44 1 68 15 69 32 62 48Q77 41 76 24C102 58 84 89 58 95Q71 81 55 56 54 66 48 69L42 58Q27 80 41 95Z";
/// Stamina.
pub const BOLT: &str = "M76 4L57 38 88 35 31 98 42 56 12 58 52 4Z";
/// Food.
pub const MEAT: &str =
    "M32 61Q13 42 43 15C75 -9 106 34 78 62Q61 78 41 70L31 82Q36 97 20 96 12 95 13 87 -1 87 4 74 8 66 19 71ZM39 41Q53 15 75 28 53 6 39 41Z";
/// Water.
pub const DROP: &str = "M50 2Q84 45 84 63C84 105 21 107 16 66 14 43 44 21 50 2ZM30 53Q22 72 47 84 26 72 30 53Z";
pub const DOT: &str = "M50 0C77.6 0 100 22.4 100 50 100 77.6 77.6 100 50 100 22.4 100 0 77.6 0 50 0 22.4 22.4 0 50 0Z";
/// Where a ball of fire goes.
pub const AIM: &str = "M97.8 64.6C93 80.5 80.5 93 64.6 97.8L62.4 90.6C75.9 86.5 86.5 75.9 90.6 62.4ZM35.4 97.8C19.5 93 7 80.5 2.2 64.6L9.4 62.4C13.5 75.9 24.1 86.5 37.6 90.6ZM2.2 35.4C7 19.5 19.5 7 35.4 2.2L37.6 9.4C24.1 13.5 13.5 24.1 9.4 37.6ZM64.6 2.2C80.5 7 93 19.5 97.8 35.4L90.6 37.6C86.5 24.1 75.9 13.5 62.4 9.4Z";
/// Where to aim at something that moves. It fits into that.
pub const LEAD: &str = "M50 0C77.6 0 100 22.4 100 50 100 77.6 77.6 100 50 100 22.4 100 0 77.6 0 50 0 22.4 22.4 0 50 0ZM50 16C31.2 16 16 31.2 16 50 16 68.8 31.2 84 50 84 68.8 84 84 68.8 84 50 84 31.2 68.8 16 50 16Z";
pub const DIAMOND: &str = "M50 0L100 50 50 100 0 50Z";
/// Frame for the heart.
pub const SHIELD: &str = "M50 0L96 18 88 63 50 100 12 63 4 18Z";
/// Health.
pub const HEART: &str = "M50 94C36 80 0 56 0 31 0 4 32 -5 50 17 68 -5 100 4 100 31 100 56 64 80 50 94Z";
/// Light on the heart.
pub const GLINT: &str = "M12 35Q15 9 37 18 22 18 12 35Z";
/// Points up.
pub const ARROW: &str = "M50 5L83 83Q50 62 17 83Z";
