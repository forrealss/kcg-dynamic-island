//! Permintaan ke pemutar musik.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    Toggle,
    Next,
    Previous,
    Seek(i64),
    Changed,
}
