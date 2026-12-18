//! Rutas de la API de control. La autenticación y el enrutado viven aquí,
//! separados del socket, para poder probarlos sin un webview.

use serde_json::{json, Value};

use super::bridge::{self, BridgeError};
use super::http::{Request, Response};
use super::{ControlError, TabControl, TabSnapshot};

pub struct Ctx<'a> {
    pub token: &'a str,
    pub port: u16,
    pub tabs: &'a dyn TabControl,
}

pub fn dispatch(ctx: &Ctx<'_>, request: &Request) -> Response {
    if !host_allowed(request.header("host").unwrap_or(""), ctx.port) {
        return Response::error(
            403,
            "Host no permitido. La API solo acepta peticiones a 127.0.0.1.",
        );
    }
    if request.header("origin").is_some() {
        return Response::error(
            403,
            "Esta API no acepta peticiones que vienen de una página web.",
        );
    }

    let path = normalize_path(&request.path);
    let route = match route(&request.method, &path) {
        Ok(route) => route,
        Err(response) => return response,
    };
    if !matches!(route, Route::Health) && !authorized(request, ctx.token) {
        return Response::error(401, "Falta Authorization: Bearer o el token no coincide.");
    }

    match route {
        Route::Health => Response::json(200, &json!({ "ok": true, "service": "muse-hub-control" })),
        Route::ListTabs => list_tabs(ctx),
        Route::Groups => groups(ctx),
        Route::CreateGroup => create_group(ctx, request),
        Route::RenameGroup { id } => rename_group(ctx, &id, request),
        Route::DeleteGroup { id } => delete_group(ctx, &id),
        Route::SplitGroups => split_groups(ctx, request),
        Route::ActiveGroup => active_group(ctx, request),
        Route::AssignGroup { slot } => assign_group(ctx, slot, request),
        Route::RenameTab { slot } => rename_tab(ctx, slot, request),
        Route::OpenTabs => open_tabs(ctx, request),
        Route::States => states(ctx),
        Route::State { slot } => state(ctx, slot),
        Route::Refresh { slot } => mutate(ctx.tabs.refresh_tab(slot), slot, "refreshed"),
        Route::Close { slot } => mutate(ctx.tabs.close_tab(slot), slot, "closed"),
        Route::Eval { slot } => eval_tab(ctx, slot, request),
        Route::Send { slot } => send_tab(ctx, slot, request),
        Route::Click { slot } => click_tab(ctx, slot, request),
    }
}

enum Route {
    Health,
    ListTabs,
    OpenTabs,
    States,
    State { slot: u64 },
    Refresh { slot: u64 },
    Close { slot: u64 },
    Groups,
    CreateGroup,
    RenameGroup { id: String },
    DeleteGroup { id: String },
    SplitGroups,
    ActiveGroup,
    AssignGroup { slot: u64 },
    RenameTab { slot: u64 },
    Eval { slot: u64 },
    Send { slot: u64 },
    Click { slot: u64 },
}

fn route(method: &str, path: &str) -> Result<Route, Response> {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let found = match (method, parts.as_slice()) {
        ("GET", ["health"]) => Some(Route::Health),
        ("GET", ["tabs"]) => Some(Route::ListTabs),
        ("POST", ["tabs"]) => Some(Route::OpenTabs),
        ("GET", ["groups"]) => Some(Route::Groups),
        ("POST", ["groups"]) => Some(Route::CreateGroup),
        ("POST", ["groups", "split"]) => Some(Route::SplitGroups),
        ("POST", ["groups", "active"]) => Some(Route::ActiveGroup),
        ("POST", ["groups", id]) if *id != "split" && *id != "active" => Some(Route::RenameGroup {
            id: (*id).to_string(),
        }),
        ("DELETE", ["groups", id]) => Some(Route::DeleteGroup {
            id: (*id).to_string(),
        }),
        ("GET", ["tabs", "states"]) => Some(Route::States),
        ("POST", ["tabs", slot, "group"]) => slot_of(slot).map(|slot| Route::AssignGroup { slot }),
        ("POST", ["tabs", slot, "rename"]) => slot_of(slot).map(|slot| Route::RenameTab { slot }),
        ("GET", ["tabs", slot, "state"]) => slot_of(slot).map(|slot| Route::State { slot }),
        ("POST", ["tabs", slot, "refresh"]) => slot_of(slot).map(|slot| Route::Refresh { slot }),
        ("POST", ["tabs", slot, "close"]) => slot_of(slot).map(|slot| Route::Close { slot }),
        ("DELETE", ["tabs", slot]) => slot_of(slot).map(|slot| Route::Close { slot }),
        ("POST", ["tabs", slot, "eval"]) => slot_of(slot).map(|slot| Route::Eval { slot }),
        ("POST", ["tabs", slot, "send"]) => slot_of(slot).map(|slot| Route::Send { slot }),
        ("POST", ["tabs", slot, "click"]) => slot_of(slot).map(|slot| Route::Click { slot }),
        _ => None,
    };
    match found {
        Some(route) => Ok(route),
        None if known_path(&parts) => {
            Err(Response::error(405, "Método no permitido en esta ruta."))
        }
        None => Err(Response::error(404, "Ruta no encontrada.")),
    }
}

fn known_path(parts: &[&str]) -> bool {
    matches!(
        parts,
        ["health"]
            | ["tabs"]
            | ["groups"]
            | ["groups", _]
            | ["tabs", "states"]
            | ["tabs", _, "state"]
            | ["tabs", _, "refresh"]
            | ["tabs", _, "close"]
            | ["tabs", _, "group"]
            | ["tabs", _, "rename"]
            | ["tabs", _]
            | ["tabs", _, "eval"]
            | ["tabs", _, "send"]
            | ["tabs", _, "click"]
    ) && parts
        .get(1)
        .map(|part| *part == "states" || slot_of(part).is_some())
        .unwrap_or(true)
}

fn slot_of(raw: &str) -> Option<u64> {
    let slot = raw.parse::<u64>().ok()?;
    if (1..=50).contains(&slot) {
        Some(slot)
    } else {
        None
    }
}

fn normalize_path(path: &str) -> String {
    if path.len() > 1 && path.ends_with('/') {
        path.trim_end_matches('/').to_string()
    } else {
        path.to_string()
    }
}

pub fn host_allowed(host_header: &str, port: u16) -> bool {
    let host = host_header.trim();
    if host.is_empty() {
        return false;
    }
    let port = port.to_string();
    [
        format!("127.0.0.1:{port}"),
        "127.0.0.1".to_string(),
        format!("localhost:{port}"),
        "localhost".to_string(),
    ]
    .iter()
    .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

pub fn authorized(request: &Request, token: &str) -> bool {
    if token.len() < 32 {
        return false;
    }
    let Some(header) = request.header("authorization") else {
        return false;
    };
    let mut parts = header.split_whitespace();
    let scheme = parts.next().unwrap_or("");
    let presented = parts.next().unwrap_or("");
    if parts.next().is_some() || !scheme.eq_ignore_ascii_case("bearer") {
        return false;
    }
    tokens_equal(presented, token)
}

pub fn tokens_equal(presented: &str, expected: &str) -> bool {
    let presented = presented.as_bytes();
    let expected = expected.as_bytes();
    let mut diff = presented.len() ^ expected.len();
    let len = presented.len().max(expected.len());
    for index in 0..len {
        let left = if index < presented.len() {
            presented[index]
        } else {
            0
        };
        let right = if index < expected.len() {
            expected[index]
        } else {
            0
        };
        diff |= usize::from(left ^ right);
    }
    diff == 0
}

fn list_tabs(ctx: &Ctx<'_>) -> Response {
    match (
        ctx.tabs.list_tabs(),
        ctx.tabs.groups(),
        ctx.tabs.active_group(),
    ) {
        (Ok(tabs), Ok(groups), Ok(active_group)) => Response::json(
            200,
            &json!({ "ok": true, "max_tabs": 50, "tabs": tabs, "groups": groups, "active_group": active_group }),
        ),
        (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => from_control(error),
    }
}

fn groups(ctx: &Ctx<'_>) -> Response {
    match (ctx.tabs.groups(), ctx.tabs.active_group()) {
        (Ok(groups), Ok(active_group)) => Response::json(
            200,
            &json!({ "ok": true, "groups": groups, "active_group": active_group }),
        ),
        (Err(error), _) | (_, Err(error)) => from_control(error),
    }
}

fn create_group(ctx: &Ctx<'_>, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        return Response::error(400, "Falta name.");
    }
    match ctx.tabs.create_group(name.to_string()) {
        Ok(group) => Response::json(200, &json!({ "ok": true, "group": group })),
        Err(error) => from_control(error),
    }
}

fn rename_group(ctx: &Ctx<'_>, id: &str, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(name) = body.get("name").and_then(Value::as_str) else {
        return Response::error(400, "Falta name.");
    };
    match ctx
        .tabs
        .rename_group(id.to_string(), name.trim().to_string())
    {
        Ok(()) => Response::json(200, &json!({ "ok": true, "id": id })),
        Err(error) => from_control(error),
    }
}

fn delete_group(ctx: &Ctx<'_>, id: &str) -> Response {
    match ctx.tabs.delete_group(id.to_string()) {
        Ok(()) => Response::json(200, &json!({ "ok": true, "id": id })),
        Err(error) => from_control(error),
    }
}

fn split_groups(ctx: &Ctx<'_>, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(count) = body.get("count").and_then(Value::as_u64) else {
        return Response::error(400, "Falta count.");
    };
    if !(2..=8).contains(&count) {
        return Response::error(400, "count debe estar entre 2 y 8.");
    }
    match ctx.tabs.split_groups(count as u32) {
        Ok(groups) => Response::json(200, &json!({ "ok": true, "groups": groups })),
        Err(error) => from_control(error),
    }
}

fn active_group(ctx: &Ctx<'_>, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let group_id = match body.get("group_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(id.clone()),
        _ => return Response::error(400, "group_id debe ser texto o null."),
    };
    match ctx.tabs.set_active_group(group_id.clone()) {
        Ok(()) => Response::json(200, &json!({ "ok": true, "active_group": group_id })),
        Err(error) => from_control(error),
    }
}

fn assign_group(ctx: &Ctx<'_>, slot: u64, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let group_id = match body.get("group_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) if !id.trim().is_empty() => Some(id.trim().to_string()),
        Some(Value::String(_)) => None,
        _ => return Response::error(400, "group_id debe ser texto o null."),
    };
    match ctx.tabs.assign_group(slot, group_id.clone()) {
        Ok(()) => Response::json(
            200,
            &json!({ "ok": true, "slot": slot, "group_id": group_id }),
        ),
        Err(error) => from_control(error),
    }
}

fn rename_tab(ctx: &Ctx<'_>, slot: u64, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let name = match body.get("name") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => {
            let name = name.trim();
            if name.is_empty() {
                None
            } else {
                Some(name.to_string())
            }
        }
        _ => return Response::error(400, "name debe ser texto o null."),
    };
    match ctx.tabs.rename_tab(slot, name.clone()) {
        Ok(()) => Response::json(200, &json!({ "ok": true, "slot": slot, "name": name })),
        Err(error) => from_control(error),
    }
}

fn open_tabs(ctx: &Ctx<'_>, request: &Request) -> Response {
    let body = match json_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let obj = match &body {
        Value::Null => None,
        Value::Object(_) => Some(body),
        _ => return Response::error(400, "El cuerpo de POST /tabs debe ser un objeto JSON."),
    };
    let url = obj
        .as_ref()
        .and_then(|value| value.get("url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .unwrap_or("https://muse.ai");
    let count = match optional_u64(obj.as_ref(), "count") {
        Ok(Some(count)) if count <= u64::from(u32::MAX) => count as u32,
        Ok(Some(_)) => return Response::error(400, "count es demasiado grande."),
        Ok(None) => 1,
        Err(response) => return response,
    };
    let slot = match optional_u64(obj.as_ref(), "slot") {
        Ok(slot) => slot,
        Err(response) => return response,
    };
    let url = match crate::normalize_url(url) {
        Ok(url) => url.to_string(),
        Err(error) => return Response::error(400, &error),
    };
    match ctx.tabs.open_tabs(&url, count, slot) {
        Ok(tabs) => Response::json(
            200,
            &json!({ "ok": true, "opened": tabs.len(), "tabs": tabs }),
        ),
        Err(error) => from_control(error),
    }
}

fn states(ctx: &Ctx<'_>) -> Response {
    let tabs = match ctx.tabs.list_tabs() {
        Ok(tabs) => tabs,
        Err(error) => return from_control(error),
    };
    let mut out = Vec::with_capacity(tabs.len());
    for tab in tabs {
        out.push(read_one(ctx, &tab));
    }
    Response::json(200, &json!({ "ok": true, "tabs": out }))
}

fn state(ctx: &Ctx<'_>, slot: u64) -> Response {
    let tabs = match ctx.tabs.list_tabs() {
        Ok(tabs) => tabs,
        Err(error) => return from_control(error),
    };
    let Some(tab) = tabs.into_iter().find(|tab| tab.slot == slot) else {
        return Response::error(404, &format!("La pestaña {slot} no está abierta."));
    };
    match read_one(ctx, &tab) {
        Value::Object(map) if map.get("ok") == Some(&Value::Bool(true)) => {
            Response::json(200, &Value::Object(map))
        }
        other => {
            let message = other.get("error").and_then(Value::as_str).unwrap_or("");
            Response::json(failure_status(message), &other)
        }
    }
}

fn failure_status(message: &str) -> u16 {
    if message.contains("Tiempo de espera") {
        504
    } else if message.contains("no está abierta") || message.contains("ya no existe") {
        404
    } else if message.contains("no devolvió resultado") || message.contains("ilegible") {
        502
    } else {
        422
    }
}

fn read_one(ctx: &Ctx<'_>, tab: &TabSnapshot) -> Value {
    let script = bridge::script_state();
    match ctx.tabs.eval_in_page(tab.slot, &script) {
        Ok(raw) => match bridge::parse_eval_payload(&raw) {
            Ok(value) => bridge::normalize_state(tab, &value),
            Err(error) => json!({
                "ok": false,
                "slot": tab.slot,
                "label": tab.label,
                "error": error.message(),
            }),
        },
        Err(error) => json!({
            "ok": false,
            "slot": tab.slot,
            "label": tab.label,
            "error": error.message(),
        }),
    }
}

fn eval_tab(ctx: &Ctx<'_>, slot: u64, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(script) = body.get("script").and_then(Value::as_str) else {
        return Response::error(400, "Falta script: una expresión JavaScript.");
    };
    if script.trim().is_empty() {
        return Response::error(400, "script está vacío.");
    }
    if script.len() > 100_000 {
        return Response::error(400, "script supera 100000 caracteres.");
    }
    run_script(ctx, slot, &bridge::script_eval(script), true)
}

fn send_tab(ctx: &Ctx<'_>, slot: u64, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(text) = body.get("text").and_then(Value::as_str) else {
        return Response::error(400, "Falta text.");
    };
    if text.is_empty() {
        return Response::error(400, "text está vacío.");
    }
    if text.len() > 20_000 {
        return Response::error(400, "text supera 20000 caracteres.");
    }
    run_script(ctx, slot, &bridge::script_send(text), false)
}

fn click_tab(ctx: &Ctx<'_>, slot: u64, request: &Request) -> Response {
    let body = match object_body(request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let text = match body.get("text") {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim()),
        Some(Value::Null) | None => None,
        Some(_) => return Response::error(400, "text debe ser una cadena."),
    };
    let index = match optional_u64(Some(&body), "index") {
        Ok(index) => index,
        Err(response) => return response,
    };
    if text.is_none() && index.is_none() {
        return Response::error(400, "Indica text o index.");
    }
    run_script(ctx, slot, &bridge::script_click(text, index), false)
}

fn run_script(ctx: &Ctx<'_>, slot: u64, script: &str, include_value: bool) -> Response {
    if let Err(error) = require_open(ctx, slot) {
        return from_control(error);
    }
    let raw = match ctx.tabs.eval_in_page(slot, script) {
        Ok(raw) => raw,
        Err(error) => return from_control(error),
    };
    match bridge::parse_eval_payload(&raw) {
        Ok(value) => {
            if include_value {
                Response::json(200, &json!({ "ok": true, "slot": slot, "value": value }))
            } else {
                let mut payload = json!({ "ok": true, "slot": slot });
                if let (Some(object), Some(Value::Object(extra))) =
                    (payload.as_object_mut(), Some(&value))
                {
                    for (key, item) in extra {
                        object.insert(key.clone(), item.clone());
                    }
                }
                Response::json(200, &payload)
            }
        }
        Err(error) => from_bridge(error),
    }
}

fn require_open(ctx: &Ctx<'_>, slot: u64) -> Result<(), ControlError> {
    let tabs = ctx.tabs.list_tabs()?;
    if tabs.iter().any(|tab| tab.slot == slot) {
        Ok(())
    } else {
        Err(ControlError::NotFound(format!(
            "La pestaña {slot} no está abierta."
        )))
    }
}

fn mutate(result: Result<(), ControlError>, slot: u64, _action: &str) -> Response {
    match result {
        Ok(()) => Response::json(200, &json!({ "ok": true, "slot": slot })),
        Err(error) => from_control(error),
    }
}

fn from_control(error: ControlError) -> Response {
    Response::error(error.status(), error.message())
}

fn from_bridge(error: BridgeError) -> Response {
    Response::error(error.status(), &error.message())
}

fn json_body(request: &Request) -> Result<Value, Response> {
    if request.body.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(request.body.trim())
        .map_err(|_| Response::error(400, "El cuerpo no es JSON válido."))
}

fn object_body(request: &Request) -> Result<Value, Response> {
    match json_body(request)? {
        Value::Object(map) => Ok(Value::Object(map)),
        _ => Err(Response::error(400, "El cuerpo debe ser un objeto JSON.")),
    }
}

fn optional_u64(body: Option<&Value>, key: &str) -> Result<Option<u64>, Response> {
    let Some(body) = body else {
        return Ok(None);
    };
    if !body
        .as_object()
        .map(|map| map.contains_key(key))
        .unwrap_or(false)
    {
        return Ok(None);
    }
    match body.get(key) {
        Some(Value::Number(number)) => number
            .as_u64()
            .map(Some)
            .ok_or_else(|| Response::error(400, &format!("{key} debe ser un entero >= 0."))),
        Some(Value::Null) => Ok(None),
        _ => Err(Response::error(
            400,
            &format!("{key} debe ser un entero >= 0."),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Fake {
        inner: Mutex<FakeInner>,
    }

    struct FakeInner {
        tabs: Vec<TabSnapshot>,
        evals: Vec<(u64, String)>,
        payload: String,
        fail: Option<ControlError>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                inner: Mutex::new(FakeInner {
                    tabs: vec![TabSnapshot::basic(2, "tab-2", Some("https://muse.ai/".into()), 1.0, false)],
                    evals: Vec::new(),
                    payload: r#"{"ok":true,"value":{"account":"a@b.co","header":"a@b.co Idle","status":"idle","status_text":"Idle","messages":[{"text":"Hola","role":"assistant"}],"actions":[{"index":0,"text":"Déjalo así por ahora"}],"input_ready":true,"composer":{"kind":"textarea","placeholder":"+ Message"}}}"#.into(),
                    fail: None,
                }),
            }
        }
    }

    impl TabControl for Fake {
        fn list_tabs(&self) -> Result<Vec<TabSnapshot>, ControlError> {
            Ok(self.inner.lock().unwrap().tabs.clone())
        }
        fn open_tabs(
            &self,
            url: &str,
            count: u32,
            slot: Option<u64>,
        ) -> Result<Vec<TabSnapshot>, ControlError> {
            let mut guard = self.inner.lock().unwrap();
            let slot = slot.unwrap_or(7);
            let tab = TabSnapshot::basic(
                slot,
                format!("tab-{slot}"),
                Some(url.to_string()),
                1.0,
                false,
            );
            let mut opened = vec![tab.clone()];
            if count > 1 && slot == 7 {
                opened.push(TabSnapshot::basic(
                    8,
                    "tab-8",
                    Some(url.to_string()),
                    1.0,
                    false,
                ));
            }
            guard.tabs.extend(opened.iter().cloned());
            Ok(opened)
        }
        fn refresh_tab(&self, slot: u64) -> Result<(), ControlError> {
            if self
                .inner
                .lock()
                .unwrap()
                .tabs
                .iter()
                .any(|tab| tab.slot == slot)
            {
                Ok(())
            } else {
                Err(ControlError::NotFound(format!(
                    "La pestaña {slot} no está abierta."
                )))
            }
        }
        fn close_tab(&self, slot: u64) -> Result<(), ControlError> {
            let mut guard = self.inner.lock().unwrap();
            let before = guard.tabs.len();
            guard.tabs.retain(|tab| tab.slot != slot);
            if guard.tabs.len() == before {
                Err(ControlError::NotFound(format!(
                    "La pestaña {slot} no está abierta."
                )))
            } else {
                Ok(())
            }
        }
        fn eval_in_page(&self, slot: u64, javascript: &str) -> Result<String, ControlError> {
            let mut guard = self.inner.lock().unwrap();
            guard.evals.push((slot, javascript.to_string()));
            if let Some(error) = guard.fail.take() {
                return Err(error);
            }
            Ok(guard.payload.clone())
        }
    }

    fn ctx<'a>(fake: &'a Fake, token: &'a str) -> Ctx<'a> {
        Ctx {
            token,
            port: 17321,
            tabs: fake,
        }
    }

    fn call(fake: &Fake, method: &str, path: &str, token: Option<&str>, body: &str) -> Response {
        call_host(fake, method, path, token, "127.0.0.1:17321", body)
    }

    fn call_host(
        fake: &Fake,
        method: &str,
        path: &str,
        token: Option<&str>,
        host: &str,
        body: &str,
    ) -> Response {
        let mut headers = vec![("host".into(), host.into())];
        if let Some(token) = token {
            headers.push(("authorization".into(), format!("Bearer {token}")));
        }
        let request = Request {
            method: method.into(),
            path: path.into(),
            headers,
            body: body.into(),
        };
        dispatch(&ctx(fake, TOKEN), &request)
    }

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn health_is_public_and_tabs_require_the_token() {
        let fake = Fake::new();
        let health = call(&fake, "GET", "/health", None, "");
        assert_eq!(health.status, 200);
        assert!(!health.body.contains(TOKEN));
        assert_eq!(call(&fake, "GET", "/tabs", None, "").status, 401);
        assert_eq!(call(&fake, "GET", "/tabs", Some("nope"), "").status, 401);
        let ok = call(&fake, "GET", "/tabs", Some(TOKEN), "");
        assert_eq!(ok.status, 200);
        assert!(ok.body.contains("\"slot\":2"));
        assert!(ok.body.contains("https://muse.ai/"));
    }

    #[test]
    fn rejects_non_loopback_host_and_browser_origin() {
        let fake = Fake::new();
        let response = call_host(&fake, "GET", "/tabs", Some(TOKEN), "evil.example", "");
        assert_eq!(response.status, 403);
        let mut headers = vec![
            ("host".into(), "127.0.0.1:17321".into()),
            ("authorization".into(), format!("Bearer {TOKEN}")),
            ("origin".into(), "https://muse.ai".into()),
        ];
        let request = Request {
            method: "GET".into(),
            path: "/tabs".into(),
            headers: headers.split_off(0),
            body: String::new(),
        };
        assert_eq!(dispatch(&ctx(&fake, TOKEN), &request).status, 403);
    }

    #[test]
    fn open_refresh_close_and_eval_round_trip() {
        let fake = Fake::new();
        let opened = call(
            &fake,
            "POST",
            "/tabs",
            Some(TOKEN),
            r#"{"url":"muse.ai","count":1,"slot":9}"#,
        );
        assert_eq!(opened.status, 200, "{}", opened.body);
        assert!(opened.body.contains("tab-9"));
        assert!(opened.body.contains("https://muse.ai/"));
        assert_eq!(
            call(&fake, "POST", "/tabs/2/refresh", Some(TOKEN), "").status,
            200
        );
        assert_eq!(
            call(&fake, "DELETE", "/tabs/2", Some(TOKEN), "").status,
            200
        );
        assert_eq!(
            call(&fake, "POST", "/tabs/2/close", Some(TOKEN), "").status,
            404
        );

        let evaluated = call(
            &fake,
            "POST",
            "/tabs/9/eval",
            Some(TOKEN),
            r#"{"script":"document.title"}"#,
        );
        assert_eq!(evaluated.status, 200, "{}", evaluated.body);
        let script = fake.inner.lock().unwrap().evals.last().unwrap().1.clone();
        assert!(script.contains("document.title"));
        assert!(!script.contains("eval("));
        assert!(!script.contains("fetch("));
    }

    #[test]
    fn state_send_and_click_use_the_page_bridge() {
        let fake = Fake::new();
        let state = call(&fake, "GET", "/tabs/2/state", Some(TOKEN), "");
        assert_eq!(state.status, 200, "{}", state.body);
        let parsed: Value = serde_json::from_str(&state.body).unwrap();
        assert_eq!(parsed["account"], "a@b.co");
        assert_eq!(parsed["status"], "idle");
        assert_eq!(parsed["actions"][0]["text"], "Déjalo así por ahora");
        assert_eq!(parsed["input_ready"], true);
        assert_eq!(parsed["slot"], 2);
        let script = fake.inner.lock().unwrap().evals.last().unwrap().1.clone();
        assert!(script.contains("readState"));

        let sent = call(
            &fake,
            "POST",
            "/tabs/2/send",
            Some(TOKEN),
            r#"{"text":"Sigue con el siguiente."}"#,
        );
        assert_eq!(sent.status, 200, "{}", sent.body);
        let script = fake.inner.lock().unwrap().evals.last().unwrap().1.clone();
        assert!(script.contains("sendText"));
        assert!(script.contains("Sigue con el siguiente."));

        let clicked = call(
            &fake,
            "POST",
            "/tabs/2/click",
            Some(TOKEN),
            r#"{"text":"Déjalo así por ahora"}"#,
        );
        assert_eq!(clicked.status, 200, "{}", clicked.body);
        let script = fake.inner.lock().unwrap().evals.last().unwrap().1.clone();
        assert!(script.contains("clickAction"));
        assert!(script.contains("Déjalo así por ahora"));

        fake.inner.lock().unwrap().payload =
            r#"{"ok":false,"error":"No se encontró ese botón."}"#.into();
        let missing = call(
            &fake,
            "POST",
            "/tabs/2/click",
            Some(TOKEN),
            r#"{"index":3}"#,
        );
        assert_eq!(missing.status, 422);
        assert!(missing.body.contains("No se encontró ese botón."));
    }

    #[test]
    fn batch_states_keep_going_when_one_fails() {
        let fake = Fake::new();
        fake.inner
            .lock()
            .unwrap()
            .tabs
            .push(TabSnapshot::basic(3, "tab-3", None, 0.8, true));
        fake.inner.lock().unwrap().fail = Some(ControlError::Timeout(
            "Tiempo de espera agotado esperando el resultado de la pestaña.".into(),
        ));
        let response = call(&fake, "GET", "/tabs/states", Some(TOKEN), "");
        assert_eq!(response.status, 200, "{}", response.body);
        let parsed: Value = serde_json::from_str(&response.body).unwrap();
        assert_eq!(parsed["tabs"].as_array().unwrap().len(), 2);
        assert!(parsed["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tab| tab["ok"] == false));
    }

    #[test]
    fn token_compare_rejects_different_lengths() {
        assert!(tokens_equal(TOKEN, TOKEN));
        assert!(!tokens_equal("0123456789abcdef0123456789abcdee", TOKEN));
        assert!(!tokens_equal("short", TOKEN));
        assert!(!tokens_equal("", TOKEN));
        assert!(!host_allowed("0.0.0.0:17321", 17321));
        assert!(host_allowed("127.0.0.1:17321", 17321));
        assert!(!host_allowed("127.0.0.1:1", 17321));
    }
}
