#![warn(missing_docs)]
//! Wyrd's daemon: the composition layer the architecture reserves for
//! exactly this role (`docs/architecture.md`): it wires the `wyrd-core`
//! node to a presentation backend and owns the process around it
//! (supervision, signals, mount diagnostics).
//!
//! Two rules shape the layout. The node ([`wyrd_core::node::WyrdNode`])
//! is presentation-agnostic: mobile platforms (Android
//! SAF/DocumentsProvider, iOS file provider) cannot use FUSE, so the
//! platform surface is a pluggable backend over the same view — the
//! same five operations, platform errors instead of POSIX ones. The
//! FUSE adapter (the `fuse` module, behind the default-on `mount`
//! feature) is the first such backend, not a property
//! of the node. This crate's [`host`] module holds the host-side
//! composition tests; [`lifecycle`] owns supervision.

pub mod bootstrap;
pub mod diagnostics;
#[cfg(feature = "mount")]
pub mod fuse;
pub mod host;
pub mod lifecycle;
pub mod owner;
pub mod posture;
pub mod process;
pub mod settings;
pub mod vault;

pub use diagnostics::{
    install_diagnostics_sink, DiagnosticsController, DiagnosticsSetError,
    DiagnosticsSinkAlreadyInstalled,
};
pub use host::{
    apply_budget_settings, render_settings_surface, AppliedSettings, BudgetOverrides, FailureClass,
    LiveConfig, LiveError, LiveNode, LiveParts, LiveSummary, NodeError, PendingObligations,
    PoisonCounts, ResourceBudgets, RunningSettings, RuntimeMaterialization, SyncReport, WyrdNode,
};
pub use settings::{
    app_group_identifier, app_group_identifier_from, appex_info_plist_from_exe,
    apply_diagnostics_update, apply_sparse_update, default_diagnostics_mirror_container,
    default_settings_path, diagnostics_level_at, diagnostics_mirror_container_for,
    diagnostics_mirror_path_in, overrides_for, overrides_for_path, publish_diagnostics_mirror,
    read_settings, representative_fingerprint, settings_key_for, split_file_overrides,
    validate_deployment, validate_running_deployment, write_settings, AppGroupValidationError,
    AppSettingsFile, DiagnosticLevel, DiagnosticSettingsSection, DiagnosticsUpdate,
    DiagnosticsUpdateError, DriveSettingsSection, GroupMismatch, SettingsWriteError,
    SocketBudgetError, APPEX_GROUP_KEY, APP_GROUP_ENV, APP_SETTINGS_VERSION,
    DEFAULT_APP_GROUP_IDENTIFIER, DEFAULT_OPEN_TIMEOUT, DIAGNOSTICS_MIRROR_RELATIVE_PATH,
    FINGERPRINT_HEX_LEN, GROUP_SOCKET_RELATIVE, SETTINGS_FILENAME, SUN_PATH_LIMIT,
};
/// The sparse edit the transaction commits: re-exported from the
/// shared contract so the future IPC surface names the same type
/// the writer enforces.
pub use wyrd_settings::SparseUpdate;
// The composed view type, re-exported at the crate root so hosts build
// their node over the same view the backend serves without depending
// on the view crate directly — and without needing the `mount`
// feature: the view exists whether or not any backend is compiled in.
pub use lifecycle::{LoopError, LoopReturn, Supervisor, Wake, WakeSignal};
pub use vault::{
    compose_headless_owner, compose_headless_owner_with_quota, install_role_dir, install_serving,
    run_composed_owner, run_vault, shutdown_transport, ComposedHeadless, OwnerError, OwnerView,
    ServeSurface, TransportDeadlines, TransportShutdown, VaultEvent, VaultLoopEnd, VaultObserver,
    VaultOutcome, VaultRun,
};
// Transport vocabulary for composers: the host (`wyrd-host`) bounds its
// run over these without spelling `wyrd_sync` transport paths, so the
// host composition check sees only the composer surface. The daemon is
// already transport-fluent (lifecycle, vault); this re-export moves no
// machinery, it only names the boundary the host may touch.
pub use wyrd_sync::serving::ServingEndpoint;
pub use wyrd_sync::transport::mailbox::Mailbox;
pub use wyrd_view::DriveView;
