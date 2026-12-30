use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Default base URL for the Calendarific v2 REST API.
pub const DEFAULT_BASE_URL: &str = "https://calendarific.com/api/v2";

/// Error type returned by [`CalendarificClient`] operations.
#[derive(Debug)]
pub enum CalendarificError {
    /// Caller supplied an empty or invalid parameter before making a request.
    InvalidInput(String),
    /// Network or HTTP client error returned by `reqwest`.
    Http(reqwest::Error),
    /// Structured error returned by the Calendarific API in its `meta` block.
    Api {
        code: u16,
        error_type: Option<String>,
        error_detail: Option<String>,
    },
    /// Non-success HTTP response whose body did not match a Calendarific error envelope.
    UnexpectedStatus { status: u16, body: String },
    /// Failed to deserialize a response payload as expected JSON.
    Parse {
        source: serde_json::Error,
        body: String,
    },
}

impl fmt::Display for CalendarificError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CalendarificError::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
            CalendarificError::Http(err) => write!(f, "HTTP request failed: {err}"),
            CalendarificError::Api {
                code,
                error_type,
                error_detail,
            } => {
                write!(f, "Calendarific API error (code {code})")?;
                if let Some(kind) = error_type {
                    write!(f, " [{kind}]")?;
                }
                if let Some(detail) = error_detail {
                    write!(f, ": {detail}")?;
                }
                Ok(())
            }
            CalendarificError::UnexpectedStatus { status, body } => {
                write!(f, "unexpected HTTP status {status}: {body}")
            }
            CalendarificError::Parse { source, .. } => {
                write!(f, "failed to parse response JSON: {source}")
            }
        }
    }
}

impl std::error::Error for CalendarificError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CalendarificError::Http(err) => Some(err),
            CalendarificError::Parse { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<reqwest::Error> for CalendarificError {
    fn from(err: reqwest::Error) -> Self {
        CalendarificError::Http(err)
    }
}

/// Metadata returned in Calendarific API responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiMeta {
    pub code: u16,
    #[serde(default)]
    pub error_type: Option<String>,
    #[serde(default)]
    pub error_detail: Option<String>,
}

/// Raw JSON metadata envelope returned by Calendarific endpoints.
#[derive(Debug, Deserialize)]
struct ApiEnvelope {
    #[serde(default)]
    meta: Option<ApiMeta>,
}

#[derive(Debug, Deserialize)]
struct HolidayResponse {
    response: HolidayData,
}

#[derive(Debug, Deserialize)]
struct HolidayData {
    holidays: Vec<Holiday>,
}

/// Country metadata embedded in a [`Holiday`] record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountryInfo {
    pub id: String,
    pub name: String,
}

/// Calendar date components inside [`DateInfo`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateTimeInfo {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

/// Date details for a [`Holiday`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateInfo {
    pub iso: String,
    #[serde(default)]
    pub datetime: Option<DateTimeInfo>,
}

/// A holiday entry returned by the Calendarific `/holidays` endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Holiday {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub country: Option<CountryInfo>,
    pub date: DateInfo,
    #[serde(rename = "type", default)]
    pub holiday_type: Vec<String>,
    #[serde(default)]
    pub primary_type: Option<String>,
    #[serde(default)]
    pub canonical_url: Option<String>,
    #[serde(default)]
    pub urlid: Option<String>,
    #[serde(default)]
    pub locations: Option<serde_json::Value>,
    #[serde(default)]
    pub states: Option<serde_json::Value>,
}

/// Optional query filters supported by the Calendarific `/holidays` endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HolidaysOptions<'a> {
    pub month: Option<u8>,
    pub day: Option<u8>,
    pub location: Option<&'a str>,
    pub holiday_type: Option<&'a str>,
}

/// Async client for interacting with the Calendarific v2 API.
#[derive(Debug, Clone)]
pub struct CalendarificClient {
    api_key: String,
    base_url: String,
    http: Client,
}

impl CalendarificClient {
    /// Creates a new [`CalendarificClient`] configured with the official Calendarific v2 base URL.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::with_base_url(api_key, DEFAULT_BASE_URL)
    }

    /// Creates a new [`CalendarificClient`] with a custom base URL (useful for proxies or tests).
    pub fn with_base_url(api_key: impl Into<String>, base_url: impl Into<String>) -> Self {
        let base_url = base_url.into().trim_end_matches('/').to_string();
        Self {
            api_key: api_key.into(),
            base_url,
            http: Client::new(),
        }
    }

    /// Returns the configured base URL for this client.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Fetches holidays for the given ISO-3166 `country` code and `year`.
    pub async fn get_holidays(
        &self,
        country: &str,
        year: u32,
    ) -> Result<Vec<Holiday>, CalendarificError> {
        self.get_holidays_with_options(country, year, &HolidaysOptions::default())
            .await
    }

    /// Fetches holidays for the given ISO-3166 `country` code, `year`, and optional filters.
    pub async fn get_holidays_with_options(
        &self,
        country: &str,
        year: u32,
        options: &HolidaysOptions<'_>,
    ) -> Result<Vec<Holiday>, CalendarificError> {
        if self.base_url.trim().is_empty() {
            return Err(CalendarificError::InvalidInput(
                "base_url must not be empty".to_string(),
            ));
        }
        if self.api_key.trim().is_empty() {
            return Err(CalendarificError::InvalidInput(
                "api_key must not be empty".to_string(),
            ));
        }
        if country.trim().is_empty() {
            return Err(CalendarificError::InvalidInput(
                "country must not be empty".to_string(),
            ));
        }

        let year_str = year.to_string();
        let mut query_params: Vec<(&str, String)> = vec![
            ("api_key", self.api_key.clone()),
            ("country", country.to_string()),
            ("year", year_str),
        ];

        if let Some(month) = options.month {
            query_params.push(("month", month.to_string()));
        }
        if let Some(day) = options.day {
            query_params.push(("day", day.to_string()));
        }
        if let Some(location) = options.location {
            if !location.trim().is_empty() {
                query_params.push(("location", location.to_string()));
            }
        }
        if let Some(holiday_type) = options.holiday_type {
            if !holiday_type.trim().is_empty() {
                query_params.push(("type", holiday_type.to_string()));
            }
        }

        let url = format!("{}/holidays", self.base_url);
        let response = self.http.get(&url).query(&query_params).send().await?;
        let status = response.status();
        let body = response.text().await?;

        Self::parse_holidays_response(status.as_u16(), &body)
    }

    fn parse_holidays_response(status: u16, body: &str) -> Result<Vec<Holiday>, CalendarificError> {
        let envelope: ApiEnvelope = match serde_json::from_str(body) {
            Ok(env) => env,
            Err(source) => {
                if !(200..300).contains(&status) {
                    return Err(CalendarificError::UnexpectedStatus {
                        status,
                        body: body.to_string(),
                    });
                }
                return Err(CalendarificError::Parse {
                    source,
                    body: body.to_string(),
                });
            }
        };

        if let Some(meta) = &envelope.meta {
            if meta.code >= 400 || !(200..300).contains(&status) {
                return Err(CalendarificError::Api {
                    code: meta.code,
                    error_type: meta.error_type.clone(),
                    error_detail: meta.error_detail.clone(),
                });
            }
        } else if !(200..300).contains(&status) {
            return Err(CalendarificError::UnexpectedStatus {
                status,
                body: body.to_string(),
            });
        }

        let parsed: HolidayResponse =
            serde_json::from_str(body).map_err(|source| CalendarificError::Parse {
                source,
                body: body.to_string(),
            })?;

        Ok(parsed.response.holidays)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_server(
        status_line: &str,
        body: &str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local test listener");
        let addr = listener.local_addr().expect("read local address");
        let status_line = status_line.to_string();
        let body = body.to_string();

        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept connection");
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.expect("read request");
            let request = String::from_utf8_lossy(&buf[..n]).to_string();

            let response = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket
                .write_all(response.as_bytes())
                .await
                .expect("write response");
            request
        });

        (format!("http://{addr}"), handle)
    }

    #[test]
    fn client_trims_trailing_slash_in_base_url() {
        let client = CalendarificClient::with_base_url("test-key", "https://example.com/api/v2/");
        assert_eq!(client.base_url(), "https://example.com/api/v2");

        let default_client = CalendarificClient::new("test-key");
        assert_eq!(default_client.base_url(), DEFAULT_BASE_URL);
    }

    #[tokio::test]
    async fn get_holidays_rejects_empty_api_key_or_country() {
        let empty_key_client = CalendarificClient::with_base_url("   ", "http://127.0.0.1:1");
        let err = empty_key_client
            .get_holidays("US", 2024)
            .await
            .expect_err("empty api_key should fail");
        assert!(matches!(err, CalendarificError::InvalidInput(_)));

        let empty_country_client =
            CalendarificClient::with_base_url("test-key", "http://127.0.0.1:1");
        let err = empty_country_client
            .get_holidays("", 2024)
            .await
            .expect_err("empty country should fail");
        assert!(matches!(err, CalendarificError::InvalidInput(_)));
    }

    #[tokio::test]
    async fn get_holidays_parses_full_calendarific_response_and_sends_expected_query() {
        let payload = r#"{
            "meta": { "code": 200 },
            "response": {
                "holidays": [
                    {
                        "name": "Labor Day",
                        "description": "Labor Day is a federal holiday in the United States.",
                        "country": { "id": "us", "name": "United States" },
                        "date": {
                            "iso": "2024-09-02",
                            "datetime": { "year": 2024, "month": 9, "day": 2 }
                        },
                        "type": ["National holiday"],
                        "primary_type": "National holiday",
                        "canonical_url": "https://calendarific.com/holiday/us/labor-day",
                        "urlid": "us/labor-day",
                        "locations": "All",
                        "states": "All"
                    }
                ]
            }
        }"#;

        let (base_url, server_handle) = spawn_mock_server("200 OK", payload).await;
        let client = CalendarificClient::with_base_url("secret-key", base_url);

        let holidays = client
            .get_holidays("US", 2024)
            .await
            .expect("holidays should succeed");

        let raw_request = server_handle.await.expect("mock server join");
        let request_line = raw_request.lines().next().unwrap_or("");
        assert!(request_line.starts_with("GET /holidays?"));
        assert!(request_line.contains("api_key=secret-key"));
        assert!(request_line.contains("country=US"));
        assert!(request_line.contains("year=2024"));

        assert_eq!(holidays.len(), 1);
        let h = &holidays[0];
        assert_eq!(h.name, "Labor Day");
        assert_eq!(h.date.iso, "2024-09-02");
        assert_eq!(
            h.date.datetime,
            Some(DateTimeInfo {
                year: 2024,
                month: 9,
                day: 2
            })
        );
        assert_eq!(
            h.country,
            Some(CountryInfo {
                id: "us".to_string(),
                name: "United States".to_string()
            })
        );
        assert_eq!(h.holiday_type, vec!["National holiday".to_string()]);
        assert_eq!(h.primary_type.as_deref(), Some("National holiday"));
    }

    #[tokio::test]
    async fn get_holidays_with_options_includes_optional_params() {
        let payload = r#"{
            "meta": { "code": 200 },
            "response": {
                "holidays": [
                    {
                        "name": "New Year's Day",
                        "date": { "iso": "2024-01-01" }
                    }
                ]
            }
        }"#;

        let (base_url, server_handle) = spawn_mock_server("200 OK", payload).await;
        let client = CalendarificClient::with_base_url("key", base_url);

        let opts = HolidaysOptions {
            month: Some(1),
            day: Some(1),
            location: Some("us-ny"),
            holiday_type: Some("national"),
        };

        let holidays = client
            .get_holidays_with_options("US", 2024, &opts)
            .await
            .expect("filtered holidays should succeed");

        let raw_request = server_handle.await.expect("mock server join");
        let request_line = raw_request.lines().next().unwrap_or("");
        assert!(request_line.contains("month=1"));
        assert!(request_line.contains("day=1"));
        assert!(request_line.contains("location=us-ny"));
        assert!(request_line.contains("type=national"));
        assert_eq!(holidays.len(), 1);
        assert_eq!(holidays[0].name, "New Year's Day");
        assert_eq!(holidays[0].date.iso, "2024-01-01");
    }

    #[tokio::test]
    async fn get_holidays_handles_calendarific_api_error_envelope() {
        let payload = r#"{
            "meta": {
                "code": 401,
                "error_type": "auth failed",
                "error_detail": "Missing or invalid api credentials."
            },
            "response": []
        }"#;

        let (base_url, server_handle) = spawn_mock_server("401 Unauthorized", payload).await;
        let client = CalendarificClient::with_base_url("bad-key", base_url);

        let err = client
            .get_holidays("US", 2024)
            .await
            .expect_err("401 response should return Api error");
        server_handle.await.expect("mock server join");

        match err {
            CalendarificError::Api {
                code,
                error_type,
                error_detail,
            } => {
                assert_eq!(code, 401);
                assert_eq!(error_type.as_deref(), Some("auth failed"));
                assert_eq!(
                    error_detail.as_deref(),
                    Some("Missing or invalid api credentials.")
                );
            }
            other => panic!("expected CalendarificError::Api, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn get_holidays_handles_non_json_http_error_and_malformed_200_json() {
        let (base_url, server_handle) =
            spawn_mock_server("502 Bad Gateway", "upstream unavailable").await;
        let client = CalendarificClient::with_base_url("key", base_url);
        let err = client
            .get_holidays("US", 2024)
            .await
            .expect_err("502 response should fail");
        server_handle.await.expect("mock server join");
        assert!(matches!(
            err,
            CalendarificError::UnexpectedStatus { status: 502, .. }
        ));

        let (base_url, server_handle) = spawn_mock_server("200 OK", "not-json").await;
        let client = CalendarificClient::with_base_url("key", base_url);
        let err = client
            .get_holidays("US", 2024)
            .await
            .expect_err("invalid JSON should fail with Parse error");
        server_handle.await.expect("mock server join");
        assert!(matches!(err, CalendarificError::Parse { .. }));

        let (base_url, server_handle) = spawn_mock_server("200 OK", r#"{"holidays": []}"#).await;
        let client = CalendarificClient::with_base_url("key", base_url);
        let err = client
            .get_holidays("US", 2024)
            .await
            .expect_err("missing response wrapper should return Parse error without panicking");
        server_handle.await.expect("mock server join");
        assert!(matches!(err, CalendarificError::Parse { .. }));
    }

    #[test]
    fn error_display_formats_variants_cleanly() {
        let invalid = CalendarificError::InvalidInput("bad arg".to_string());
        assert_eq!(invalid.to_string(), "invalid input: bad arg");

        let api = CalendarificError::Api {
            code: 429,
            error_type: Some("rate_limit_exceeded".to_string()),
            error_detail: Some("Too many requests".to_string()),
        };
        assert_eq!(
            api.to_string(),
            "Calendarific API error (code 429) [rate_limit_exceeded]: Too many requests"
        );

        let unexpected = CalendarificError::UnexpectedStatus {
            status: 503,
            body: "service unavailable".to_string(),
        };
        assert_eq!(
            unexpected.to_string(),
            "unexpected HTTP status 503: service unavailable"
        );
    }
}
