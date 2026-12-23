//! Explicit, blocking local text provider. Run on a worker thread.
use reqwest::{
    blocking::{Client, RequestBuilder},
    redirect::Policy,
};
use serde_json::{Value, json};
use std::{io::Read, time::Duration};

pub struct Muse {
    client: Client,
    base: String,
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

impl Muse {
    pub fn local(port: u16) -> Result<Self> {
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(120))
            .build()?;
        Ok(Self {
            client,
            base: format!("http://127.0.0.1:{port}/v1"),
        })
    }

    pub fn models(&self) -> Result<Vec<String>> {
        let response = read_json(self.client.get(format!("{}/models", self.base)))?;
        response["data"]
            .as_array()
            .ok_or("invalid Muse model list")?
            .iter()
            .map(|item| {
                item["id"]
                    .as_str()
                    .filter(|id| !id.trim().is_empty())
                    .map(String::from)
                    .ok_or_else(|| "invalid model ID".into())
            })
            .collect()
    }

    pub fn chat(&self, model: &str, prompt: &str) -> Result<String> {
        if prompt.trim().is_empty() {
            return Err("empty prompt".into());
        }
        if !self.models()?.iter().any(|id| id == model) {
            return Err("requested Muse model unavailable".into());
        }
        Self::answer(&read_json(self.request(model, prompt))?)
    }
    fn request(&self, model: &str, prompt: &str) -> RequestBuilder {
        self.client
            .post(format!("{}/chat/completions", self.base))
            .json(&json!({
                "model":model,"messages":[{"role":"user","content":prompt}],
                "stream":false,"max_tokens":500,"reasoning_effort":"low"
            }))
    }
    fn answer(response: &Value) -> Result<String> {
        let choice = &response["choices"][0];
        if choice["finish_reason"] == "length" {
            return Err("Muse output truncated".into());
        }
        choice["message"]["content"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(String::from)
            .ok_or_else(|| "missing Muse answer".into())
    }
}

fn read_json(request: RequestBuilder) -> Result<Value> {
    let response = request.send()?;
    if !response.status().is_success() {
        return Err(format!("Muse HTTP {}", response.status()).into());
    }
    let mut bytes = Vec::new();
    response.take(1048577).read_to_end(&mut bytes)?;
    if bytes.len() > 1048576 {
        return Err("Muse response exceeds 1 MiB".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "invalid Muse JSON".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_input_stays_local() {
        assert_eq!(
            Muse::local(8000)
                .unwrap()
                .chat("test", " ")
                .unwrap_err()
                .to_string(),
            "empty prompt"
        );
    }
    #[test]
    fn chat_contract() {
        let req = Muse::local(8000)
            .unwrap()
            .request("glimmer_1_5", "안녕")
            .build()
            .unwrap();
        assert_eq!(
            req.url().as_str(),
            "http://127.0.0.1:8000/v1/chat/completions"
        );
        let body: Value = serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["messages"][0]["content"], "안녕");
        assert_eq!(body["stream"], false);
        assert_eq!(
            Muse::answer(&json!({"choices":[{"message":{"content":"ok"}}]})).unwrap(),
            "ok"
        );
    }
    #[test]
    fn reject_incomplete_answers() {
        assert!(Muse::answer(&json!({})).is_err());
        assert!(
            Muse::answer(
                &json!({"choices":[{"finish_reason":"length","message":{"content":"partial"}}]})
            )
            .is_err()
        );
    }
    #[test]
    #[ignore = "requires permission to bind a loopback listener"]
    fn discover_then_generate() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let muse = Muse::local(listener.local_addr().unwrap().port()).unwrap();
        let server = std::thread::spawn(move || {
            for (route, body) in [
                ("GET /v1/models", json!({"data":[{"id":"glimmer_1_5"}]})),
                (
                    "POST /v1/chat/completions",
                    json!({"choices":[{"message":{"content":"안녕"}}]}),
                ),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&socket);
                let mut lines = reader.by_ref().lines();
                assert!(lines.next().unwrap().unwrap().starts_with(route));
                let mut size = 0;
                for line in lines {
                    let line = line.unwrap();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                        size = n.parse().unwrap()
                    }
                }
                if route.starts_with("POST") {
                    let mut buf = vec![0; size];
                    reader.read_exact(&mut buf).unwrap();
                    let request: Value = serde_json::from_slice(&buf).unwrap();
                    assert_eq!(request["messages"][0]["content"], "こんにちは");
                    assert_eq!(request["model"], "glimmer_1_5");
                }
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.to_string().len()
                )
                .unwrap();
            }
        });
        assert_eq!(muse.chat("glimmer_1_5", "こんにちは").unwrap(), "안녕");
        server.join().unwrap();
    }
}
