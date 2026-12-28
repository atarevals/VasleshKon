use crate::status::Facts;

/// Read-only view of the machine. A fact that cannot be read is reported as
/// `Unreadable`, never as absent.
pub trait Observer {
    fn observe(&self) -> Facts;
}
