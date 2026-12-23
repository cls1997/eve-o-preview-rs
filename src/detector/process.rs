use super::{Live, protocol};
use crate::storage::Detector;
use serde_json::{Value as V, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};
pub struct Process {
    pub child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    timeout: Duration,
    _job: crate::platform::Job,
}
impl Process {
    pub fn start(d: &Detector, live: Live) -> Result<Self, String> {
        let mut cmd = Command::new(&d.command);
        cmd.args(&d.args)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("PYTHONIOENCODING", "utf-8");
        if !d.working_directory.is_empty() {
            cmd.current_dir(&d.working_directory);
        }
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let job = crate::platform::Job::attach(&child)?;
        let mut err = child.stderr.take().unwrap();
        tokio::spawn(async move {
            let mut buf = [0; 1024];
            while let Ok(n) = err.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                let mut l = live.lock();
                l.log
                    .push_back(String::from_utf8_lossy(&buf[..n]).into_owned());
                if l.log.len() > 32 {
                    l.log.pop_front();
                }
            }
        });
        Ok(Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            timeout: Duration::from_millis(d.timeout_ms),
            _job: job,
        })
    }
    pub async fn call(&mut self, req: &V) -> Result<V, String> {
        let mut data = serde_json::to_vec(req).unwrap();
        data.push(10);
        tokio::time::timeout(self.timeout, async {
            self.input
                .write_all(&data)
                .await
                .map_err(|e| e.to_string())?;
            let mut line = String::new();
            (&mut self.output)
                .take(1048576)
                .read_line(&mut line)
                .await
                .map_err(|e| e.to_string())?;
            if !line.ends_with('\n') {
                return Err("响应过长或进程退出".into());
            }
            let v: V = serde_json::from_str(&line).map_err(|e| format!("响应无法解析 {e}"))?;
            if v["request_id"] != req["request_id"] {
                return Err("请求 ID 不匹配".into());
            }
            Ok(v)
        })
        .await
        .map_err(|_| "请求超时".to_string())?
    }
    pub async fn handshake(&mut self) -> Result<V, String> {
        self.describe(false).await
    }
    pub async fn describe(&mut self, legacy: bool) -> Result<V, String> {
        let mut req = json!({"type":"describe","protocol_version":1,"request_id":"hello"});
        if !legacy {
            req["supported_versions"] = json!([2, 1]);
        }
        let v = self.call(&req).await?;
        protocol::describe(&v)?;
        if legacy && v["protocol_version"] != 1 {
            return Err("旧版握手需要 v1".into());
        }
        Ok(v)
    }
}
