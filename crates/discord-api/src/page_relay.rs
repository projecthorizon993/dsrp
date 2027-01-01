//! No-hand-over login relay: executes the ephemeral login page's `https://discord.com/api/v<n>/...`
//! requests on the same `wreq` client, TLS handshake, headers, and cookie jar that the session uses.
//! Tokens returned by sign-in endpoints are extracted here and never handed back to page JavaScript.

use client_core::auth::SessionSecret;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use wreq::{
	Client, Method,
	header::{HeaderName, HeaderValue},
};

const MAX_REQUEST_BODY: usize = 256 * 1024;
const MAX_RESPONSE_BODY: usize = 8 * 1024 * 1024;
const MAX_HEADERS: usize = 48;

#[derive(Deserialize)]
pub struct PageRequest {
	pub id: u64,
	pub method: String,
	pub url: String,
	#[serde(default)]
	pub headers: Vec<(String, String)>,
	pub body: Option<String>,
}

#[derive(Serialize)]
pub struct PageResponse {
	pub id: u64,
	pub status: u16,
	pub headers: Vec<(String, String)>,
	pub body: String,
	pub held: bool,
}

pub enum PageAnswer {
	Reply(PageResponse),
	Login(SessionSecret),
	Refused,
}

fn allowed_api_url(value: &str) -> Option<url::Url> {
	let url = url::Url::parse(value).ok()?;
	if url.scheme() != "https"
		|| url.host_str() != Some("discord.com")
		|| url.port_or_known_default() != Some(443)
		|| !url.username().is_empty()
		|| url.password().is_some()
	{
		return None;
	}
	let path = url.path();
	let rest = path.strip_prefix("/api/v")?;
	let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
	if digits == 0 || rest.as_bytes().get(digits) != Some(&b'/') {
		return None;
	}
	Some(url)
}

fn is_signin_route(path: &str) -> bool {
	let Some(rest) = path.strip_prefix("/api/v") else {
		return false;
	};
	let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
	if digits == 0 {
		return false;
	}
	let Some(route) = rest.get(digits..) else {
		return false;
	};
	let route = route.trim_end_matches('/');
	matches!(
		route,
		"/auth/login" | "/auth/register" | "/auth/verify" | "/auth/webauthn/conditional-ui"
	) || route.starts_with("/auth/mfa/")
		|| route.starts_with("/auth/webauthn/")
		|| route.starts_with("/auth/conditional/")
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
	bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

fn is_blocked_request_header(lower: &str) -> bool {
	matches!(
		lower,
		"host"
			| "cookie"
			| "user-agent"
			| "origin"
			| "referer"
			| "content-length"
			| "connection"
			| "accept-encoding"
			| "accept-language"
			| "x-super-properties"
			| "x-http-method-override"
			| "x-method-override"
			| "transfer-encoding"
	) || lower.starts_with("sec-")
}

fn is_forwarded_response_header(lower: &str) -> bool {
	matches!(
		lower,
		"content-type"
			| "retry-after"
			| "x-ratelimit-limit"
			| "x-ratelimit-remaining"
			| "x-ratelimit-reset"
			| "x-ratelimit-reset-after"
			| "x-ratelimit-bucket"
			| "x-ratelimit-scope"
	)
}

fn relay_client() -> Option<Client> {
	let defaults = crate::fingerprint_headers().ok()?;
	Client::builder()
		.emulation(client_core::fingerprint::emulation())
		.cookie_provider(crate::cookie_jar())
		.redirect(wreq::redirect::Policy::none())
		.retry(wreq::retry::Policy::never())
		.timeout(Duration::from_secs(30))
		.connect_timeout(Duration::from_secs(10))
		.user_agent(client_core::fingerprint::user_agent())
		.default_headers(defaults)
		.build()
		.ok()
}

pub async fn page_request_json(raw: &str) -> PageAnswer {
	let Ok(req) = serde_json::from_str::<PageRequest>(raw) else {
		return PageAnswer::Refused;
	};
	page_request(req).await
}

pub async fn page_request(req: PageRequest) -> PageAnswer {
	let Some(url) = allowed_api_url(&req.url) else {
		return PageAnswer::Refused;
	};
	let Ok(method) = Method::from_bytes(req.method.as_bytes()) else {
		return PageAnswer::Refused;
	};
	if !matches!(
		method,
		Method::GET | Method::POST | Method::PUT | Method::PATCH | Method::DELETE
	) {
		return PageAnswer::Refused;
	}
	if req.headers.len() > MAX_HEADERS {
		return PageAnswer::Refused;
	}
	if req
		.body
		.as_ref()
		.is_some_and(|b| b.len() > MAX_REQUEST_BODY)
	{
		return PageAnswer::Refused;
	}
	for (name, _) in &req.headers {
		if name.eq_ignore_ascii_case("authorization") {
			return PageAnswer::Refused;
		}
	}

	let Some(client) = relay_client() else {
		return PageAnswer::Reply(PageResponse {
			id: req.id,
			status: 0,
			headers: Vec::new(),
			body: String::new(),
			held: false,
		});
	};

	let mut builder = client.request(method, url.as_str());
	if let Ok(super_props) = HeaderValue::from_str(&client_core::fingerprint::super_properties()) {
		builder = builder.header("x-super-properties", super_props);
	}
	for (name, value) in &req.headers {
		let lower = name.to_ascii_lowercase();
		if is_blocked_request_header(&lower) {
			continue;
		}
		if let (Ok(hn), Ok(hv)) = (
			HeaderName::from_bytes(lower.as_bytes()),
			HeaderValue::from_str(value),
		) {
			builder = builder.header(hn, hv);
		}
	}
	if let Some(body) = req.body {
		builder = builder.body(body);
	}

	let response = match builder.send().await {
		Ok(r) => r,
		Err(_) => {
			return PageAnswer::Reply(PageResponse {
				id: req.id,
				status: 0,
				headers: Vec::new(),
				body: String::new(),
				held: false,
			});
		}
	};

	let status = response.status().as_u16();
	let mut resp_headers = Vec::new();
	for (name, value) in response.headers() {
		let lower = name.as_str().to_ascii_lowercase();
		if is_forwarded_response_header(&lower)
			&& let Ok(v) = value.to_str()
		{
			resp_headers.push((lower, v.to_owned()));
		}
	}

	if response
		.content_length()
		.is_some_and(|n| n > MAX_RESPONSE_BODY as u64)
	{
		return PageAnswer::Reply(PageResponse {
			id: req.id,
			status: 0,
			headers: Vec::new(),
			body: String::new(),
			held: false,
		});
	}
	let mut raw_body = zeroize::Zeroizing::new(Vec::new());
	let mut stream = std::pin::pin!(response.bytes_stream());
	while let Some(chunk) = futures_util::StreamExt::next(&mut stream)
		.await
		.transpose()
		.ok()
		.flatten()
	{
		if raw_body.len() + chunk.len() > MAX_RESPONSE_BODY {
			return PageAnswer::Reply(PageResponse {
				id: req.id,
				status: 0,
				headers: Vec::new(),
				body: String::new(),
				held: false,
			});
		}
		raw_body.extend_from_slice(&chunk);
	}

	let path = url.path();
	if is_signin_route(path) {
		let trimmed = strip_bom(&raw_body);
		if let Ok(mut json) = serde_json::from_slice::<serde_json::Value>(trimmed) {
			if let Some(obj) = json.as_object_mut() {
				if (200..=299).contains(&status) {
					if let Some(token) = obj.remove("token").and_then(|v| match v {
						serde_json::Value::String(s) => Some(s),
						_ => None,
					}) && let Ok(secret) = SessionSecret::from_owner_input(token)
					{
						return PageAnswer::Login(secret);
					}
				} else {
					// Never expose a token returned inside a refusal/error body.
					obj.remove("token");
				}
			}
			let body = serde_json::to_string(&json).unwrap_or_default();
			return PageAnswer::Reply(PageResponse {
				id: req.id,
				status,
				headers: resp_headers,
				body,
				held: false,
			});
		}
		// Unreadable body on a sign-in route: return empty body with status.
		return PageAnswer::Reply(PageResponse {
			id: req.id,
			status,
			headers: resp_headers,
			body: String::new(),
			held: false,
		});
	}

	let body = String::from_utf8_lossy(&raw_body).into_owned();
	PageAnswer::Reply(PageResponse {
		id: req.id,
		status,
		headers: resp_headers,
		body,
		held: false,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn url_and_header_policies_are_strict() {
		assert!(allowed_api_url("https://discord.com/api/v9/auth/login").is_some());
		assert!(allowed_api_url("https://discord.com/api/v10/experiments").is_some());
		assert!(allowed_api_url("https://evil.test/api/v9/auth/login").is_none());
		assert!(allowed_api_url("http://discord.com/api/v9/auth/login").is_none());
		assert!(allowed_api_url("https://discord.com/login").is_none());
		assert!(is_signin_route("/api/v9/auth/login"));
		assert!(is_signin_route("/api/v9/auth/mfa/totp"));
		assert!(is_signin_route("/api/v9/auth/webauthn/authenticate"));
		assert!(!is_signin_route("/api/v9/experiments"));
		assert!(is_blocked_request_header("cookie"));
		assert!(is_blocked_request_header("sec-ch-ua"));
		assert!(is_blocked_request_header("x-super-properties"));
		assert!(!is_blocked_request_header("x-fingerprint"));
		assert!(!is_blocked_request_header("x-captcha-key"));
		assert!(!is_blocked_request_header("content-type"));
	}
}
