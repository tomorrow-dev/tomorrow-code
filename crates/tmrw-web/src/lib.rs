//! The web server of the daemon (spec 2-web § 1, ADR 0002): axum on the runtime of the core, the
//! front embedded in the binary, the state of a page as a snapshot then numbered deltas over SSE,
//! commands in POST. It listens on 127.0.0.1 only, on a fixed port so that the origin of the PWA and
//! of its cookies stays the same, and admits only requests whose `Host` and `Origin` name it.

mod access;
mod api;
mod assets;
mod backend;
mod backlog_page;
mod code;
mod devices;
mod gate;
mod outbox;
mod projection;
mod push;
mod running_app;
mod server;
mod sse;
mod starters;
mod terminal;
mod uploads;
mod workspace;

pub use access::{ServeActivation, detect as detect_access, dns_name, served_url};
pub use api::openapi;
pub use backend::{Backend, Follow, Rejected};
pub use code::Code;
pub use devices::{CODE_TTL, Devices, qr_svg, qr_text};
pub use outbox::take_backlog_peak;
pub use projection::{SessionIdentity, SessionProjection, doing_of};
pub use push::{PushKind, PushNotice, Pusher};
pub use server::{ARTIFACT_CSP, DEFAULT_PORT, Door, WebServer, WebSettings};
pub use terminal::{Attachment, PROGRAMS, Terminal, TerminalInfo, Terminals};
pub use uploads::{UPLOAD_MAX, Uploads};
pub use workspace::Workspace;
