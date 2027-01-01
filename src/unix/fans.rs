//! Putaran kipas dibaca langsung dari sistemnya, jadi tidak ada layanan yang perlu dipasang.
use crate::core::hardware::FanReading;
pub use crate::shared::fans::*;

pub fn installed() -> Option<Service> {
    None
}
pub fn offered() -> bool {
    false
}
pub fn read() -> Option<FanReading> {
    None
}
pub fn set(_on: bool) -> Setup {
    Setup::NoFans
}
pub fn command(_args: &[String]) -> Option<i32> {
    None
}
