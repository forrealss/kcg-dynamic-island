//! Baterai, prosesor, dan memori.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// None bila komputernya tidak memakai baterai.
    pub battery: Option<u8>,
    pub plugged: bool,
    pub saver: bool,
    pub minutes_left: Option<u32>,
    pub cpu: Option<u8>,
    pub ram: u8,
    pub ram_used: f32,
    pub ram_total: f32,
}

impl Stats {
    pub fn low(&self) -> bool {
        !self.plugged && self.battery.is_some_and(|b| b <= 20)
    }
}
