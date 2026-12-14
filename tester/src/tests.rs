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
    let lab = Arc::new(Mutex::new(Lab::new(lan)));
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
    read(c).await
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
    let (op, lan, _) = setup().await;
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
            post(&op, json!({"next":true})).await;
            for ws in [&mut *a, &mut *b, &mut *c] {
                assert_eq!(read(ws).await["round"], r + 1)
            }
        }
        let cards = [0, 1, 2].map(|i| {
            let [red, blue] = values[(i + r) % 3];
            json!({"red":red,"blue":blue,"round":r+1,"id":token()})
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
    let (op, lan, _) = setup().await;
    let h = hello(&get(&op, "state").await, 0);
    let mut a = open(&lan, &h).await;
    read(&mut a).await;
    let card = json!({"id":token(),"red":10,"blue":9,"round":1});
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
    post(&op, json!({"next":true})).await;
    read(&mut b).await;
    assert_eq!(score(&mut b, &changed).await["type"], "invalid");
    assert_eq!(score(&mut b, &card).await["type"], "ack");
    post(&op, json!({"replace":1})).await;
    assert_eq!(read(&mut open(&lan, &h).await).await["type"], "denied");
    let fresh = hello(&get(&op, "state").await, 0);
    assert_eq!(read(&mut open(&lan, &fresh).await).await["cards"][0], card);
}
#[tokio::test]
async fn separate_events_and_operator_access() {
    let (op, lan, _) = setup().await;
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
    post(&op, json!({"reset":true})).await;
    assert_eq!(read(&mut open(&lan, &h).await).await["type"], "denied");
}
#[tokio::test]
async fn sleeping_client_times_out_and_resumes() {
    let (op, lan, _) = setup().await;
    let h = hello(&get(&op, "state").await, 2);
    let mut c = open(&lan, &h).await;
    read(&mut c).await;
    tokio::time::sleep(Duration::from_secs(11)).await;
    let s = get(&op, "state").await;
    assert_eq!(s["seats"][2]["online"], false);
    assert_eq!(s["seats"][2]["drops"], 1);
    assert_eq!(read(&mut open(&lan, &h).await).await["seat"], 3);
}
