// A replacement is pending until READY. Rejecting it says nothing about
// the previously saved active login, including during an account switch.
pub(super) fn forget_active(expired: bool, replacement_pending: bool) -> bool {
	expired && !replacement_pending
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn rejected_replacement_preserves_previous_login() {
		assert!(!forget_active(true, true));
	}

	#[test]
	fn expired_active_session_is_removed() {
		assert!(forget_active(true, false));
	}

	#[test]
	fn transient_failure_keeps_saved_login() {
		assert!(!forget_active(false, false));
		assert!(!forget_active(false, true));
	}
}
