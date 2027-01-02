//! The server package: the card runtime, the HTTP and WebSocket API, and the program
//! that wires the engine, device, store and git packages together.
//! It is the only package that names concrete implementations.

pub mod approvals;
pub mod http;
pub mod runner;
pub mod runtime;
pub mod task_runtime;

pub use approvals::{ApprovalGate, PendingApproval};
pub use http::{serve, ServeOptions, ServerHandle};
pub use runtime::{
    Assignment, AssignmentStatus, CardState, CardStatus, DefaultHosts, DeviceCheck, Envelope,
    HostProvider, RunningBackground, RunningEngine, RunningRecent, RunningResult, RunningShell,
    RunningSnapshot, RunningSource, RunningTool, Runtime, RuntimeError, RuntimeOptions,
};
pub use task_runtime::{ScheduleWake, TaskQueueStatus, TaskRuntime};
