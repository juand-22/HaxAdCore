use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
};
use webrtc::{
    api::APIBuilder,
    data_channel::{data_channel_init::RTCDataChannelInit, RTCDataChannel},
    ice_transport::ice_server::RTCIceServer,
    peer_connection::{configuration::RTCConfiguration, RTCPeerConnection},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub enum Incoming {
    Signal(Value),
    Packet(u64, bytes::Bytes),
}
type Events = crossbeam_channel::Sender<Incoming>;
fn emit(tx: &Events, id: u64, event: &str, data: Value) {
    let _ = tx.send(Incoming::Signal(json!({"id":id,"event":event,"data":data})));
}
fn endpoint(url: &str, scheme: &str) -> bool {
    url.strip_prefix(scheme)
        .and_then(|s| s.split('/').next())
        .is_some_and(|h| {
            h == "haxball.com"
                || (h.ends_with(".haxball.com")
                    && h.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)))
        })
}
pub struct Transport {
    tx: Events,
    sockets: HashMap<u64, UnboundedSender<Message>>,
    peers: HashMap<u64, Arc<RTCPeerConnection>>,
    channels: HashMap<(u64, u16), Arc<RTCDataChannel>>,
}
impl Transport {
    pub fn new(tx: Events) -> Self {
        Self {
            tx,
            sockets: HashMap::new(),
            peers: HashMap::new(),
            channels: HashMap::new(),
        }
    }
    pub async fn send_packet(&self, id: u64, index: u8, data: &[u8]) -> Result<()> {
        let ch = self.channels.get(&(id, index as u16)).ok_or("canal")?;
        ch.send(&bytes::Bytes::copy_from_slice(data)).await?;
        Ok(())
    }
    pub async fn request(&mut self, msg: Value) -> Result<Value> {
        let id = msg["id"].as_u64().ok_or("id")?;
        let arg = &msg["arg"];
        let tx = self.tx.clone();
        match msg["op"].as_str().unwrap_or_default() {
            "fetch" => {
                let url = arg["url"].as_str().unwrap_or("").to_owned();
                if url != "https://www.haxball.com/rs/api/host" {
                    return Err("URL de sala inválida".into());
                }
                let body = arg["body"].as_str().unwrap_or("").to_owned();
                tokio::task::spawn_blocking(move || {
                    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
                    let agent: ureq::Agent = ureq::Agent::config_builder()
                        .timeout_global(Some(Duration::from_secs(12)))
                        .max_redirects(0)
                        .tls_config(
                            TlsConfig::builder()
                                .provider(TlsProvider::NativeTls)
                                .root_certs(RootCerts::PlatformVerifier)
                                .build(),
                        )
                        .build()
                        .into();
                    let reply = agent
                        .post(url)
                        .header("Content-Type", "application/x-www-form-urlencoded")
                        .send(body.as_str())
                        .ok()
                        .and_then(|mut r| {
                            r.body_mut().with_config().limit(65536).read_to_vec().ok()
                        })
                        .and_then(|b| serde_json::from_slice(&b).ok());
                    if let Some(v) = reply {
                        emit(&tx, id, "http", v)
                    } else {
                        emit(&tx, id, "error", Value::Null)
                    }
                });
            }
            "socket" => {
                let url = arg.as_str().ok_or("url")?;
                if !endpoint(url, "wss://") {
                    return Err("Servidor no permitido".into());
                }
                let mut req = url.into_client_request()?;
                req.headers_mut()
                    .insert("Origin", "https://www.haxball.com".parse()?);
                req.headers_mut()
                    .insert("User-Agent", "HaxNative/1.0".parse()?);
                req.headers_mut()
                    .insert("Cache-Control", "no-cache".parse()?);
                req.headers_mut().insert("Pragma", "no-cache".parse()?);
                let (out, mut input) = unbounded_channel();
                self.sockets.insert(id, out);
                tokio::spawn(async move {
                    let mut ws =
                        match tokio::time::timeout(Duration::from_secs(12), connect_async(req))
                            .await
                        {
                            Ok(Ok((ws, _))) => ws,
                            result => {
                                #[cfg(test)]
                                if let Ok(Err(err)) = &result {
                                    eprintln!("WS handshake failed: {err}");
                                }
                                let _ = result;
                                emit(&tx, id, "error", Value::Null);
                                return;
                            }
                        };
                    emit(&tx, id, "open", Value::Null);
                    let mut code = 1006;
                    loop {
                        tokio::select! {
                          cmd=input.recv()=>match cmd{
                            Some(m)=>if ws.send(m).await.is_err(){break},
                            None=>{let _=ws.close(None).await;return}
                          },
                          packet=ws.next()=>match packet{
                            Some(Ok(Message::Binary(b)))=>emit(&tx,id,"message",json!(b.as_ref())),
                            Some(Ok(Message::Close(c)))=>{if let Some(c)=c{code=u16::from(c.code)}break},
                            Some(Ok(_))=>{},
                            _=>break
                          }
                        }
                    }
                    emit(&tx, id, "close", json!(code));
                });
            }
            "send" => {
                let data: Vec<u8> = serde_json::from_value(arg.clone())?;
                // A server can close immediately after the handshake. Its close
                // code is already queued and must take precedence over a late send.
                if let Some(socket) = self.sockets.get(&id) {
                    let _ = socket.send(Message::Binary(data.into()));
                }
            }
            "close" => {
                self.sockets.remove(&id);
                self.channels.retain(|(n, _), _| *n != id);
                if let Some(peer) = self.peers.remove(&id) {
                    tokio::spawn(async move {
                        let _ = peer.close().await;
                    });
                }
            }
            "peer" => {
                let mut config = RTCConfiguration::default();
                if arg["iceServers"].as_array().is_some_and(|v| !v.is_empty()) {
                    config.ice_servers.push(RTCIceServer {
                        urls: vec!["stun:stun.l.google.com:19302".into()],
                        ..Default::default()
                    });
                }
                let peer = APIBuilder::new()
                    .build()
                    .new_peer_connection(config)
                    .await?;
                let ice = tx.clone();
                peer.on_ice_candidate(Box::new(move |c| {
                    emit(
                        &ice,
                        id,
                        "candidate",
                        json!(c.and_then(|v| v.to_json().ok()).map(|mut candidate| {
                            // The single negotiated application m-line uses MID 0.
                            candidate.sdp_mid = Some("0".into());
                            candidate
                        })),
                    );
                    Box::pin(async {})
                }));
                peer.on_ice_connection_state_change(Box::new(move |s| {
                    emit(&tx, id, "state", json!(s.to_string()));
                    Box::pin(async {})
                }));
                self.peers.insert(id, Arc::new(peer));
            }
            op => {
                let peer = self.peers.get(&id).ok_or("peer")?;
                match op {
                    "channel" => {
                        let index = arg["id"].as_u64().ok_or("id")? as u16;
                        let opts = RTCDataChannelInit {
                            ordered: arg["ordered"].as_bool(),
                            negotiated: Some(index),
                            max_retransmits: arg["maxRetransmits"].as_u64().map(|v| v as u16),
                            ..Default::default()
                        };
                        let ch = peer
                            .create_data_channel(arg["label"].as_str().unwrap_or(""), Some(opts))
                            .await?;
                        let open = tx.clone();
                        let close = tx.clone();
                        ch.on_open(Box::new(move || {
                            emit(&open, id, "dcopen", json!({"index":index}));
                            Box::pin(async {})
                        }));
                        ch.on_close(Box::new(move || {
                            emit(&close, id, "dcclose", json!({"index":index}));
                            Box::pin(async {})
                        }));
                        ch.on_message(Box::new(move |msg| {
                            let _ = tx.send(Incoming::Packet(id, msg.data));
                            Box::pin(async {})
                        }));
                        self.channels.insert((id, index), ch);
                    }
                    "offer" => return Ok(json!(peer.create_offer(None).await?)),
                    "answer" => return Ok(json!(peer.create_answer(None).await?)),
                    "local" => {
                        peer.set_local_description(serde_json::from_value(arg.clone())?)
                            .await?
                    }
                    "remote" => {
                        peer.set_remote_description(serde_json::from_value(arg.clone())?)
                            .await?
                    }
                    "ice" => {
                        peer.add_ice_candidate(serde_json::from_value(arg.clone())?)
                            .await?
                    }
                    _ => return Err("Operación desconocida".into()),
                }
            }
        }
        Ok(Value::Null)
    }
    pub async fn shutdown(&mut self) {
        self.sockets.clear();
        self.channels.clear();
        for (_, pc) in self.peers.drain() {
            let _ = pc.close().await;
        }
    }
}
