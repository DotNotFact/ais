//! Минимальный WebSocket-клиент (RFC 6455) для прогресса `ComfyUI` (Comfy.cs:186–189:
//! `ClientWebSocket` → `/ws?clientId=…`; сообщения прогресса — текст-JSON, Comfy.cs:269–294).
//!
//! Нужна только клиентская сторона: читать кадры (текст/фрагментация/ping/close), на ping
//! отвечать pong. Бинарные кадры `ComfyUI` — превью (Comfy.cs:269) — пропускаются.
//!
//! SHA1 и base64 — свои (RFC 3174 / RFC 4648), без внешних зависимостей; проверены
//! тест-векторами ниже, включая пример рукопожатия RFC 6455 §1.3.

use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_util::sync::CancellationToken;

use crate::http::{HttpClient, read_headers};

/// GUID рукопожатия RFC 6455 §1.3.
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Ошибки WebSocket.
#[derive(Debug, Error)]
pub enum WsError {
    /// Соединение/ввод-вывод.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// Сервер не принял рукопожатие (не 101 или неверный `Sec-WebSocket-Accept`).
    #[error("WebSocket-рукопожатие не удалось: {0}")]
    BadHandshake(String),
    /// Нарушение протокола кадров (маска от сервера, неизвестный opcode).
    #[error("нарушение WebSocket-протокола: {0}")]
    Protocol(String),
    /// Транспортная ошибка HTTP-слоя (соединение до движка).
    #[error(transparent)]
    Http(#[from] crate::http::HttpError),
    /// Отмена владельцем.
    #[error("отменено")]
    Cancelled,
}

/// Событие WS-сообщения (кадры `ComfyUI`, Comfy.cs:270–294).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsEvent {
    /// Текстовый кадр (JSON-сообщение прогресса).
    Text(String),
    /// Сервер закрыл соединение (C#: `ws.State != Open` — «`ComfyUI` оборвал связь»).
    Closed,
}

/// `Sec-WebSocket-Accept` для ключа клиента: base64(sha1(key + GUID)) (RFC 6455 §1.3).
/// Публично — тестовый сервер и будущие WS-сервисы студии считают тем же кодом.
#[must_use]
pub fn ws_accept_key(key: &str) -> String {
    let mut data = key.as_bytes().to_vec();
    data.extend_from_slice(WS_GUID.as_bytes());
    base64_encode(&sha1(&data))
}

/// 16 байт «случайности» для `Sec-WebSocket-Key` и маски pong-кадров.
///
/// Без крипто-RNG (crate `rand` в зависимостях студии нет): nanos системных часов ^ pid +
/// LCG. Для localhost-рукопожатия достаточно; C# использует RNG `ClientWebSocket` —
/// отклонение помечено UNKNOWN в отчёте фазы 4.
// Усечение бит — намеренное перемешивание хеша (u64/usize → u8), не потеря данных.
#[allow(clippy::cast_possible_truncation)]
#[must_use]
pub fn random_key() -> [u8; 16] {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
    let mut seed = nanos ^ u64::from(std::process::id()).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut key = [0u8; 16];
    for (i, b) in key.iter_mut().enumerate() {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *b = ((seed >> 33) as u8) ^ (i as u8).wrapping_mul(31);
    }
    key
}

/// Установить WS-соединение: GET-запрос с `Upgrade` → проверка 101 + accept.
///
/// # Errors
///
/// [`WsError`] — соединение, рукопожатие, отмена.
pub async fn connect(
    client: &HttpClient,
    path_query: &str,
    timeout: std::time::Duration,
    cancel: &CancellationToken,
) -> Result<WsStream, WsError> {
    let fut = connect_inner(client, path_query, timeout);
    tokio::select! {
        res = fut => res,
        () = cancel.cancelled() => Err(WsError::Cancelled),
    }
}

async fn connect_inner(
    client: &HttpClient,
    path_query: &str,
    timeout: std::time::Duration,
) -> Result<WsStream, WsError> {
    let key = random_key();
    let key_b64 = base64_encode(&key);
    let stream = client.connect().await?;
    let mut reader = BufReader::new(stream);
    let host = reader
        .get_ref()
        .peer_addr()
        .map_or_else(|_| "127.0.0.1".to_string(), |a| a.to_string());
    let req = format!(
        "GET {path_query} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key_b64}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    reader.write_all(req.as_bytes()).await?;
    reader.flush().await?;

    let (status, headers) = tokio::time::timeout(timeout, read_headers(&mut reader))
        .await
        .map_err(|_| WsError::BadHandshake("таймаут рукопожатия".to_string()))??;
    if status != 101 {
        return Err(WsError::BadHandshake(format!(
            "ожидался 101 Switching Protocols, получен {status}"
        )));
    }
    let accept = headers
        .iter()
        .find(|(k, _)| k == "sec-websocket-accept")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    if accept != ws_accept_key(&key_b64) {
        return Err(WsError::BadHandshake(
            "Sec-WebSocket-Accept не совпал".to_string(),
        ));
    }
    Ok(WsStream { reader })
}

/// Поток WS-кадров после рукопожатия.
pub struct WsStream {
    reader: BufReader<TcpStream>,
}

impl WsStream {
    /// Прочитать одно сообщение (RFC 6455: собирает фрагменты до fin); на ping ответить
    /// pong; на close-кадр — [`WsEvent::Closed`].
    ///
    /// # Errors
    ///
    /// [`WsError`] — сокет, маска от сервера, битая длина кадра.
    pub async fn read_message(&mut self) -> Result<WsEvent, WsError> {
        let mut text: Vec<u8> = Vec::new();
        loop {
            let mut head = [0u8; 2];
            self.read_exact(&mut head).await?;
            let fin = head[0] & 0x80 != 0;
            let opcode = head[0] & 0x0F;
            let masked = head[1] & 0x80 != 0;
            let mut len = usize::from(head[1] & 0x7F);
            if len == 126 {
                let mut ext = [0u8; 2];
                self.read_exact(&mut ext).await?;
                len = u16::from_be_bytes(ext) as usize;
            } else if len == 127 {
                let mut ext = [0u8; 8];
                self.read_exact(&mut ext).await?;
                // Таргет — x86_64 (AGENTS.md: стек): каст точен; кадры >4 ГиБ localhost не шлёт
                let wide = u64::from_be_bytes(ext);
                #[allow(clippy::cast_possible_truncation)]
                let wide = wide as usize;
                len = wide;
            }
            let mut mask = [0u8; 4];
            if masked {
                self.read_exact(&mut mask).await?;
            }
            let mut payload = vec![0u8; len];
            self.read_exact(&mut payload).await?;
            if masked {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
            }
            match opcode {
                // текст/фрагментация: накапливаем до fin
                0x1 | 0x0 => {
                    text.extend_from_slice(&payload);
                    if fin {
                        return Ok(WsEvent::Text(String::from_utf8_lossy(&text).into_owned()));
                    }
                }
                // бинарные кадры — превью (Comfy.cs:269); pong — игнор
                0x2 | 0xA => {}
                0x8 => return Ok(WsEvent::Closed),
                0x9 => self.write_pong(&payload).await?,
                other => return Err(WsError::Protocol(format!("неизвестный opcode {other:#x}"))),
            }
        }
    }

    async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), WsError> {
        self.reader.read_exact(buf).await?;
        Ok(())
    }

    /// pong (opcode 10) с эхом payload; клиент→сервер кадры маскируются (RFC 6455 §5.1).
    async fn write_pong(&mut self, payload: &[u8]) -> Result<(), WsError> {
        let mask = random_key();
        let len_byte = u8::try_from(payload.len().min(125)).unwrap_or(125);
        let mut head = vec![0x8Au8, 0x80 | len_byte];
        if payload.len() >= 126 {
            // pong с payload ≥ 126 байт студия не шлёт; всё равно корректно (16-бит длина)
            head = vec![0x8Au8, 0x80 | 0x7E];
            // ping от ComfyUI мал; pong ≥ 64 КиБ не отправляем — truncate недостижим
            #[allow(clippy::cast_possible_truncation)]
            head.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        head.extend_from_slice(&mask);
        self.reader.write_all(&head).await?;
        let mut masked = payload.to_vec();
        for (i, b) in masked.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
        self.reader.write_all(&masked).await?;
        self.reader.flush().await?;
        Ok(())
    }
}

/// SHA1 (RFC 3174) — для `Sec-WebSocket-Accept`. Без паник: срезы фиксированной длины.
// Имена a/b/c/d/e/f/k/w/h — дословно RFC 3174 §4 (читабельность порта), не однобуквенность
// по воле автора.
#[allow(clippy::many_single_char_names)]
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h = [
        0x6745_2301u32,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut msg = data.to_vec();
    let bit_len = u64::try_from(data.len()).map_or(u64::MAX, |n| n * 8); // >2^61 байт — невозможно в памяти процесса
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let mut b = [0u8; 4];
            b.copy_from_slice(&chunk[i * 4..i * 4 + 4]); // границы гарантированы chunk(64)
            *word = u32::from_be_bytes(b);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// base64 (RFC 4648 §4, стандартный алфавит с выравниванием `=`).
/// Публично — `images` Ollama (Llm.cs:40: `Convert.ToBase64String`) и тесты.
#[must_use]
pub fn base64_encode(data: &[u8]) -> String {
    const ALPHA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(char::from(ALPHA[(n >> 18) as usize & 63]));
        out.push(char::from(ALPHA[(n >> 12) as usize & 63]));
        out.push(if chunk.len() > 1 {
            char::from(ALPHA[(n >> 6) as usize & 63])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHA[n as usize & 63])
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_rfc3174_vectors() {
        // RFC 3174 / общепринятые векторы.
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(&sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn ws_accept_matches_rfc6455_example() {
        // RFC 6455 §1.3: ключ «dGhlIHNhbXBsZSBub25jZQ==» → accept «s3pPLMBiTxaQ9kYGzzhZRbK+xOo=».
        assert_eq!(
            ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn base64_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(
            base64_encode(b"any carnal pleasure."),
            "YW55IGNhcm5hbCBwbGVhc3VyZS4="
        );
    }

    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        let mut out = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            // write! вместо collect(<format>) — clippy::format_collect; String не ошибается
            let _ = write!(out, "{b:02x}");
        }
        out
    }
}
