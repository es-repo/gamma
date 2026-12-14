use axum::{
    Json, Router,
    extract::{
        Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use qrcode::{QrCode, render::svg};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{net::TcpListener, task::AbortHandle, time::timeout};

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const VERSION: &str = env!("CARGO_PKG_VERSION");
type Shared = Arc<Mutex<Lab>>;

fn token() -> String {
    format!("{:032x}", rand::random::<u128>())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn interfaces() -> Vec<(Ipv4Addr, String)> {
    let mut list = vec![(LOCAL, "Только ноутбук".to_string())];
    for dev in if_addrs::get_if_addrs().unwrap_or_default() {
        if let std::net::IpAddr::V4(ip) = dev.ip()
            && !ip.is_loopback()
            && !ip.is_unspecified()
            && !list.iter().any(|x| x.0 == ip)
        {
            list.push((ip, dev.name));
        }
    }
    list
}

fn preferred_ip() -> Ipv4Addr {
    // UDP route lookup only. No packet is sent.
    let route = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|s| {
            s.connect("192.0.2.1:80")?;
            s.local_addr()
        })
        .ok();
    let list = interfaces();
    list.iter()
        .skip(1)
        .find(|x| route.is_some_and(|a| a.ip() == x.0) && x.0.is_private())
        .or_else(|| list.iter().find(|x| x.0.is_private()))
        .map_or(LOCAL, |x| x.0)
}

mod ring;
use ring::{Card, Ring};
#[derive(Default)]
struct Seat {
    loaded: bool,
    invite: String,
    qr: String,
    key: Option<String>,
    connection: Option<u64>,
    last: Option<Instant>,
    rtt: Option<u64>,
    drops: u32,
}

impl Seat {
    fn invite(&mut self, addr: SocketAddr, session: &str, n: usize) {
        self.loaded = false;
        self.key = None;
        self.connection = None;
        self.last = None;
        self.rtt = None;
        self.invite = format!("http://{addr}/judge#{session}/{n}/{}", token());
        self.qr = QrCode::new(self.invite.as_bytes())
            .unwrap()
            .render::<svg::Color>()
            .min_dimensions(240, 240)
            .build();
    }
}
struct Lab {
    session: String,
    addr: SocketAddr,
    ring: Ring,
    seats: [Seat; 3],
    log: VecDeque<Value>,
    listener: Option<AbortHandle>,
}

impl Lab {
    fn new(addr: SocketAddr, ring: Ring) -> Self {
        let mut lab = Self {
            session: token(),
            addr,
            ring,
            seats: Default::default(),
            log: VecDeque::new(),
            listener: None,
        };
        lab.refresh();
        lab
    }
    fn refresh(&mut self) {
        for (i, seat) in self.seats.iter_mut().enumerate() {
            seat.invite(self.addr, &self.session, i + 1)
        }
        self.record(0, "links_created");
    }
    fn record(&mut self, judge: usize, event: &str) {
        let time = now();
        let message = match event {
            "links_created" => "Коды созданы",
            "connected" => "На связи",
            "disconnected" => "Связь прервана",
            "page_loaded" => "Страница открыта",
            "selected" => "Оценка выбрана",
            "submit_clicked" => "Оценка отправлена",
            "receipt_seen" => "Подтверждение доставлено",
            "send_failed" => "Ошибка отправки",
            "client_error" => "Ошибка пульта",
            "retry" => "Повторная отправка",
            "revoked" => "Код заменён",
            "ack" => "Оценка принята",
            "invalid" => "Оценка отклонена",
            "conflict" => "Оценка уже записана",
            "storage" => "Ошибка записи",
            _ => "Событие",
        };
        let who = if judge == 0 {
            "Система".to_string()
        } else {
            format!("Судья {judge}")
        };
        println!(
            "[{time}] Раунд {} · {who} · {message}",
            self.ring.bout.round
        );
        if self.log.len() >= 1500 {
            self.log.pop_front();
        }
        self.log.push_back(
            json!({"time":time,"judge":judge,"event":event,"round":self.ring.bout.round}),
        );
    }
    fn snapshot(&self, private: bool) -> Value {
        let seats:Vec<_>=self.seats.iter().enumerate().map(|(i,s)|{
            let mut v=json!({"loaded":s.loaded,"paired":s.key.is_some(),"online":s.connection.is_some() && s.last.is_some_and(|t|t.elapsed().as_secs()<10),
                "age":s.last.map(|t|t.elapsed().as_secs()),"rtt":s.rtt,"drops":s.drops,
                "cards":self.ring.bout.cards.each_ref().map(|r|r[i].as_ref().map(|x|[x.red,x.blue]))});
            if private && s.key.is_none() {
                v["link"]=json!(s.invite);
                v["qr"]=json!(s.qr);
            }
            v
        }).collect();
        json!({"version":VERSION,"round":self.ring.bout.round,"seats":seats})
    }
    fn connect(&mut self, hello: Hello, conn: u64) -> Option<usize> {
        let i = hello.seat.checked_sub(1)?;
        let seat = self.seats.get_mut(i)?;
        if hello.session != self.session
            || hello.key.len() != 32
            || !hello.key.bytes().all(|x| x.is_ascii_hexdigit())
        {
            return None;
        }
        if let Some(key) = &seat.key {
            if *key != hello.key {
                return None;
            }
        } else if seat.invite.rsplit('/').next() == Some(&hello.invite) {
            seat.key = Some(hello.key);
        } else {
            return None;
        }
        seat.connection = Some(conn);
        seat.last = Some(Instant::now());
        seat.rtt = None;
        self.record(i + 1, "connected");
        Some(i)
    }
}

#[derive(Deserialize)]
struct Hello {
    session: String,
    seat: usize,
    key: String,
    invite: String,
}

async fn receive(ws: &mut WebSocket) -> Option<Value> {
    if let Some(Ok(Message::Text(s))) = ws.recv().await {
        serde_json::from_str(&s).ok()
    } else {
        None
    }
}
async fn send(ws: &mut WebSocket, v: Value) -> bool {
    matches!(
        timeout(
            Duration::from_secs(3),
            ws.send(Message::Text(v.to_string().into()))
        )
        .await,
        Ok(Ok(()))
    )
}

async fn socket(mut ws: WebSocket, lab: Shared, addr: SocketAddr) {
    let conn = rand::random();
    let Some(hello) = timeout(Duration::from_secs(6), receive(&mut ws))
        .await
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value(v).ok())
    else {
        return;
    };
    let index = {
        let mut data = lab.lock().unwrap();
        if data.addr == addr {
            data.connect(hello, conn)
        } else {
            None
        }
    };
    let Some(i) = index else {
        send(&mut ws, json!({"type":"denied"})).await;
        return;
    };
    let mut ticker = tokio::time::interval(Duration::from_millis(500));
    let mut previous = None;
    let mut ping = None;
    let mut next_ping = Instant::now();
    loop {
        let msg = tokio::select! {
            _=ticker.tick()=>None,
            val=receive(&mut ws)=> match val {Some(v)=>Some(v),None=>break}
        };
        let reply = {
            let mut data = lab.lock().unwrap();

            let seat = &mut data.seats[i];
            if seat.connection != Some(conn) {
                json!({"type":"denied"})
            } else if seat.last.unwrap().elapsed() >= Duration::from_secs(10) {
                break;
            } else if let Some(v) = msg {
                match v["type"].as_str() {
                    Some("pong") => {
                        if let Some((id, sent)) = ping
                            && v["id"] == id
                        {
                            seat.rtt = Some(Instant::now().duration_since(sent).as_millis() as u64);
                            seat.last = Some(Instant::now());
                            ping = None;
                        }
                        continue;
                    }
                    Some("score") => {
                        let result = match serde_json::from_value::<Card>(v["card"].clone()) {
                            Ok(card) => {
                                println!(
                                    "Судья {} · Раунд {} · Счёт {} : {}",
                                    i + 1,
                                    card.round,
                                    card.red,
                                    card.blue
                                );
                                data.ring.score(i, card)
                            }
                            Err(_) => json!({"type":"invalid"}),
                        };
                        data.record(i + 1, result["type"].as_str().unwrap());
                        result
                    }
                    _ => break,
                }
            } else if previous.as_ref() != Some(&(data.ring.bout.id.clone(), data.ring.bout.rev)) {
                let b = &data.ring.bout;
                previous = Some((b.id.clone(), b.rev));
                json!({"type":"state","bout":b.scoring_id(),"setup":b.setup,"extra":b.extra,"finished":b.result.is_some(),"open":b.open&&!b.recovery,"round":b.round,"cards":b.cards.each_ref().map(|r|&r[i]),"seat":i+1})
            } else if Instant::now() >= next_ping && ping.is_none() {
                let id = rand::random::<u32>();
                ping = Some((id, Instant::now()));
                next_ping = Instant::now() + Duration::from_secs(3);
                json!({"type":"ping","id":id})
            } else {
                continue;
            }
        };
        if !send(&mut ws, reply).await || lab.lock().unwrap().seats[i].connection != Some(conn) {
            break;
        }
    }
    let mut data = lab.lock().unwrap();
    let seat = &mut data.seats[i];
    if seat.connection == Some(conn) {
        seat.connection = None;
        seat.drops += 1;
        data.record(i + 1, "disconnected");
    }
}

async fn guard(State(addr): State<SocketAddr>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    if headers.get(header::HOST).and_then(|v| v.to_str().ok()) != Some(&addr.to_string())
        || (req.method() == "POST" || req.uri().path() == "/ws")
            && headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
                != Some(&format!("http://{addr}"))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut res = next.run(req).await;
    res.headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    res.headers_mut()
        .insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    res
}

fn judges(lab: Shared, addr: SocketAddr) -> Router {
    Router::new()
        .route(
            "/judge",
            get(|| async { Html(include_str!("../web/judge.html")) }),
        )
        .route(
            "/loaded",
            post(
                |State(lab): State<Shared>, Json(v): Json<Value>| async move {
                    let mut d = lab.lock().unwrap();
                    if let Some(n @ 1..=3) = v["seat"].as_u64() {
                        let seat = &mut d.seats[n as usize - 1];
                        if v["invite"].as_str() == seat.invite.rsplit('/').next() && !seat.loaded {
                            seat.loaded = true;
                            d.record(n as usize, "page_loaded");
                        }
                    }
                    StatusCode::NO_CONTENT
                },
            ),
        )
        .route(
            "/trace",
            post(
                |State(lab): State<Shared>, Json(v): Json<Value>| async move {
                    let mut d = lab.lock().unwrap();
                    if let Some(n @ 1..=3) = v["seat"].as_u64()
                        && let Some(key) = d.seats[n as usize - 1].key.as_ref()
                        && v["key"].as_str() == Some(key.as_str())
                        && let Some(
                            event @ ("selected" | "submit_clicked" | "receipt_seen" | "send_failed"
                            | "client_error" | "retry"),
                        ) = v["event"].as_str()
                    {
                        d.record(n as usize, event);
                    }
                    StatusCode::NO_CONTENT
                },
            ),
        )
        .route("/style.css", get(style))
        .route(
            "/ws",
            get(
                move |ws: WebSocketUpgrade, State(lab): State<Shared>| async move {
                    ws.max_message_size(4096)
                        .max_frame_size(4096)
                        .on_upgrade(move |ws| socket(ws, lab, addr))
                },
            ),
        )
        .layer(middleware::from_fn_with_state(addr, guard))
        .with_state(lab)
}
async fn style() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css")],
        concat!(
            include_str!("../web/style.css"),
            "\n",
            include_str!("../web/brand.css")
        ),
    )
}
fn start_listener(lab: &Shared, tcp: TcpListener) {
    let addr = tcp.local_addr().unwrap();
    let app = judges(lab.clone(), addr);
    let mut data = lab.lock().unwrap();
    if let Some(old) = data.listener.take() {
        old.abort();
        data.addr = addr;
        data.refresh();
    }
    data.listener = Some(
        tokio::spawn(async move {
            if let Err(e) = axum::serve(tcp, app).await {
                eprintln!("{e}")
            }
        })
        .abort_handle(),
    );
}

async fn action(State(lab): State<Shared>, Json(v): Json<Value>) -> Result<StatusCode, StatusCode> {
    let bad = StatusCode::BAD_REQUEST;
    if let Some(ip) = v["ip"].as_str() {
        let ip: Ipv4Addr = ip.parse().map_err(|_| bad)?;
        if !interfaces().iter().any(|x| x.0 == ip) {
            return Err(bad);
        }
        let addr = lab.lock().unwrap().addr;
        if addr.ip() != ip {
            let tcp = TcpListener::bind((ip, addr.port()))
                .await
                .map_err(|_| StatusCode::CONFLICT)?;
            start_listener(&lab, tcp);
        }
    } else {
        let mut d = lab.lock().unwrap();
        if let Some(n @ 1..=3) = v["replace"].as_u64() {
            let addr = d.addr;
            let session = d.session.clone();
            d.seats[n as usize - 1].invite(addr, &session, n as usize);
            d.record(n as usize, "revoked");
        } else {
            return Err(bad);
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn command(State(lab): State<Shared>, Json(v): Json<Value>) -> Response {
    let mut d = lab.lock().unwrap();
    if matches!(v["action"].as_str(), Some("tournament" | "wipe")) {
        return match d.ring.restart(&v) {
            Ok(backup) => {
                if backup.is_some() {
                    d.log.clear();
                }
                d.session = token();
                d.seats = Default::default();
                d.refresh();
                Json(json!({"backup":backup})).into_response()
            }
            Err(e) => (StatusCode::CONFLICT, e).into_response(),
        };
    }
    match d.ring.control(&v) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::CONFLICT, e).into_response(),
    }
}
async fn live(State(lab): State<Shared>) -> Json<Value> {
    let d = lab.lock().unwrap();
    let b = d.ring.current();
    let seats:Vec<_>=d.seats.iter().map(|s|json!({"online":s.connection.is_some()&&s.last.is_some_and(|t|t.elapsed().as_secs()<10),"paired":s.key.is_some(),"rtt":s.rtt})).collect();
    Json(
        json!({"bout":b,"totals":b.totals(),"decision":b.decision(),"error":d.ring.error,"seats":seats}),
    )
}
async fn display(State(lab): State<Shared>) -> Json<Value> {
    let d = lab.lock().unwrap();
    let b = d.ring.current();
    let totals = b.public.then(|| {
        let sums = b.totals();
        [0, 1, 2].map(|i| {
            b.cards
                .iter()
                .any(|row| row[i].is_some())
                .then_some(sums[i])
        })
    });
    Json(
        json!({"setup":b.setup,"round":b.round,"extra":b.extra,"running":b.running,"ms":b.ms,"resting":b.resting,"started":b.started,"open":b.open,"adjustments":b.public.then_some(b.adjustments),"result":b.result,"totals":totals}),
    )
}
fn export(d: &Lab, audit: bool) -> Response {
    match d.ring.archive(audit) {
        Ok(list) => Json(list).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}
fn operator(lab: Shared, addr: SocketAddr) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/operator.html")) }),
        )
        .route("/style.css", get(style))
        .route("/command", post(command))
        .route("/live", get(live))
        .route("/screen", get(display))
        .route(
            "/archive",
            get(|State(d): State<Shared>| async move { export(&d.lock().unwrap(), false) }),
        )
        .route(
            "/audit",
            get(|State(d): State<Shared>| async move { export(&d.lock().unwrap(), true) }),
        )
        .route(
            "/display",
            get(|| async { Html(include_str!("../web/display.html")) }),
        )
        .route(
            "/pair",
            get(|| async { Html(include_str!("../web/pair.html")) }),
        )
        .route(
            "/arena.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    concat!(
                        include_str!("../web/arena.css"),
                        "\n",
                        include_str!("../web/brand.css")
                    ),
                )
            }),
        )
        .route(
            "/audio.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../web/audio.js"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/labels.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../web/labels.js"),
                )
            }),
        )
        .route("/interfaces", get(|| async { Json(interfaces()) }))
        .route(
            "/state",
            get(|State(lab): State<Shared>| async move {
                let d = lab.lock().unwrap();
                let mut v = d.snapshot(true);
                v["addr"] = json!(d.addr);
                v["setup"] = json!(d.ring.bout.setup);
                v["extra"] = json!(d.ring.bout.extra);
                Json(v)
            }),
        )
        .route(
            "/log",
            get(|State(lab): State<Shared>| async move {
                let d = lab.lock().unwrap();
                let mut v = d.snapshot(false);
                v["events"] = json!(d.log);
                v["exported"] = json!(now());
                (
                    [(
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=gamma-log.json",
                    )],
                    Json(v),
                )
            }),
        )
        .route("/action", post(action))
        .layer(middleware::from_fn_with_state(addr, guard))
        .with_state(lab)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let arg = |name: &str| {
        args.windows(2)
            .find(|p| p[0] == name)
            .map(|p| p[1].as_str())
    };
    let port: u16 = arg("--port")
        .unwrap_or("8080")
        .parse()
        .expect("Неверный порт");
    let ip = arg("--ip")
        .map(|v| v.parse().expect("Неверный адрес"))
        .unwrap_or_else(preferred_ip);
    if !interfaces().iter().any(|x| x.0 == ip) {
        return Err(std::io::Error::other("Выберите адрес локальной сети"));
    }
    let control = TcpListener::bind((LOCAL, 0)).await?;
    let addr = control.local_addr()?;
    let tcp = match TcpListener::bind((ip, port)).await {
        Ok(tcp) => tcp,
        Err(_) => TcpListener::bind((ip, 0)).await?,
    };
    let folder = if let Some(dir) = arg("--data-dir") {
        std::path::PathBuf::from(dir)
    } else {
        let base = std::env::var_os(if cfg!(windows) {
            "LOCALAPPDATA"
        } else {
            "HOME"
        })
        .ok_or(std::io::Error::other("Нет пути к данным"))?;
        std::path::PathBuf::from(base).join(if cfg!(windows) {
            "GAMMA"
        } else {
            "Library/Application Support/GAMMA"
        })
    };
    std::fs::create_dir_all(&folder)?;
    let path = folder.join("arena.sqlite3");
    println!("База данных: {}", path.display());
    let db = rusqlite::Connection::open(path).map_err(std::io::Error::other)?;
    let ring = Ring::load(db).map_err(std::io::Error::other)?;
    let lab = Arc::new(Mutex::new(Lab::new(tcp.local_addr()?, ring)));
    let clock = lab.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(40));
        loop {
            interval.tick().await;
            clock.lock().unwrap().ring.tick();
        }
    });
    start_listener(&lab, tcp);
    let url = format!("http://{addr}/");
    println!(
        "GAMMA {VERSION} | Пульт оператора: {url} | Пульты судей: {} | Для выхода нажмите Ctrl+C",
        lab.lock().unwrap().addr
    );
    if !args.iter().any(|a| a == "--no-open") {
        let _ = webbrowser::open(&url);
    }
    axum::serve(control, operator(lab, addr)).await
}

#[cfg(test)]
mod tests;
