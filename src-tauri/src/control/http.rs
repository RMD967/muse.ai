//! HTTP/1.1 mínimo para la API local: una petición por conexión.

use serde::Serialize;

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    pub fn json(status: u16, value: &impl Serialize) -> Self {
        let body = serde_json::to_string(value).unwrap_or_else(|_| {
            "{\"ok\":false,\"error\":\"No se pudo serializar la respuesta.\"}".to_string()
        });
        Self { status, body }
    }

    pub fn error(status: u16, message: &str) -> Self {
        Self::json(
            status,
            &serde_json::json!({ "ok": false, "error": message }),
        )
    }

    pub fn to_http(&self) -> Vec<u8> {
        let reason = reason_phrase(self.status);
        let header = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {len}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n",
            status = self.status,
            reason = reason,
            len = self.body.len(),
        );
        let mut bytes = header.into_bytes();
        bytes.extend_from_slice(self.body.as_bytes());
        bytes
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        504 => "Gateway Timeout",
        _ => "Error",
    }
}

const MAX_HEADERS: usize = 32 * 1024;
const MAX_BODY: usize = 1024 * 1024;

pub fn read_request(stream: &mut impl std::io::Read) -> Result<Request, Response> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if buf.len() > MAX_HEADERS {
            return Err(Response::error(431, "Encabezados demasiado grandes."));
        }
        match stream.read(&mut tmp) {
            Ok(0) => {
                return Err(Response::error(
                    400,
                    "Conexión cerrada antes de la petición.",
                ))
            }
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
                    break pos;
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::TimedOut
                    || error.kind() == std::io::ErrorKind::WouldBlock =>
            {
                return Err(Response::error(
                    408,
                    "Tiempo de espera leyendo la petición.",
                ));
            }
            Err(_) => return Err(Response::error(400, "No se pudo leer la petición.")),
        }
    };

    let head = std::str::from_utf8(&buf[..header_end])
        .map_err(|_| Response::error(400, "Los encabezados no son UTF-8."))?;
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split(' ');
    let method = parts
        .next()
        .filter(|part| !part.is_empty())
        .ok_or_else(|| Response::error(400, "Línea de petición inválida."))?
        .to_string();
    let raw_path = parts
        .next()
        .filter(|part| part.starts_with('/'))
        .ok_or_else(|| Response::error(400, "La ruta debe empezar por /."))?;
    let path = raw_path.split('?').next().unwrap_or(raw_path).to_string();
    if parts.next().is_none() {
        return Err(Response::error(400, "Línea de petición inválida."));
    }

    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(Response::error(400, "Encabezado inválido."));
        };
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }

    if headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("transfer-encoding"))
    {
        return Err(Response::error(
            411,
            "Usa Content-Length; la API no acepta chunked.",
        ));
    }

    let content_length = match headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .count()
    {
        0 => 0usize,
        1 => headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.parse::<usize>().ok())
            .ok_or_else(|| Response::error(400, "Content-Length inválido."))?,
        _ => return Err(Response::error(400, "Content-Length repetido.")),
    };
    if content_length > MAX_BODY {
        return Err(Response::error(413, "El cuerpo supera 1 MB."));
    }

    let mut body = buf.split_off(header_end + 4);
    while body.len() < content_length {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&tmp[..n]),
            Err(error)
                if error.kind() == std::io::ErrorKind::TimedOut
                    || error.kind() == std::io::ErrorKind::WouldBlock =>
            {
                return Err(Response::error(408, "Tiempo de espera leyendo el cuerpo."));
            }
            Err(_) => return Err(Response::error(400, "No se pudo leer el cuerpo.")),
        }
        if body.len() > MAX_BODY {
            return Err(Response::error(413, "El cuerpo supera 1 MB."));
        }
    }
    if body.len() < content_length {
        return Err(Response::error(400, "El cuerpo llegó incompleto."));
    }
    body.truncate(content_length);
    let body =
        String::from_utf8(body).map_err(|_| Response::error(400, "El cuerpo no es UTF-8."))?;
    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_json_post() {
        let raw = "POST /tabs/3/send HTTP/1.1\r\nHost: 127.0.0.1:17321\r\nAuthorization: Bearer abc\r\nContent-Type: application/json\r\nContent-Length: 15\r\n\r\n{\"text\":\"hola\"}";
        let req = read_request(&mut Cursor::new(raw.as_bytes())).unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/tabs/3/send");
        assert_eq!(req.header("authorization"), Some("Bearer abc"));
        assert_eq!(req.body, "{\"text\":\"hola\"}");
    }

    #[test]
    fn strips_query_and_rejects_chunked() {
        let raw = "GET /tabs?x=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\n\r\n";
        let err = read_request(&mut Cursor::new(raw.as_bytes())).unwrap_err();
        assert_eq!(err.status, 411);
        let ok = "GET /health?ready=1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        let req = read_request(&mut Cursor::new(ok.as_bytes())).unwrap();
        assert_eq!(req.path, "/health");
    }

    #[test]
    fn response_is_json_and_closes() {
        let bytes = Response::error(401, "no").to_http();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with("HTTP/1.1 401 Unauthorized\r\n"), "{text}");
        assert!(text.contains("Connection: close\r\n"), "{text}");
        assert!(
            text.contains("\"error\":\"no\"") || text.contains("\"error\": \"no\""),
            "{text}"
        );
    }
}
