use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message as Msg, client::IntoClientRequest},
};
type Client = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

async fn setup() -> (String, String, Shared) {
    let ctrl = TcpListener::bind((LOCAL, 0)).await.unwrap();
    let tcp = TcpListener::bind((LOCAL, 0)).await.unwrap();
    let addr = ctrl.local_addr().unwrap();
    let lan = tcp.local_addr().unwrap();
    let lab = Arc::new(Mutex::new(Lab::new(lan, fixture())));
    start_listener(&lab, tcp);
    let app = operator(lab.clone(), addr);
    tokio::spawn(async move { axum::serve(ctrl, app).await.unwrap() });
    (format!("http://{addr}"), format!("http://{lan}"), lab)
}
fn hello(state: &Value, i: usize) -> Value {
    let link = state["seats"][i]["link"].as_str().unwrap();
    let parts: Vec<_> = link.split('#').nth(1).unwrap().split('/').collect();
    json!({"session":parts[0],"seat":i+1,"invite":parts[2],"key":token()})
}
async fn open(url: &str, h: &Value) -> Client {
    let mut req = format!("{}/ws", url.replace("http:", "ws:"))
        .into_client_request()
        .unwrap();
    req.headers_mut().insert("Origin", url.parse().unwrap());
    let (mut c, _) = connect_async(req).await.unwrap();
    c.send(Msg::Text(h.to_string().into())).await.unwrap();
    c
}
async fn read(c: &mut Client) -> Value {
    timeout(Duration::from_secs(4), async {
        loop {
            let msg = c.next().await.unwrap().unwrap();
            let v: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            if v["type"] != "ping" {
                return v;
            }
            c.send(Msg::Text(
                json!({"type":"pong","id":v["id"]}).to_string().into(),
            ))
            .await
            .unwrap();
        }
    })
    .await
    .expect("missing reply")
}
async fn score(c: &mut Client, v: &Value) -> Value {
    c.send(Msg::Text(
        json!({"type":"score","card":v}).to_string().into(),
    ))
    .await
    .unwrap();
    loop {
        let v = read(c).await;
        if v["type"] != "state" {
            return v;
        }
    }
}
async fn get(url: &str, path: &str) -> Value {
    reqwest::get(format!("{url}/{path}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}
async fn post(url: &str, v: Value) {
    assert_eq!(
        reqwest::Client::new()
            .post(format!("{url}/action"))
            .header("Origin", url)
            .json(&v)
            .send()
            .await
            .unwrap()
            .status(),
        204
    )
}
#[tokio::test]
async fn three_phones_nine_cards_and_private_log() {
    let (op, lan, _lab) = setup().await;
    let bout = get(&op, "live").await["bout"]["id"].clone();
    let state = get(&op, "state").await;
    let before = get(&op, "log").await;
    for seat in before["seats"].as_array().unwrap() {
        assert!(seat.get("link").is_none() && seat.get("qr").is_none());
    }
    let mut clients = vec![];
    for i in 0..3 {
        let mut c = open(&lan, &hello(&state, i)).await;
        assert_eq!(read(&mut c).await["seat"], i + 1);
        // A fast client can finish all three rounds before the first heartbeat.
        let raw = timeout(Duration::from_secs(3), c.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let ping: Value = serde_json::from_str(raw.to_text().unwrap()).unwrap();
        assert_eq!(ping["type"], "ping");
        c.send(Msg::Text(
            json!({"type":"pong","id":ping["id"]}).to_string().into(),
        ))
        .await
        .unwrap();
        clients.push(c)
    }
    let [a, b, c] = clients.as_mut_slice() else {
        panic!()
    };
    let values = [[10, 9], [9, 10], [10, 8]];
    for r in 0..3 {
        if r > 0 {
            {
                let mut d = _lab.lock().unwrap();
                cmd(&mut d.ring, json!({"action":"next"})).unwrap();
                cmd(&mut d.ring, json!({"action":"score"})).unwrap();
            }
            for ws in [&mut *a, &mut *b, &mut *c] {
                loop {
                    if read(ws).await["round"] == r + 1 {
                        break;
                    }
                }
            }
        }
        let cards = [0, 1, 2].map(|i| {
            let [red, blue] = values[(i + r) % 3];
            json!({"bout":bout,"red":red,"blue":blue,"round":r+1,"id":token()})
        });
        let (x, y, z) = tokio::join!(
            score(a, &cards[0]),
            score(b, &cards[1]),
            score(c, &cards[2])
        );
        let snap = get(&op, "state").await;
        for (i, ack) in [x, y, z].iter().enumerate() {
            assert_eq!(ack["card"], cards[i]);
            assert_eq!(snap["seats"][i]["cards"][r], json!(values[(i + r) % 3]));
            assert_eq!(snap["seats"][i]["online"], true);
        }
    }
    let log = get(&op, "log").await;
    assert_eq!(
        log["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["event"] == "ack")
            .count(),
        9
    );
    assert!(!log.to_string().contains("/judge#"));
    assert!(!log.to_string().contains("key"));
    assert!(log["seats"][0]["rtt"].is_number());
}
#[tokio::test]
async fn lost_ack_retry_conflict_and_replacement() {
    let (op, lan, _lab) = setup().await;
    let h = hello(&get(&op, "state").await, 0);
    let mut a = open(&lan, &h).await;
    read(&mut a).await;
    let card = json!({"bout":get(&op,"live").await["bout"]["id"],"id":token(),"red":10,"blue":9,"round":1});
    a.send(Msg::Text(
        json!({"type":"score","card":card}).to_string().into(),
    ))
    .await
    .unwrap();
    timeout(Duration::from_secs(2), async {
        while get(&op, "state").await["seats"][0]["cards"][0].is_null() {
            tokio::task::yield_now().await
        }
    })
    .await
    .unwrap();
    drop(a);
    let mut b = open(&lan, &h).await;
    assert_eq!(read(&mut b).await["cards"][0], card);
    assert_eq!(score(&mut b, &card).await["type"], "ack");
    let mut changed = card.clone();
    changed["blue"] = json!(8);
    assert_eq!(score(&mut b, &changed).await["type"], "conflict");
    changed["id"] = json!(token());
    assert_eq!(score(&mut b, &changed).await["type"], "conflict");
    {
        let mut d = _lab.lock().unwrap();
        for i in 1..3 {
            let c = card_for(&d.ring, 10, 8);
            d.ring.score(i, c);
        }
        cmd(&mut d.ring, json!({"action":"next"})).unwrap();
    }
    loop {
        if read(&mut b).await["round"] == 2 {
            break;
        }
    }
    assert_eq!(score(&mut b, &changed).await["type"], "invalid");
    assert_eq!(score(&mut b, &card).await["type"], "ack");
    post(&op, json!({"replace":1})).await;
    assert_eq!(read(&mut open(&lan, &h).await).await["type"], "denied");
    let fresh = hello(&get(&op, "state").await, 0);
    assert_eq!(read(&mut open(&lan, &fresh).await).await["cards"][0], card);
}
#[tokio::test]
async fn separate_events_and_operator_access() {
    let (op, lan, _lab) = setup().await;
    let (_, other, _) = setup().await;
    let h = hello(&get(&op, "state").await, 1);
    assert_eq!(read(&mut open(&other, &h).await).await["type"], "denied");
    let mut altered = h.clone();
    altered["seat"] = json!(3);
    assert_eq!(
        read(&mut open(&lan, &altered).await).await["type"],
        "denied"
    );
    let mut c = open(&lan, &h).await;
    read(&mut c).await;
    altered = h.clone();
    altered["key"] = json!(token());
    assert_eq!(
        read(&mut open(&lan, &altered).await).await["type"],
        "denied"
    );
    assert_eq!(
        reqwest::get(format!("{lan}/state")).await.unwrap().status(),
        404
    );
    assert_eq!(
        reqwest::get(format!("{lan}/judge")).await.unwrap().status(),
        200
    );
    assert_eq!(
        reqwest::Client::new()
            .post(format!("{op}/action"))
            .header("Origin", &lan)
            .json(&json!({"reset":true}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    post(&op, json!({"replace":2})).await;
    assert_eq!(read(&mut open(&lan, &h).await).await["type"], "denied");
}
#[tokio::test]
async fn sleeping_client_times_out_and_resumes() {
    let (op, lan, _lab) = setup().await;
    let h = hello(&get(&op, "state").await, 2);
    let mut c = open(&lan, &h).await;
    read(&mut c).await;
    tokio::time::sleep(Duration::from_secs(11)).await;
    let s = get(&op, "state").await;
    assert_eq!(s["seats"][2]["online"], false);
    assert_eq!(s["seats"][2]["drops"], 1);
    assert_eq!(read(&mut open(&lan, &h).await).await["seat"], 3);
}
fn cmd(r: &mut Ring, mut v: Value) -> Result<(), String> {
    v["bout"] = json!(r.bout.id);
    v["rev"] = json!(r.bout.rev);
    r.control(&v)
}
fn config(r: &mut Ring) {
    let mut s = r.bout.setup.clone();
    s.names = ["Red".into(), "Blue".into()];
    cmd(r, json!({"action":"setup","setup":s})).unwrap()
}
fn fixture() -> Ring {
    let mut r = Ring::load(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    config(&mut r);
    cmd(&mut r, json!({"action":"score"})).unwrap();
    r
}
fn card_for(r: &Ring, red: u8, blue: u8) -> Card {
    Card {
        id: token(),
        bout: r.bout.scoring_id().to_owned(),
        round: r.bout.round,
        red,
        blue,
    }
}
#[test]
fn verdict_corrections_and_next_bout() {
    let mut r = fixture();
    let stale = card_for(&r, 9, 10);
    for round in 1..=3 {
        if round > 1 {
            cmd(&mut r, json!({"action":"next"})).unwrap();
            let early = card_for(&r, 10, 9);
            assert_eq!(r.score(0, early)["type"], "invalid");
            cmd(&mut r, json!({"action":"score"})).unwrap();
        }
        for i in 0..3 {
            assert!(cmd(&mut r, json!({"action":"decision"})).is_err());
            let card = card_for(&r, 10, 10);
            assert_eq!(r.score(i, card)["type"], "ack");
        }
    }
    assert_eq!(r.bout.decision().unwrap()["winner"], "draw");
    cmd(&mut r, json!({"action":"extra"})).unwrap();
    assert_eq!(r.bout.ms, 120000);
    cmd(&mut r, json!({"action":"score"})).unwrap();
    for i in 0..3 {
        let c = card_for(&r, 10, 9);
        r.score(i, c);
    }
    cmd(
        &mut r,
        json!({"action":"manual","seat":2,"round":4,"red":9,"blue":10,"reason":"paper"}),
    )
    .unwrap();
    assert_eq!(r.bout.decision().unwrap()["votes"], json!([2, 1]));
    cmd(
        &mut r,
        json!({"action":"adjust","corner":0,"delta":-1,"reason":"foul"}),
    )
    .unwrap();
    assert_eq!(r.bout.totals()[0], [39, 39]);
    cmd(&mut r, json!({"action":"decision"})).unwrap();
    assert!(cmd(&mut r, json!({"action":"next"})).is_err());
    cmd(&mut r, json!({"action":"new"})).unwrap();
    config(&mut r);
    cmd(&mut r, json!({"action":"score"})).unwrap();
    assert_eq!(r.score(0, stale)["type"], "invalid");
    cmd(
        &mut r,
        json!({"action":"stop","method":"KO","winner":"blue"}),
    )
    .unwrap();
    assert_eq!(r.archive(false).unwrap().len(), 2);
    assert!(
        r.archive(true)
            .unwrap()
            .iter()
            .any(|v| v["detail"]["reason"] == "paper")
    );
}
#[test]
fn restart_recovers_cards_and_pauses_clock() {
    let path = std::env::temp_dir().join(format!("{}.sqlite", token()));
    {
        let mut r = Ring::load(rusqlite::Connection::open(&path).unwrap()).unwrap();
        config(&mut r);
        cmd(&mut r, json!({"action":"rest"})).unwrap();
        let c = card_for(&r, 9, 10);
        r.score(0, c);
    }
    {
        let mut r = Ring::load(rusqlite::Connection::open(&path).unwrap()).unwrap();
        assert!(!r.bout.running && r.bout.recovery);
        assert_eq!(r.bout.totals()[0], [9, 10]);
        assert!(cmd(&mut r, json!({"action":"start"})).is_err());
        cmd(&mut r, json!({"action":"clock","seconds":1})).unwrap();
        cmd(&mut r, json!({"action":"start"})).unwrap();
        std::thread::sleep(Duration::from_millis(1010));
        r.tick();
        assert_eq!(r.bout.ms, 0);
        assert!(!r.bout.running);
    }
    std::fs::remove_file(path).unwrap();
}
#[tokio::test]
async fn public_screen_hides_private_scores() {
    let (op, lan, _) = setup().await;
    let before = get(&op, "screen").await;
    assert!(before["totals"].is_null() && before.get("cards").is_none());
    let b = get(&op, "live").await;
    let v = json!({"bout":b["bout"]["id"],"rev":b["bout"]["rev"],"action":"visibility"});
    let send = || {
        reqwest::Client::new()
            .post(format!("{op}/command"))
            .header("Origin", &op)
            .json(&v)
            .send()
    };
    assert_eq!(send().await.unwrap().status(), 204);
    assert_eq!(send().await.unwrap().status(), 409);
    assert!(get(&op, "screen").await["totals"].is_array());
    for path in ["live", "screen", "archive", "audit", "pair"] {
        assert_eq!(
            reqwest::get(format!("{lan}/{path}"))
                .await
                .unwrap()
                .status(),
            404
        )
    }
}

#[test]
fn swapped_corners_preserve_points_and_reject_stale_cards() {
    let mut r = fixture();
    let stale = card_for(&r, 10, 9);
    let c = card_for(&r, 9, 8);
    assert_eq!(r.score(0, c)["type"], "ack");
    cmd(
        &mut r,
        json!({"action":"adjust","corner":0,"delta":1,"reason":"correction"}),
    )
    .unwrap();
    assert!(cmd(&mut r, json!({"action":"swap"})).is_err());
    let id = r.bout.id.clone();
    cmd(&mut r, json!({"action":"swap","reason":"wrong corners"})).unwrap();
    assert_eq!(r.bout.id, id);
    assert_eq!(r.bout.setup.names, ["Blue", "Red"]);
    assert_eq!(r.bout.totals()[0], [8, 10]);
    assert_eq!(r.score(1, stale)["type"], "invalid");
    let new = card_for(&r, 7, 10);
    assert_eq!(r.score(1, new)["type"], "ack");
}

fn restart(r: &mut Ring, mut v: Value) -> Result<Option<String>, String> {
    v["bout"] = json!(r.bout.id);
    v["rev"] = json!(r.bout.rev);
    r.restart(&v)
}

#[test]
fn tournament_and_full_reset_with_restorable_backup() {
    let dir = std::env::temp_dir().join(token());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("arena.sqlite3");
    let load = |p: &std::path::Path| Ring::load(rusqlite::Connection::open(p).unwrap()).unwrap();
    let mut r = load(&path);
    config(&mut r);
    cmd(&mut r, json!({"action":"score"})).unwrap();
    let c = card_for(&r, 10, 8);
    r.score(0, c.clone());
    let wipe = json!({"action":"wipe","confirmation":"СБРОС"});
    let stale = json!({"action":"wipe","confirmation":"СБРОС","bout":r.bout.id,"rev":r.bout.rev});
    assert!(restart(&mut r, json!({"action":"tournament","event":"  "})).is_err());
    restart(&mut r, json!({"action":"tournament","event":"Кубок"})).unwrap();
    assert_eq!(r.bout.setup.event, "Кубок");
    assert_eq!(r.bout.setup.number, 1);
    assert_eq!(r.score(0, c)["type"], "invalid");
    assert_eq!(r.archive(false).unwrap()[1]["totals"][0], json!([10, 8]));
    assert!(r.restart(&stale).is_err());
    assert!(restart(&mut r, json!({"action":"wipe"})).is_err());
    config(&mut r);
    cmd(&mut r, json!({"action":"start"})).unwrap();
    assert!(restart(&mut r, wipe.clone()).is_err());
    cmd(&mut r, json!({"action":"pause"})).unwrap();
    let old = r.bout.id.clone();
    let blocked = dir.join("backups");
    std::fs::write(&blocked, "blocked").unwrap();
    assert!(restart(&mut r, wipe.clone()).is_err());
    assert_eq!(r.bout.id, old);
    assert_eq!(r.archive(false).unwrap().len(), 2);
    std::fs::remove_file(blocked).unwrap();
    let audit = r.archive(true).unwrap();
    let backup = restart(&mut r, wipe).unwrap().unwrap();
    assert_eq!(r.archive(true).unwrap().len(), 1);
    drop(r);
    let clean = load(&path);
    assert_eq!(clean.archive(false).unwrap().len(), 1);
    assert!(!clean.bout.started && clean.bout.setup.names[0].is_empty());
    let restored = load(std::path::Path::new(&backup));
    assert_eq!(restored.bout.id, old);
    assert_eq!(
        restored.archive(false).unwrap()[1]["totals"][0],
        json!([10, 8])
    );
    assert_eq!(restored.archive(true).unwrap()[1..], audit);
    drop((clean, restored));
    std::fs::remove_dir_all(dir).unwrap();
}
