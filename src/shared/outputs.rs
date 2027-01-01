//! Perangkat suara.

#[derive(Clone, PartialEq, Debug)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub headset: bool,
}
