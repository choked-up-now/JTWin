// Copyright (C) 2026 choked-up-now
// SPDX-License-Identifier: AGPL-3.0-only
use crate::core::ipc::protocol::{Command, Event, PROTOCOL_VERSION};
use crate::core::sys;
use anyhow::{Result, bail};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub struct IpcClient {
    write_stream: TcpStream,
    read_stream: TcpStream,
}

impl IpcClient {
    /// 连接到主程序，如果连不上则拉起主程序并重试
    pub fn connect() -> Result<Self> {
        let stream = Self::connect_to_core()?;
        let mut client = Self {
            write_stream: stream.try_clone()?,
            read_stream: stream,
        };
        client.handshake()?;
        Ok(client)
    }

    pub fn send(&mut self, cmd: &Command) -> Result<()> {
        let line = serde_json::to_string(cmd)?;
        self.write_stream.write_all(line.as_bytes())?;
        self.write_stream.write_all(b"\n")?;
        self.write_stream.flush()?;
        Ok(())
    }

    pub fn get_cloned_read_stream(&self) -> Result<TcpStream> {
        Ok(self.read_stream.try_clone()?)
    }

    pub fn into_write_stream(self) -> TcpStream {
        self.write_stream
    }

    pub fn endpoint_path() -> std::path::PathBuf {
        sys::get_config_dir().join("core.endpoint")
    }

    fn handshake(&mut self) -> Result<()> {
        self.read_stream
            .set_read_timeout(Some(Duration::from_secs(10)))?;
        self.send(&Command::Hello {
            protocol_version: PROTOCOL_VERSION,
        })?;

        let mut buf = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            match self.read_stream.read(&mut byte) {
                Ok(0) => bail!("主程序未响应握手"),
                Ok(1) => {
                    if byte[0] == b'\n' {
                        break;
                    }
                    buf.push(byte[0]);
                }
                Ok(_) => unreachable!(),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    bail!("等待握手响应超时")
                }
                Err(e) => bail!("读取握手响应失败: {}", e),
            }
        }

        self.read_stream.set_read_timeout(None)?;
        let line = String::from_utf8(buf)?;
        match serde_json::from_str::<Event>(line.trim())? {
            Event::HelloAck {
                protocol_version, ..
            } if protocol_version == PROTOCOL_VERSION => Ok(()),
            Event::Fatal { error } => bail!("{}", error),
            _ => bail!("协议握手失败"),
        }
    }

    fn connect_to_core() -> Result<TcpStream> {
        let endpoint_path = Self::endpoint_path();
        if let Ok(content) = std::fs::read_to_string(&endpoint_path)
            && let Ok(addr) = content.trim().parse::<SocketAddr>()
            && let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
        {
            return Ok(stream);
        }

        let exe = std::env::current_exe()?
            .parent()
            .unwrap()
            .join(if cfg!(windows) {
                "jituan.exe"
            } else {
                "jituan"
            });
        if !exe.exists() {
            bail!("找不到主程序: {}", exe.display());
        }
        std::process::Command::new(exe).arg("--no-gui").spawn()?;

        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            if let Ok(content) = std::fs::read_to_string(&endpoint_path)
                && let Ok(addr) = content.trim().parse::<SocketAddr>()
                && let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
            {
                return Ok(stream);
            }
        }
        bail!("主程序启动超时")
    }
}
