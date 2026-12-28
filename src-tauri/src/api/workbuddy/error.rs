use crate::core::error::ManagerError;

pub const WORKBUDDY_REAUTH_REQUIRED: &str = "WORKBUDDY_REAUTH_REQUIRED";
pub const WORKBUDDY_AUTH_EXPIRED: &str = "WORKBUDDY_AUTH_EXPIRED";
pub const WORKBUDDY_NETWORK_ERROR: &str = "WORKBUDDY_NETWORK_ERROR";
pub const WORKBUDDY_TARGET_MISMATCH: &str = "WORKBUDDY_TARGET_MISMATCH";

pub fn coded(code: &str, message: impl Into<String>) -> ManagerError {
    ManagerError::System(format!("{code}: {}", message.into()))
}

pub fn is_reauth_error(err: &ManagerError) -> bool {
    let text = err.to_string();
    text.contains(WORKBUDDY_REAUTH_REQUIRED)
}

#[allow(dead_code)]
pub fn is_unauthorized_status(status: u16) -> bool {
    status == 401
}
