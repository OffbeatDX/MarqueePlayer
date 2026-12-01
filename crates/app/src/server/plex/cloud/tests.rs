use super::*;
use serde_json::json;

use crate::server::plex::tests::{reply, server};

const ACCOUNT_TOKEN: &str = "account-token";
const SERVER_TOKEN: &str = "server-token";

#[test]
fn a_claimed_pin_discovers_servers_and_only_the_matching_machine_receives_its_token() {
    let identity = |machine| reply("GET", "/identity", None, 200, json!({"MediaContainer": {"machineIdentifier":machine}}));
    let (wrong_url, wrong) = server(vec![identity("someone-else")]);
    let (music_url, music) = server(vec![
        identity("music-id"),
        reply("GET", "/library/sections", Some(SERVER_TOKEN), 200, json!({"MediaContainer":{"size":1,"Directory":[{"key":"1","type":"artist"}]}})),
    ]);
    let (api, cloud) = server(vec![
        reply("POST", "/pins?strong=true", None, 201, json!({"id":71,"code":"one+two","expiresIn":1800})),
        reply("GET", "/pins/71", None, 200, json!({"id":71,"authToken":null})),
        reply("GET", "/pins/71", None, 200, json!({"id":71,"authToken":ACCOUNT_TOKEN})),
        reply("GET", RESOURCES, Some(ACCOUNT_TOKEN), 200, json!([{
            "name":"Music","provides":"server","clientIdentifier":"music-id","accessToken":SERVER_TOKEN,
            "connections":[{"uri":wrong_url,"local":true},{"uri":music_url,"local":true}]
        }])),
    ]);
    let pin = Pin::start_at(&api, "desktop").unwrap();
    assert_eq!(pin.browser_url(), "https://app.plex.tv/auth#?clientID=desktop&code=one%2Btwo&context%5Bdevice%5D%5Bproduct%5D=Marquee%20Player");
    assert!(pin.poll().unwrap().is_none());
    let servers = pin.poll().unwrap().unwrap();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].name, "Music");
    assert!(servers[0].connect(&AtomicBool::new(true)).is_err());
    let (client, info, sealed_secret) = servers[0].connect(&AtomicBool::new(false)).unwrap();
    // Priority order is preserved (urls[0] stays primary) while runtime selection points to the verified route.
    assert_eq!((client.base_url().as_str(), client.client_id(), info.machine_id.as_str(), sealed_secret.as_str()), (wrong_url.as_str(), "desktop", "music-id", SERVER_TOKEN));
    assert_eq!(client.alternate_urls().unwrap(), std::slice::from_ref(&music_url));
    assert_eq!(client.routes().selected_url(), music_url);
    for handle in [cloud, wrong, music] {
        handle.join().unwrap();
    }
}

#[test]
fn connecting_via_fallback_preserves_higher_priority_url_as_primary() {
    let (lan_url, lan) = server(vec![reply("GET", "/identity", None, 503, json!({}))]);
    let (relay_url, relay) = server(vec![
        reply("GET", "/identity", None, 200, json!({"MediaContainer":{"machineIdentifier":"music-id"}})),
        reply("GET", "/library/sections", Some(SERVER_TOKEN), 200, json!({"MediaContainer":{"size":1,"Directory":[{"key":"1","type":"artist"}]}})),
    ]);
    let resource = Resource {
        name: "Music".into(),
        machine_id: "music-id".into(),
        token: SERVER_TOKEN.into(),
        client_id: "desktop".into(),
        urls: vec![lan_url.clone(), relay_url.clone()],
    };
    let (client, _, _) = resource.connect(&AtomicBool::new(false)).unwrap();
    assert_eq!(client.base_url(), lan_url, "fallback connection must not overwrite urls[0]");
    assert_eq!(client.alternate_urls().unwrap(), std::slice::from_ref(&relay_url));
    assert_eq!(client.routes().selected_url(), relay_url);
    lan.join().unwrap();
    relay.join().unwrap();
}

#[test]
fn refreshing_an_existing_session_checks_its_machine_and_uses_its_saved_credentials() {
    let session = Client::new("https://old.example", "saved-token", "my-machine", "saved-desktop").unwrap();
    let worker = session.clone();
    let (url, server_thread) = server(vec![
        reply("GET", "/identity", None, 200, json!({"MediaContainer":{"machineIdentifier":"my-machine"}})),
        reply("GET", "/library/sections", Some("saved-token"), 200, json!({"MediaContainer":{"size":1,"Directory":[{"key":"1","type":"artist"}]}})),
        reply("GET", "/identity", None, 200, json!({"MediaContainer":{"machineIdentifier":"my-machine"}})),
        reply("GET", "/next", Some("saved-token"), 200, json!({"MediaContainer":{"size":0}})),
    ]);
    let resource = Resource {
        name: "Music".into(), machine_id: "other-machine".into(),
        token: SERVER_TOKEN.into(), client_id: "browser-client".into(), urls: vec![url.clone()],
    };
    assert!(resource.clone().for_existing(&session).is_none());
    let matching = Resource { machine_id: "my-machine".into(), ..resource }.for_existing(&session).unwrap();
    assert!(matching.connect(&AtomicBool::new(true)).is_err());
    let (verified, _, _) = matching.connect(&AtomicBool::new(false)).unwrap();
    assert_eq!(verified.client_id(), "saved-desktop");
    assert_eq!(worker.base_url(), "https://old.example");
    session.refresh_routes_from(&verified).unwrap();
    assert_eq!(worker.base_url(), url);
    assert_eq!(worker.json("/next").unwrap()["size"], 0);
    server_thread.join().unwrap();
}

#[test]
fn expires_and_fails_without_exposing_response_content() {
    let (api, cloud) = server(vec![
        reply("POST", "/pins?strong=true", None, 201, json!({"id":71,"code":"abcdef","expiresIn":30})),
        reply("GET", "/pins/71", None, 404, json!({"errors":[{"message":ACCOUNT_TOKEN}]})),
    ]);
    let mut pin = Pin::start_at(&api, "desktop").unwrap();
    assert!(matches!(pin.poll(), Err(EXPIRED)));
    pin.expires = Instant::now();
    assert!(matches!(pin.poll(), Err(EXPIRED)));
    cloud.join().unwrap();
}

#[test]
fn resources_prefer_direct_tls_and_respect_the_servers_secure_connection_setting() {
    let mut device = json!({"clientIdentifier":"a","name":"Plex","accessToken":SERVER_TOKEN,"provides":"server,player",
        "connections":[{"uri":"http://public.example","local":true},{"uri":"http://192.168.0.1","local":true},{"uri":"https://relay.example","relay":true},
                       {"uri":"https://remote.example"},{"uri":"https://remote.example"},{"uri":"https://local.plex.direct","local":true}]});
    let first = device.clone();
    device["clientIdentifier"] = "b".into();
    device["sourceTitle"] = "Alex".into();
    device["httpsRequired"] = true.into();
    let servers = resources(&json!([first, device, {"provides":"player"}, {"provides":"server","accessToken":null,"clientIdentifier":"no-token"}]), "desktop").unwrap();
    assert_eq!(servers.len(), 2);
    assert_eq!(servers[0].name, "Plex (a)");
    assert_eq!(servers[0].urls, ["https://local.plex.direct","https://remote.example","https://relay.example","http://192.168.0.1"]);
    assert_eq!(servers[1].name, "Plex (Alex)");
    assert_eq!(servers[1].urls.len(), 3);
    assert!(servers[1].urls.iter().all(|u| u.starts_with("https://")));
}
