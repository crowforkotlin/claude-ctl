use claude_ctl_core::{
    Error, Result,
    providers::{Auth, Probe, valid_model_id},
};
use reqwest::{
    Client, StatusCode,
    header::{AUTHORIZATION, HeaderName, HeaderValue},
    redirect::Policy,
};
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashSet, time::Duration};

const MAX_BODY_BYTES: usize = 1024 * 1024;
const MAX_MODELS: usize = 1000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelList {
    pub(crate) models: Vec<Model>,
    pub(crate) partial: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Model {
    pub(crate) id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max_input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max_output_tokens: Option<u64>,
}

pub(crate) async fn discover(probe: Probe) -> Result<ModelList> {
    let Probe {
        endpoint,
        auth,
        credential,
    } = probe;
    if credential.is_empty()
        || credential.trim() != credential.as_str()
        || credential.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(invalid_credential());
    }
    let (auth_header, auth_value) = match auth {
        Auth::Bearer => (
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {credential}")),
        ),
        Auth::ApiKey => (
            HeaderName::from_static("x-api-key"),
            HeaderValue::from_str(&credential),
        ),
    };
    let mut auth_value = auth_value.map_err(|_| invalid_credential())?;
    auth_value.set_sensitive(true);

    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(transport_error)?;
    let mut response = client
        .get(endpoint)
        .header(auth_header, auth_value)
        .header("anthropic-version", "2023-06-01")
        .send()
        .await
        .map_err(transport_error)?;

    let status = response.status();
    if status != StatusCode::OK {
        return Err(status_error(status));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_BODY_BYTES as u64)
    {
        return Err(too_large());
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        if chunk.len() > MAX_BODY_BYTES - body.len() {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    parse_model_list(&body, &credential)
}

fn invalid_credential() -> Error {
    Error::new("gatewayAuth", "The configured credential cannot be sent as an HTTP header.")
}

fn transport_error(error: reqwest::Error) -> Error {
    // Do not forward reqwest errors: they can include the probe URL.
    if error.is_timeout() {
        Error::new("gatewayTimeout", "The gateway model request timed out.")
    } else {
        Error::new("gatewayNetwork", "Could not reach the gateway or read its model list.")
    }
}

fn status_error(status: StatusCode) -> Error {
    match status {
        status if status.is_redirection() => {
            Error::new("gatewayRedirect", "The gateway redirected the model request.")
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            Error::new("gatewayAuth", "The gateway denied access to the model list.")
        }
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED => {
            Error::new("gatewayUnsupportedRoute", "The gateway does not expose GET /v1/models.")
        }
        _ => Error::new("gatewayHttp", format!("Gateway returned HTTP {}.", status.as_u16())),
    }
}

fn too_large() -> Error {
    Error::new("gatewayTooLarge", "The gateway model list exceeded 1 MiB.")
}

fn malformed_list() -> Error {
    Error::new("gatewayMalformed", "The gateway did not return a valid model list.")
}

fn parse_model_list(body: &[u8], credential: &str) -> Result<ModelList> {
    let list: Value = serde_json::from_slice(body).map_err(|_| malformed_list())?;
    let entries = list
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(malformed_list)?;
    let mut partial = match list.get("has_more") {
        Some(Value::Bool(has_more)) => *has_more,
        None => false,
        _ => return Err(malformed_list()),
    };
    let echoes_credential = |text: &str| !credential.is_empty() && text.contains(credential);
    let mut has_model_shape = entries.is_empty();
    let mut seen = HashSet::new();
    let mut models = Vec::new();
    for entry in entries {
        let Some(id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        has_model_shape = true;
        if !valid_model_id(id) || echoes_credential(id) || !seen.insert(id) {
            continue;
        }
        if models.len() == MAX_MODELS {
            partial = true;
            break;
        }
        let display_name = entry
            .get("display_name")
            .and_then(Value::as_str)
            .filter(|name| safe_display_name(name) && !echoes_credential(name))
            .map(str::to_owned);
        let capacity = |key| {
            entry.get(key).and_then(Value::as_u64).filter(|n| {
                (1..=9_007_199_254_740_991).contains(n) && !echoes_credential(&n.to_string())
            })
        };
        models.push(Model {
            id: id.to_owned(),
            display_name,
            max_input_tokens: capacity("max_input_tokens"),
            max_output_tokens: capacity("max_tokens"),
        });
    }
    // A nonempty page without string IDs is malformed, not merely filtered empty.
    if !has_model_shape {
        return Err(malformed_list());
    }
    Ok(ModelList { models, partial })
}

fn safe_display_name(name: &str) -> bool {
    name.len() <= 100
        && !name.trim().is_empty()
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || b" -_.:/@+~()[]&'".contains(&byte)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn distinguishes_empty_from_malformed() {
        let empty = parse_model_list(br#"{"data":[]}"#, "test-token").unwrap();
        assert!(empty.models.is_empty());
        assert!(!empty.partial);

        let filtered = parse_model_list(
            br#"{"data":[{"id":"test-token"},{"id":"has space"}]}"#,
            "test-token",
        )
        .unwrap();
        assert!(filtered.models.is_empty());
        assert!(!filtered.partial);

        let malformed: &[&[u8]] = &[
            b"not json",
            br#"{}"#,
            br#"{"data":{}}"#,
            br#"{"data":[{"id":9},null]}"#,
            br#"{"data":[],"has_more":"yes"}"#,
        ];
        for body in malformed {
            assert_eq!(
                parse_model_list(body, "test-token").err().unwrap().code,
                "gatewayMalformed"
            );
        }
    }

    #[test]
    fn preserves_alias_order_but_omits_duplicates_unsafe_text_and_credential_echoes() {
        let body = r#"{"data":[
            {"id":"vendor/route.v2:fast@beta+8#canary","display_name":"Fast Route (Beta)"},
            {"id":"vendor/route.v2:fast@beta+8#canary","display_name":"Duplicate"},
            {"id":"custom_alias","display_name":"Prefix test-token suffix"},
            {"id":"prefix-test-token-suffix"},
            {"id":"has space"},
            {"id":"nonascii-é"},
            {"id":"bad\u001bcontrol"},
            {"id":"local","display_name":"bad\u202ename"},
            {"id":"last","display_name":42}
        ]}"#;
        let list = parse_model_list(body.as_bytes(), "test-token").unwrap();
        assert_eq!(
            serde_json::to_value(list).unwrap(),
            json!({
                "models": [
                    {"id": "vendor/route.v2:fast@beta+8#canary", "displayName": "Fast Route (Beta)"},
                    {"id": "custom_alias"}, {"id": "local"}, {"id": "last"}
                ],
                "partial": false
            })
        );
    }

    #[test]
    fn retains_only_safe_optional_capacity_notes() {
        let body = br#"{"data":[
            {"id":"complete","max_input_tokens":200000,"max_tokens":8192},
            {"id":"not-numeric","max_input_tokens":"200000","max_tokens":1.5},
            {"id":"out-of-range","max_input_tokens":9007199254740992,"max_tokens":0},
            {"id":"echo","max_input_tokens":71800487,"max_tokens":-1},
            {"id":"omitted"}
        ]}"#;
        assert_eq!(serde_json::to_value(parse_model_list(body, "71800487").unwrap()).unwrap(), json!({
            "models": [
                {"id": "complete", "maxInputTokens": 200000, "maxOutputTokens": 8192},
                {"id": "not-numeric"}, {"id": "out-of-range"}, {"id": "echo"}, {"id": "omitted"}
            ],
            "partial": false
        }));
    }

    #[test]
    fn indicates_peer_pagination_and_trimming_of_unique_models() {
        let page = parse_model_list(br#"{"data":[],"has_more":true}"#, "test-token").unwrap();
        assert!(page.partial);

        let mut data: Vec<_> = (0..MAX_MODELS).map(|i| json!({"id": format!("model-{i}")})).collect();
        data.push(json!({"id": "model-0"}));
        let body = serde_json::to_vec(&json!({"data": &data})).unwrap();
        let complete = parse_model_list(&body, "test-token").unwrap();
        assert_eq!(complete.models.len(), MAX_MODELS);
        assert!(!complete.partial);

        data.push(json!({"id": "overflow"}));
        let body = serde_json::to_vec(&json!({"data": &data})).unwrap();
        let trimmed = parse_model_list(&body, "test-token").unwrap();
        assert_eq!(trimmed.models.len(), MAX_MODELS);
        assert!(trimmed.partial);
    }
}
