//! Arma el JavaScript que corre dentro de la pestaña y interpreta el
//! resultado que WKWebView devuelve por el completion handler nativo.
//!
//! No usa `fetch`, WebSocket ni `eval` / `new Function`. El script viaja
//! como texto de `evaluateJavaScript`, que no está sujeto al
//! `connect-src` ni al `script-src` de la página. El valor de retorno
//! vuelve a Rust como JSON, sin IPC de Tauri y sin darle a la página
//! comandos de la app.

use serde_json::{json, Value};

use super::TabSnapshot;

const PRELUDE: &str = r#"
function __strip(s) {
  s = String(s);
  var out = "";
  for (var i = 0; i < s.length; i++) {
    var c = s.charCodeAt(i);
    if (c >= 0xD800 && c <= 0xDBFF) {
      var n = s.charCodeAt(i + 1);
      if (n >= 0xDC00 && n <= 0xDFFF) { out += s.charAt(i) + s.charAt(i + 1); i++; }
      else out += "\uFFFD";
    } else if (c >= 0xDC00 && c <= 0xDFFF) out += "\uFFFD";
    else out += s.charAt(i);
  }
  return out;
}
function __sanitize(v) {
  if (typeof v === "undefined") return null;
  var json;
  try {
    json = JSON.stringify(v, function(_k, val) {
      if (typeof val === "bigint") return val.toString();
      if (typeof val === "number" && !isFinite(val)) return null;
      if (typeof val === "string") return __strip(val);
      if (typeof val === "function" || typeof val === "symbol") return undefined;
      return val;
    });
  } catch (e) {
    return { nonserializable: __strip(String(v)) };
  }
  if (typeof json !== "string") return null;
  try { return JSON.parse(json); } catch (e) { return null; }
}
function __err(e) {
  if (!e) return "error";
  if (typeof e === "string") return __strip(e);
  if (e && e.message) return __strip(String(e.message));
  return __strip(String(e));
}
"#;

#[derive(Debug)]
pub enum BridgeError {
    Empty,
    BadJson(String),
    Script(String),
}

impl BridgeError {
    pub fn status(&self) -> u16 {
        match self {
            Self::Script(_) => 422,
            Self::Empty | Self::BadJson(_) => 502,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Empty => "La pestaña no devolvió resultado. /eval espera una expresión, por ejemplo document.title. Para varias líneas usa (() => { ...; return valor })().".into(),
            Self::BadJson(detail) => format!("Resultado de la pestaña ilegible: {detail}"),
            Self::Script(detail) => detail.clone(),
        }
    }
}

fn envelope(entry: &str) -> String {
    format!(
        "{PRELUDE}\nvar __muse=(function(){{\n{library}\n}})();\n(async function(){{\ntry {{\nvar __v = await (\n{entry}\n);\nreturn {{ok:true,value:__sanitize(__v)}};\n}} catch (e) {{\nreturn {{ok:false,error:__err(e)}};\n}}\n}})();\n",
        library = include_str!("page.js"),
    )
}

pub fn script_eval(expression: &str) -> String {
    envelope(expression)
}

pub fn script_state() -> String {
    envelope("__muse.readState()")
}

pub fn script_send(text: &str) -> String {
    let literal = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    envelope(&format!("__muse.sendText({literal})"))
}

pub fn script_click(text: Option<&str>, index: Option<u64>) -> String {
    let payload = json!({ "text": text, "index": index });
    let literal = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    envelope(&format!("__muse.clickAction({literal})"))
}

/// Interpreta el JSON que wry entrega al callback. En Windows el valor a
/// veces llega doblemente codificado; se desenvuelve una vez si hace falta.
pub fn parse_eval_payload(raw: &str) -> Result<Value, BridgeError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(BridgeError::Empty);
    }
    let mut value: Value =
        serde_json::from_str(raw).map_err(|error| BridgeError::BadJson(error.to_string()))?;
    if let Value::String(encoded) = &value {
        if let Ok(inner) = serde_json::from_str::<Value>(encoded) {
            value = inner;
        }
    }
    match value {
        Value::Object(map) => {
            let ok = map.get("ok").and_then(Value::as_bool);
            if ok == Some(false) {
                let detail = map
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("error en la página");
                Err(BridgeError::Script(detail.to_string()))
            } else if ok == Some(true) {
                Ok(map.get("value").cloned().unwrap_or(Value::Null))
            } else {
                Ok(Value::Object(map))
            }
        }
        Value::Null => Err(BridgeError::Empty),
        other => Ok(other),
    }
}

pub fn normalize_state(tab: &TabSnapshot, value: &Value) -> Value {
    let obj = value.as_object();
    let field = |name: &str| obj.and_then(|map| map.get(name));
    json!({
        "ok": true,
        "slot": tab.slot,
        "label": tab.label,
        "url": tab.url,
        "zoom": tab.zoom,
        "focused": tab.focused,
        "account": clip_string(field("account"), 200),
        "header": clip_string(field("header"), 400),
        "status": coerce_status(field("status")),
        "status_text": clip_string(field("status_text"), 40),
        "messages": coerce_messages(field("messages")),
        "actions": coerce_actions(field("actions")),
        "input_ready": field("input_ready").and_then(Value::as_bool).unwrap_or(false),
        "composer": coerce_composer(field("composer")),
    })
}

fn clip_string(value: Option<&Value>, max: usize) -> Value {
    match value.and_then(Value::as_str) {
        Some(text) => {
            let text = text.trim();
            if text.is_empty() {
                Value::Null
            } else {
                Value::String(text.chars().take(max).collect())
            }
        }
        None => Value::Null,
    }
}

fn coerce_status(value: Option<&Value>) -> &'static str {
    match value
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "idle" => "idle",
        "busy" => "busy",
        _ => "unknown",
    }
}

fn coerce_messages(value: Option<&Value>) -> Vec<Value> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                return None;
            }
            let role = match item
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
            {
                "user" => "user",
                "assistant" => "assistant",
                _ => "unknown",
            };
            Some(json!({
                "text": text.chars().take(2000).collect::<String>(),
                "role": role,
            }))
        })
        .take(20)
        .collect()
}

fn coerce_actions(value: Option<&Value>) -> Vec<Value> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(position, item)| {
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                return None;
            }
            let index = item
                .get("index")
                .and_then(Value::as_u64)
                .unwrap_or(position as u64);
            Some(json!({
                "index": index,
                "text": text.chars().take(180).collect::<String>(),
            }))
        })
        .take(40)
        .collect()
}

fn coerce_composer(value: Option<&Value>) -> Value {
    let Some(obj) = value.and_then(Value::as_object) else {
        return Value::Null;
    };
    let kind = match obj.get("kind").and_then(Value::as_str).unwrap_or("") {
        "textarea" => "textarea",
        "contenteditable" => "contenteditable",
        "input" => "input",
        _ => "unknown",
    };
    let placeholder = obj
        .get("placeholder")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    json!({
        "kind": kind,
        "placeholder": placeholder.chars().take(120).collect::<String>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_callback_payloads() {
        let value = parse_eval_payload(r#"{"ok":true,"value":{"status":"idle"}}"#).unwrap();
        assert_eq!(value["status"], "idle");
        let nested = parse_eval_payload(r#""{\"ok\":true,\"value\":2}""#).unwrap();
        assert_eq!(nested, json!(2));
        let script = parse_eval_payload(r#"{"ok":false,"error":"boom"}"#).unwrap_err();
        assert!(matches!(script, BridgeError::Script(message) if message == "boom"));
        assert!(matches!(
            parse_eval_payload("").unwrap_err(),
            BridgeError::Empty
        ));
        assert!(matches!(
            parse_eval_payload("null").unwrap_err(),
            BridgeError::Empty
        ));
        assert_eq!(
            parse_eval_payload(r#"{"ok":true,"value":"hola"}"#).unwrap(),
            json!("hola")
        );
    }

    #[test]
    fn send_text_stays_inside_a_json_string() {
        let text = "hola \"mundo\"\n); throw 1; //";
        let script = script_send(text);
        let literal = serde_json::to_string(text).unwrap();
        assert!(script.contains(&format!("__muse.sendText({literal})")));
        assert!(!script.contains("eval("));
        assert!(!script.contains("fetch("));
        assert!(!script.contains("127.0.0.1"));
    }

    #[test]
    fn built_in_scripts_use_the_native_return_path() {
        let state = script_state();
        assert!(state.contains("__muse.readState()"));
        assert!(
            state.contains("return {ok:true,value:__sanitize(__v)};")
                || state.contains("return {ok:true,value:__sanitize(__v)}")
        );
        assert!(!state.contains("eval("));
        assert!(!state.contains("fetch("));
        let click = script_click(Some("Déjalo así por ahora"), Some(2));
        assert!(click.contains("clickAction"));
        assert!(click.contains("Déjalo así por ahora"));
        assert!(click.contains("\"index\":2") || click.contains("\"index\": 2"));
        let expression = script_eval("document.title");
        assert!(expression.contains("document.title"));
        assert!(!expression.contains("eval("));
    }

    #[test]
    fn normalize_state_fills_the_contract() {
        let tab = TabSnapshot::basic(4, "tab-4", Some("https://muse.ai/chat".into()), 1.0, false);
        let raw = json!({
            "account": "esmy.site@gmail.com",
            "header": "esmy.site@gmail.com Idle",
            "status": "Idle",
            "status_text": "Idle",
            "messages": [{"text": "Hola", "role": "assistant"}, {"text": " ", "role": "nope"}],
            "actions": [{"index": 0, "text": "Déjalo así por ahora"}],
            "input_ready": true,
            "composer": {"kind": "textarea", "placeholder": "+ Message"}
        });
        let state = normalize_state(&tab, &raw);
        assert_eq!(state["slot"], 4);
        assert_eq!(state["account"], "esmy.site@gmail.com");
        assert_eq!(state["status"], "idle");
        assert_eq!(state["messages"].as_array().unwrap().len(), 1);
        assert_eq!(state["actions"][0]["index"], 0);
        assert_eq!(state["input_ready"], true);
        assert_eq!(state["composer"]["kind"], "textarea");
        assert_eq!(state["url"], "https://muse.ai/chat");
    }
}
