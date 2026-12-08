//! Namespace primitives shared by IPC objects.
//!
//! Mirrors the kernel-side namespace abstraction: every namespaced
//! object carries an id, a type tag, and reference-counted lifetime.

use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

/// Namespace identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NamespaceId(pub u32);

impl NamespaceId {
    /// Raw numeric value.
    pub fn raw(self) -> u32 {
        self.0
    }
}

impl From<NamespaceId> for u64 {
    fn from(id: NamespaceId) -> u64 {
        id.0 as u64
    }
}

impl From<NamespaceId> for u32 {
    fn from(id: NamespaceId) -> u32 {
        id.0
    }
}

static NEXT_NAMESPACE_ID: AtomicU32 = AtomicU32::new(1);

/// Allocate a fresh namespace id.
pub fn next_namespace_id() -> NamespaceId {
    NamespaceId(NEXT_NAMESPACE_ID.fetch_add(1, Ordering::SeqCst))
}

/// Namespace kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelNamespaceType {
    User,
    Mount,
    Network,
    Ipc,
    Time,
    Cgroup,
}

/// Namespace operation errors.
#[derive(Debug)]
pub enum NamespaceError {
    InvalidNamespaceId,
    ProcessNotInNamespace,
    NamespaceFull,
    PermissionDenied,
}

impl fmt::Display for NamespaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNamespaceId => write!(f, "invalid namespace id"),
            Self::ProcessNotInNamespace => write!(f, "process not in namespace"),
            Self::NamespaceFull => write!(f, "namespace full"),
            Self::PermissionDenied => write!(f, "permission denied"),
        }
    }
}

impl std::error::Error for NamespaceError {}

/// Common interface for kernel-style namespaces.
pub trait KernelNamespace {
    fn namespace_id(&self) -> NamespaceId;
    fn namespace_type(&self) -> KernelNamespaceType;
    fn ref_count(&self) -> u32;
    fn increment_ref(&self);
    fn decrement_ref(&self);
    fn metadata(&self) -> String;
}
