//! Permissions (kronos-rbac).

use kronos_rbac::{AccessLevel, PermissionCatalog, PermissionDef};

pub const WATCH: &str = "media.watch";
pub const LIBRARY_READ: &str = "library.read";
pub const LIBRARY_MANAGE: &str = "library.manage";
pub const SYSTEM_READ: &str = "system.read";
pub const RBAC_READ: &str = "rbac.read";
pub const RBAC_MANAGE: &str = "rbac.manage";

pub const CATALOG: PermissionCatalog = PermissionCatalog::new(&[
    PermissionDef {
        key: WATCH,
        domain: "Media",
        label: "Watch",
        description: "Browse titles, play them and keep a watchlist",
        access: AccessLevel::Read,
    },
    PermissionDef {
        key: LIBRARY_READ,
        domain: "Library",
        label: "View library",
        description: "See and play the files on the server",
        access: AccessLevel::Read,
    },
    PermissionDef {
        key: LIBRARY_MANAGE,
        domain: "Library",
        label: "Manage library",
        description: "Start scans and correct matches",
        access: AccessLevel::Manage,
    },
    PermissionDef {
        key: SYSTEM_READ,
        domain: "System",
        label: "View system status",
        description: "See the state of sources, scans and playback",
        access: AccessLevel::Read,
    },
    PermissionDef {
        key: RBAC_READ,
        domain: "Access",
        label: "View access groups",
        description: "See groups and their permissions",
        access: AccessLevel::Read,
    },
    PermissionDef {
        key: RBAC_MANAGE,
        domain: "Access",
        label: "Manage access groups",
        description: "Change groups and their permissions",
        access: AccessLevel::Manage,
    },
]);

/// Permissions of the default access group. The files on the server need a group of their own.
pub const DEFAULT_ACCESS: &[&str] = &[WATCH];
