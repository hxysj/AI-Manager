use crate::core::error::ManagerError;

pub const WORKBUDDY_REAUTH_REQUIRED: &str = "WORKBUDDY_REAUTH_REQUIRED";
pub const WORKBUDDY_AUTH_EXPIRED: &str = "WORKBUDDY_AUTH_EXPIRED";
pub const WORKBUDDY_NETWORK_ERROR: &str = "WORKBUDDY_NETWORK_ERROR";
pub const WORKBUDDY_TARGET_MISMATCH: &str = "WORKBUDDY_TARGET_MISMATCH";
pub const WORKBUDDY_ACCOUNT_NOT_FOUND: &str = "WORKBUDDY_ACCOUNT_NOT_FOUND";
pub const WORKBUDDY_INSTANCE_NOT_FOUND: &str = "WORKBUDDY_INSTANCE_NOT_FOUND";
pub const WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED: &str = "WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED";
#[allow(dead_code)]
pub const WORKBUDDY_CONFLICT: &str = "WORKBUDDY_CONFLICT";
pub const WORKBUDDY_VERIFY_FAILED: &str = "WORKBUDDY_VERIFY_FAILED";
pub const WORKBUDDY_CLIENT_NOT_FOUND: &str = "WORKBUDDY_CLIENT_NOT_FOUND";
pub const WORKBUDDY_SWITCH_FAILED: &str = "WORKBUDDY_SWITCH_FAILED";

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
